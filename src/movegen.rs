use crate::bitboard::*;
use crate::board::{enemy, Board, BK, BQ, WK, WQ};
use crate::magics::{bishop_attacks, queen_attacks, rook_attacks};

// Move flags (4 bits)
pub const QUIET: u16 = 0;
pub const DOUBLE_PUSH: u16 = 1;
pub const KING_CASTLE: u16 = 2;
pub const QUEEN_CASTLE: u16 = 3;
pub const CAPTURE: u16 = 4;
pub const EP: u16 = 5;
pub const PROMO: u16 = 8;          // 8..=11 = N, B, R, Q
pub const PROMO_CAPTURE: u16 = 12; // 12..=15 = N, B, R, Q

/// from:6 | to:6 | flags:4
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Move(pub u16);

impl Move {
    #[inline]
    pub fn new(from: Square, to: Square, flags: u16) -> Move {
        Move(from.0 as u16 | (to.0 as u16) << 6 | flags << 12)
    }
    #[inline] pub fn from(self) -> Square { Square((self.0 & 63) as u8) }
    #[inline] pub fn to(self) -> Square { Square((self.0 >> 6 & 63) as u8) }
    #[inline] pub fn flags(self) -> u16 { self.0 >> 12 }
    #[inline] pub fn is_capture(self) -> bool { self.flags() & 4 != 0 }
    #[inline] pub fn is_promotion(self) -> bool { self.flags() & 8 != 0 }

    pub fn promo_piece(self) -> PieceType {
        match self.flags() & 3 {
            0 => PieceType::Knight,
            1 => PieceType::Bishop,
            2 => PieceType::Rook,
            _ => PieceType::Queen,
        }
    }

    pub fn to_uci(self) -> String {
        let sq = |s: Square| format!("{}{}", (b'a' + s.0 % 8) as char, (b'1' + s.0 / 8) as char);
        let mut out = format!("{}{}", sq(self.from()), sq(self.to()));
        if self.is_promotion() {
            out.push(['n', 'b', 'r', 'q'][(self.flags() & 3) as usize]);
        }
        out
    }
}

/// Fixed-size list: no heap allocation. 218 is the max legal moves in any position.
pub struct MoveList {
    moves: [Move; 256],
    len: usize,
}

impl MoveList {
    #[inline] pub fn new() -> Self { MoveList { moves: [Move(0); 256], len: 0 } }
    #[inline] pub fn push(&mut self, m: Move) { self.moves[self.len] = m; self.len += 1; }
    #[inline] pub fn len(&self) -> usize { self.len }
    #[inline] pub fn iter(&self) -> std::slice::Iter<'_, Move> { self.moves[..self.len].iter() }
}

fn add_targets(list: &mut MoveList, from: Square, targets: Bitboard, their: Bitboard) {
    for to in targets {
        let flag = if their.0 >> to.0 & 1 != 0 { CAPTURE } else { QUIET };
        list.push(Move::new(from, to, flag));
    }
}

fn push_promos(list: &mut MoveList, from: Square, to: Square, capture: bool) {
    let base = if capture { PROMO_CAPTURE } else { PROMO };
    for i in 0..4 {
        list.push(Move::new(from, to, base + i));
    }
}

impl Board {
    pub fn pseudo_legal_moves(&self) -> MoveList {
        let mut list = MoveList::new();
        let us = self.side_to_move;
        let them = enemy(us);
        let our = self.colors[us as usize];
        let their = self.colors[them as usize];
        let occ = our | their;

        // Knights
        for from in self.pieces[PieceType::Knight as usize] & our {
            let t = Bitboard(KNIGHT_ATTACKS[from.0 as usize]) & !our;
            add_targets(&mut list, from, t, their);
        }
        // Bishops
        for from in self.pieces[PieceType::Bishop as usize] & our {
            add_targets(&mut list, from, bishop_attacks(from, occ) & !our, their);
        }
        // Rooks
        for from in self.pieces[PieceType::Rook as usize] & our {
            add_targets(&mut list, from, rook_attacks(from, occ) & !our, their);
        }
        // Queens
        for from in self.pieces[PieceType::Queen as usize] & our {
            add_targets(&mut list, from, queen_attacks(from, occ) & !our, their);
        }
        // King
        for from in self.pieces[PieceType::King as usize] & our {
            let t = Bitboard(KING_ATTACKS[from.0 as usize]) & !our;
            add_targets(&mut list, from, t, their);
        }

        // Castling (king's destination square is checked by the legality filter)
        let base: u8 = if us == Color::White { 0 } else { 56 };
        let (ks, qs) = if us == Color::White { (WK, WQ) } else { (BK, BQ) };
        if self.castling & ks != 0
            && occ.0 & (0b0110_0000u64 << base) == 0
            && !self.is_attacked(Square(base + 4), them, occ)
            && !self.is_attacked(Square(base + 5), them, occ)
        {
            list.push(Move::new(Square(base + 4), Square(base + 6), KING_CASTLE));
        }
        if self.castling & qs != 0
            && occ.0 & (0b0000_1110u64 << base) == 0
            && !self.is_attacked(Square(base + 4), them, occ)
            && !self.is_attacked(Square(base + 3), them, occ)
        {
            list.push(Move::new(Square(base + 4), Square(base + 2), QUEEN_CASTLE));
        }

        // Pawns
        let (dir, start_rank, last_rank): (i8, u8, u8) =
            if us == Color::White { (8, 1, 7) } else { (-8, 6, 0) };
        for from in self.pieces[PieceType::Pawn as usize] & our {
            let one = Square((from.0 as i8 + dir) as u8);
            if occ.0 >> one.0 & 1 == 0 {
                if one.0 / 8 == last_rank {
                    push_promos(&mut list, from, one, false);
                } else {
                    list.push(Move::new(from, one, QUIET));
                    if from.0 / 8 == start_rank {
                        let two = Square((from.0 as i8 + 2 * dir) as u8);
                        if occ.0 >> two.0 & 1 == 0 {
                            list.push(Move::new(from, two, DOUBLE_PUSH));
                        }
                    }
                }
            }
            let attacks = Bitboard(PAWN_ATTACKS[us as usize][from.0 as usize]);
            for to in attacks & their {
                if to.0 / 8 == last_rank {
                    push_promos(&mut list, from, to, true);
                } else {
                    list.push(Move::new(from, to, CAPTURE));
                }
            }
            if let Some(ep) = self.ep_square {
                if attacks.0 >> ep.0 & 1 != 0 {
                    list.push(Move::new(from, ep, EP));
                }
            }
        }
        list
    }

    /// Simple, correct legality: make each move on a copy and reject it
    /// if it leaves our own king attacked. (Fast version comes later.)
    pub fn legal_moves(&self) -> MoveList {
        let us = self.side_to_move;
        let mut out = MoveList::new();
        for &m in self.pseudo_legal_moves().iter() {
            let mut next = *self;
            next.make_move(m);
            if !next.king_attacked(us) {
                out.push(m);
            }
        }
        out
    }
}
