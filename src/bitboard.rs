#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Bitboard(pub u64);

impl Bitboard {
    pub const EMPTY: Self = Bitboard(0);
    #[inline] pub fn lsb(self) -> Square { Square(self.0.trailing_zeros() as u8) }
    #[inline] pub fn pop_lsb(&mut self) -> Square {
        let s = self.lsb();
        self.0 &= self.0 - 1;
        s
    }
    #[inline] pub fn count(self) -> u32 { self.0.count_ones() }
}

impl std::ops::BitOr for Bitboard { type Output = Self; fn bitor(self, o: Self) -> Self { Self(self.0 | o.0) } }
impl std::ops::BitAnd for Bitboard { type Output = Self; fn bitand(self, o: Self) -> Self { Self(self.0 & o.0) } }
impl std::ops::Not for Bitboard { type Output = Self; fn not(self) -> Self { Self(!self.0) } }

impl Iterator for Bitboard {
    type Item = Square;
    #[inline]
    fn next(&mut self) -> Option<Square> {
        if self.0 == 0 { None } else { Some(self.pop_lsb()) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Square(pub u8);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Color { White, Black }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PieceType { Pawn, Knight, Bishop, Rook, Queen, King }

const fn knight_attacks_for(sq: usize) -> u64 {
    let b = 1u64 << sq;
    let not_a  = 0xfefefefefefefefe;
    let not_ab = 0xfcfcfcfcfcfcfcfc;
    let not_h  = 0x7f7f7f7f7f7f7f7f;
    let not_gh = 0x3f3f3f3f3f3f3f3f;
    ((b << 17) & not_a) | ((b << 15) & not_h) | ((b << 10) & not_ab) | ((b << 6) & not_gh)
  | ((b >> 17) & not_h) | ((b >> 15) & not_a) | ((b >> 10) & not_gh) | ((b >> 6) & not_ab)
}

const fn build_knight_table() -> [u64; 64] {
    let mut t = [0; 64];
    let mut i = 0;
    while i < 64 { t[i] = knight_attacks_for(i); i += 1; }
    t
}
pub static KNIGHT_ATTACKS: [u64; 64] = build_knight_table();

const fn king_attacks_for(sq: usize) -> u64 {
    let b = 1u64 << sq;
    let not_a = 0xfefefefefefefefe;
    let not_h = 0x7f7f7f7f7f7f7f7f;
    (b << 8) | (b >> 8)
  | ((b << 1) & not_a) | ((b >> 1) & not_h)
  | ((b << 9) & not_a) | ((b << 7) & not_h)
  | ((b >> 7) & not_a) | ((b >> 9) & not_h)
}

// index 0 = White, 1 = Black
const fn pawn_attacks_for(color: usize, sq: usize) -> u64 {
    let b = 1u64 << sq;
    let not_a = 0xfefefefefefefefe;
    let not_h = 0x7f7f7f7f7f7f7f7f;
    if color == 0 {
        ((b << 7) & not_h) | ((b << 9) & not_a)
    } else {
        ((b >> 9) & not_h) | ((b >> 7) & not_a)
    }
}

const fn build_king_table() -> [u64; 64] {
    let mut t = [0; 64];
    let mut i = 0;
    while i < 64 { t[i] = king_attacks_for(i); i += 1; }
    t
}

const fn build_pawn_table() -> [[u64; 64]; 2] {
    let mut t = [[0; 64]; 2];
    let mut c = 0;
    while c < 2 {
        let mut i = 0;
        while i < 64 { t[c][i] = pawn_attacks_for(c, i); i += 1; }
        c += 1;
    }
    t
}

pub static KING_ATTACKS: [u64; 64] = build_king_table();
pub static PAWN_ATTACKS: [[u64; 64]; 2] = build_pawn_table();



#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pop_lsb_returns_squares_in_order() {
        let mut bb = Bitboard(0b1010_0000); // squares 5 and 7
        assert_eq!(bb.pop_lsb().0, 5);
        assert_eq!(bb.pop_lsb().0, 7);
        assert!(bb == Bitboard::EMPTY);
    }

    #[test]
    fn knight_on_a1_attacks_b3_and_c2() {
        // a1 = 0, b3 = 17, c2 = 10
        assert_eq!(KNIGHT_ATTACKS[0], (1u64 << 17) | (1u64 << 10));
    }

    #[test]
fn king_on_a1_has_3_moves() {
    assert_eq!(KING_ATTACKS[0].count_ones(), 3);
}

#[test]
fn king_in_center_has_8_moves() {
    assert_eq!(KING_ATTACKS[27].count_ones(), 8); // d4
}

#[test]
fn white_pawn_on_e4_attacks_d5_and_f5() {
    // e4 = 28, d5 = 35, f5 = 37
    assert_eq!(PAWN_ATTACKS[0][28], (1u64 << 35) | (1u64 << 37));
}

#[test]
fn pawn_on_a_file_attacks_one_square() {
    assert_eq!(PAWN_ATTACKS[0][8].count_ones(), 1);  // white a2
    assert_eq!(PAWN_ATTACKS[1][55].count_ones(), 1); // black h7
}
}
