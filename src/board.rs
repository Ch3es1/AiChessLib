use crate::bitboard::*;
use crate::magics::{bishop_attacks, rook_attacks};
use crate::movegen::*;
use std::fmt;

// Castling right bits
pub const WK: u8 = 1;
pub const WQ: u8 = 2;
pub const BK: u8 = 4;
pub const BQ: u8 = 8;

const PIECES: [PieceType; 6] = [
    PieceType::Pawn, PieceType::Knight, PieceType::Bishop,
    PieceType::Rook, PieceType::Queen, PieceType::King,
];

#[derive(Clone, Copy)]
pub struct Board {
    pub pieces: [Bitboard; 6], // indexed by PieceType
    pub colors: [Bitboard; 2], // indexed by Color
    pub side_to_move: Color,
    pub castling: u8,
    pub ep_square: Option<Square>,
    pub halfmove: u8,
    pub fullmove: u16,
}

fn piece_from_char(c: char) -> Option<(Color, PieceType)> {
    let color = if c.is_ascii_uppercase() { Color::White } else { Color::Black };
    let pt = match c.to_ascii_lowercase() {
        'p' => PieceType::Pawn,   'n' => PieceType::Knight,
        'b' => PieceType::Bishop, 'r' => PieceType::Rook,
        'q' => PieceType::Queen,  'k' => PieceType::King,
        _ => return None,
    };
    Some((color, pt))
}

fn parse_square(s: &str) -> Option<Square> {
    let b = s.as_bytes();
    if b.len() < 2 { return None; }
    let (file, rank) = (b[0].wrapping_sub(b'a'), b[1].wrapping_sub(b'1'));
    if file < 8 && rank < 8 { Some(Square(rank * 8 + file)) } else { None }
}

pub fn enemy(c: Color) -> Color {
    if c == Color::White { Color::Black } else { Color::White }
}

// Which castling rights survive a move touching this square
fn rights_mask(sq: u8) -> u8 {
    match sq {
        0 => !WQ, 7 => !WK, 4 => !(WK | WQ),
        56 => !BQ, 63 => !BK, 60 => !(BK | BQ),
        _ => 0xFF,
    }
}

impl Board {
    pub const START_FEN: &'static str =
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

	pub fn make_null_move(&mut self) {
	    self.ep_square = None;
	    self.side_to_move = enemy(self.side_to_move);
	}
	
    pub fn startpos() -> Board {
        Board::from_fen(Self::START_FEN).unwrap()
    }

    pub fn from_fen(fen: &str) -> Result<Board, String> {
        let parts: Vec<&str> = fen.split_whitespace().collect();
        if parts.len() < 4 { return Err("FEN needs at least 4 fields".into()); }

        let mut b = Board {
            pieces: [Bitboard::EMPTY; 6],
            colors: [Bitboard::EMPTY; 2],
            side_to_move: Color::White,
            castling: 0,
            ep_square: None,
            halfmove: 0,
            fullmove: 1,
        };

        let rows: Vec<&str> = parts[0].split('/').collect();
        if rows.len() != 8 { return Err("FEN board must have 8 ranks".into()); }
        for (i, row) in rows.iter().enumerate() {
            let rank = 7 - i;
            let mut file = 0usize;
            for ch in row.chars() {
                if let Some(d) = ch.to_digit(10) {
                    file += d as usize;
                } else {
                    let (c, p) = piece_from_char(ch).ok_or(format!("bad piece '{ch}'"))?;
                    if file > 7 { return Err("rank too long".into()); }
                    b.put(c, p, Square((rank * 8 + file) as u8));
                    file += 1;
                }
            }
        }

        b.side_to_move = match parts[1] {
            "w" => Color::White,
            "b" => Color::Black,
            _ => return Err("bad side to move".into()),
        };
        for ch in parts[2].chars() {
            match ch { 'K' => b.castling |= WK, 'Q' => b.castling |= WQ,
                       'k' => b.castling |= BK, 'q' => b.castling |= BQ, _ => {} }
        }
        if parts[3] != "-" {
            b.ep_square = Some(parse_square(parts[3]).ok_or("bad en passant square")?);
        }
        b.halfmove = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(0);
        b.fullmove = parts.get(5).and_then(|s| s.parse().ok()).unwrap_or(1);
        Ok(b)
    }

    fn put(&mut self, c: Color, p: PieceType, sq: Square) {
        let bit = 1u64 << sq.0;
        self.pieces[p as usize].0 |= bit;
        self.colors[c as usize].0 |= bit;
    }

    fn remove(&mut self, c: Color, p: PieceType, sq: Square) {
        let mask = !(1u64 << sq.0);
        self.pieces[p as usize].0 &= mask;
        self.colors[c as usize].0 &= mask;
    }

    pub fn occupied(&self) -> Bitboard {
        self.colors[0] | self.colors[1]
    }

    pub fn piece_at(&self, sq: Square) -> Option<(Color, PieceType)> {
        let bit = 1u64 << sq.0;
        let color = if self.colors[0].0 & bit != 0 { Color::White }
                    else if self.colors[1].0 & bit != 0 { Color::Black }
                    else { return None };
        for p in PIECES {
            if self.pieces[p as usize].0 & bit != 0 { return Some((color, p)); }
        }
        None
    }

    /// Apply a move like "e2e4" or "e7e8q". Handles captures, en passant,
    /// castling, promotion and castling rights. Does NOT check legality yet.
    /// Is `sq` attacked by any piece of color `by`?
        pub fn is_attacked(&self, sq: Square, by: Color, occ: Bitboard) -> bool {
            let s = sq.0 as usize;
            let theirs = self.colors[by as usize];
            let p = |pt: PieceType| self.pieces[pt as usize] & theirs;
            let defender = 1 - by as usize;

            PAWN_ATTACKS[defender][s] & p(PieceType::Pawn).0 != 0
                || KNIGHT_ATTACKS[s] & p(PieceType::Knight).0 != 0
                || KING_ATTACKS[s] & p(PieceType::King).0 != 0
                || bishop_attacks(sq, occ).0 & (p(PieceType::Bishop).0 | p(PieceType::Queen).0) != 0
                || rook_attacks(sq, occ).0 & (p(PieceType::Rook).0 | p(PieceType::Queen).0) != 0
        }

        pub fn king_attacked(&self, color: Color) -> bool {
            let king = (self.pieces[PieceType::King as usize] & self.colors[color as usize]).lsb();
            self.is_attacked(king, enemy(color), self.occupied())
        }

        pub fn make_move(&mut self, m: Move) {
            let (from, to, flags) = (m.from(), m.to(), m.flags());
            let us = self.side_to_move;
            let them = enemy(us);
            let (_, piece) = self.piece_at(from).expect("no piece on from square");

            // Captures
            if flags == EP {
                let victim = if us == Color::White { to.0 - 8 } else { to.0 + 8 };
                self.remove(them, PieceType::Pawn, Square(victim));
            } else if m.is_capture() {
                let (c, p) = self.piece_at(to).expect("capture with no target");
                self.remove(c, p, to);
            }

            // Castling: move the rook too
            if flags == KING_CASTLE || flags == QUEEN_CASTLE {
                let base = if us == Color::White { 0 } else { 56 };
                let (rf, rt) = if flags == KING_CASTLE { (base + 7, base + 5) } else { (base, base + 3) };
                self.remove(us, PieceType::Rook, Square(rf));
                self.put(us, PieceType::Rook, Square(rt));
            }

            // Move the piece (promoting if needed)
            let placed = if m.is_promotion() { m.promo_piece() } else { piece };
            self.remove(us, piece, from);
            self.put(us, placed, to);

            // Bookkeeping
            self.ep_square = if flags == DOUBLE_PUSH { Some(Square((from.0 + to.0) / 2)) } else { None };
            self.castling &= rights_mask(from.0) & rights_mask(to.0);
            self.halfmove = if piece == PieceType::Pawn || m.is_capture() { 0 } else { self.halfmove.saturating_add(1) };
            if us == Color::Black { self.fullmove += 1; }
            self.side_to_move = them;
        }

        /// Play a move like "e2e4". Now also checks legality, because it
        /// matches the text against the real legal move list.
        pub fn make_move_uci(&mut self, s: &str) -> Result<(), String> {
            for &m in self.legal_moves().iter() {
                if m.to_uci() == s {
                    self.make_move(m);
                    return Ok(());
                }
            }
            Err(format!("illegal move: {s}"))
        }
    }

impl fmt::Display for Board {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for rank in (0..8).rev() {
            write!(f, "{} ", rank + 1)?;
            for file in 0..8 {
                let ch = match self.piece_at(Square((rank * 8 + file) as u8)) {
                    Some((c, p)) => {
                        let ch = ['p', 'n', 'b', 'r', 'q', 'k'][p as usize];
                        if c == Color::White { ch.to_ascii_uppercase() } else { ch }
                    }
                    None => '.',
                };
                write!(f, "{ch} ")?;
            }
            writeln!(f)?;
        }
        writeln!(f, "  a b c d e f g h")
    }
}
