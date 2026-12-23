use crate::bitboard::{Bitboard, Square};
use std::sync::OnceLock;

const ROOK_DIRS: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const BISHOP_DIRS: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

#[derive(Clone, Copy, Default)]
struct Magic {
    mask: u64,
    magic: u64,
    shift: u32,
    offset: usize,
}

struct Tables {
    rook: [Magic; 64],
    bishop: [Magic; 64],
    table: Vec<u64>, // rook and bishop entries share one table
}

static TABLES: OnceLock<Tables> = OnceLock::new();

#[inline]
fn tables() -> &'static Tables {
    TABLES.get_or_init(build_tables)
}

// ---------- slow reference attacks (used only to build tables) ----------

fn slow_attacks(sq: usize, occ: u64, dirs: &[(i8, i8)]) -> u64 {
    let mut attacks = 0u64;
    for &(dr, df) in dirs {
        let mut r = (sq / 8) as i8 + dr;
        let mut f = (sq % 8) as i8 + df;
        while (0..8).contains(&r) && (0..8).contains(&f) {
            let bit = 1u64 << (r * 8 + f);
            attacks |= bit;
            if occ & bit != 0 {
                break;
            }
            r += dr;
            f += df;
        }
    }
    attacks
}

// Squares whose occupancy matters (edges never do, the ray ends there anyway)
fn relevant_mask(sq: usize, dirs: &[(i8, i8)]) -> u64 {
    let mut mask = 0u64;
    for &(dr, df) in dirs {
        let mut r = (sq / 8) as i8 + dr;
        let mut f = (sq % 8) as i8 + df;
        while (0..8).contains(&(r + dr)) && (0..8).contains(&(f + df)) {
            mask |= 1u64 << (r * 8 + f);
            r += dr;
            f += df;
        }
    }
    mask
}

// ---------- magic number search ----------

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    // Few set bits => much more likely to be a valid magic
    fn sparse(&mut self) -> u64 {
        self.next() & self.next() & self.next()
    }
}

fn build_piece(
    dirs: &[(i8, i8)],
    magics: &mut [Magic; 64],
    table: &mut Vec<u64>,
    rng: &mut Rng,
) {
    for sq in 0..64 {
        let mask = relevant_mask(sq, dirs);
        let bits = mask.count_ones();
        let size = 1usize << bits;
        let shift = 64 - bits;

        // Enumerate every subset of the mask (carry-rippler trick)
        let mut occs = Vec::with_capacity(size);
        let mut atts = Vec::with_capacity(size);
        let mut subset = 0u64;
        loop {
            occs.push(subset);
            atts.push(slow_attacks(sq, subset, dirs));
            subset = subset.wrapping_sub(mask) & mask;
            if subset == 0 {
                break;
            }
        }

        let mut local = vec![0u64; size];
        let magic = loop {
            let m = rng.sparse();
            if (mask.wrapping_mul(m) >> 56).count_ones() < 6 {
                continue;
            }
            let mut used = vec![false; size];
            let mut ok = true;
            for i in 0..size {
                let idx = (occs[i].wrapping_mul(m) >> shift) as usize;
                if !used[idx] {
                    used[idx] = true;
                    local[idx] = atts[i];
                } else if local[idx] != atts[i] {
                    ok = false; // bad collision
                    break;
                }
            }
            if ok {
                break m;
            }
        };

        magics[sq] = Magic { mask, magic, shift, offset: table.len() };
        table.extend_from_slice(&local);
    }
}

fn build_tables() -> Tables {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut rook = [Magic::default(); 64];
    let mut bishop = [Magic::default(); 64];
    let mut table = Vec::new();
    build_piece(&ROOK_DIRS, &mut rook, &mut table, &mut rng);
    build_piece(&BISHOP_DIRS, &mut bishop, &mut table, &mut rng);
    Tables { rook, bishop, table }
}

// ---------- public lookups ----------

#[inline]
pub fn rook_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    let t = tables();
    let m = &t.rook[sq.0 as usize];
    let idx = ((occ.0 & m.mask).wrapping_mul(m.magic) >> m.shift) as usize;
    Bitboard(t.table[m.offset + idx])
}

#[inline]
pub fn bishop_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    let t = tables();
    let m = &t.bishop[sq.0 as usize];
    let idx = ((occ.0 & m.mask).wrapping_mul(m.magic) >> m.shift) as usize;
    Bitboard(t.table[m.offset + idx])
}

#[inline]
pub fn queen_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    rook_attacks(sq, occ) | bishop_attacks(sq, occ)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rook_on_empty_board_hits_14_squares() {
        assert_eq!(rook_attacks(Square(0), Bitboard(0)).count(), 14);
    }

    #[test]
    fn rook_a1_blocked_on_a4() {
        let occ = Bitboard(1u64 << 24); // a4
        // a2, a3, a4 (capture) + b1..h1 = 3 + 7
        assert_eq!(rook_attacks(Square(0), occ).count(), 10);
    }

    #[test]
    fn magics_match_slow_reference_everywhere() {
        let mut rng = Rng(12345);
        for sq in 0..64usize {
            for _ in 0..200 {
                let occ = rng.next() & rng.next(); // random-ish occupancy
                let r = rook_attacks(Square(sq as u8), Bitboard(occ)).0;
                let b = bishop_attacks(Square(sq as u8), Bitboard(occ)).0;
                assert_eq!(r, slow_attacks(sq, occ, &ROOK_DIRS));
                assert_eq!(b, slow_attacks(sq, occ, &BISHOP_DIRS));
            }
        }
    }
}
