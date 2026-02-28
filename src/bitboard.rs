use crate::types::*;
use std::sync::OnceLock;

pub const FILE_A: u64 = 0x0101_0101_0101_0101;
pub const FILE_B: u64 = FILE_A << 1;
pub const FILE_G: u64 = FILE_A << 6;
pub const FILE_H: u64 = 0x8080_8080_8080_8080;
pub const NOT_FILE_A: u64 = !FILE_A;
pub const NOT_FILE_H: u64 = !FILE_H;
pub const NOT_FILE_AB: u64 = !(FILE_A | FILE_B);
pub const NOT_FILE_GH: u64 = !(FILE_G | FILE_H);

pub const RANK_1: u64 = 0xFF;
pub const RANK_2: u64 = RANK_1 << 8;
pub const RANK_3: u64 = RANK_1 << 16;
pub const RANK_4: u64 = RANK_1 << 24;
pub const RANK_5: u64 = RANK_1 << 32;
pub const RANK_6: u64 = RANK_1 << 40;
pub const RANK_7: u64 = RANK_1 << 48;
pub const RANK_8: u64 = RANK_1 << 56;

static KNIGHT_ATTACKS: OnceLock<[u64; 64]> = OnceLock::new();
static KING_ATTACKS: OnceLock<[u64; 64]> = OnceLock::new();

pub fn init_tables() {
    KNIGHT_ATTACKS.get_or_init(|| {
        let mut table = [0u64; 64];
        for sq in 0..64u8 {
            let bb = 1u64 << sq;
            let mut atk = 0u64;
            atk |= (bb << 17) & NOT_FILE_A; // up 2 right 1
            atk |= (bb << 15) & NOT_FILE_H; // up 2 left 1
            atk |= (bb << 10) & NOT_FILE_AB; // up 1 right 2
            atk |= (bb << 6) & NOT_FILE_GH; // up 1 left 2
            atk |= (bb >> 17) & NOT_FILE_H; // down 2 left 1
            atk |= (bb >> 15) & NOT_FILE_A; // down 2 right 1
            atk |= (bb >> 10) & NOT_FILE_GH; // down 1 left 2
            atk |= (bb >> 6) & NOT_FILE_AB; // down 1 right 2
            table[sq as usize] = atk;
        }
        table
    });
    KING_ATTACKS.get_or_init(|| {
        let mut table = [0u64; 64];
        for sq in 0..64u8 {
            let bb = 1u64 << sq;
            let mut atk = 0u64;
            atk |= (bb << 8); // up
            atk |= (bb >> 8); // down
            atk |= (bb << 1) & NOT_FILE_A; // right
            atk |= (bb >> 1) & NOT_FILE_H; // left
            atk |= (bb << 9) & NOT_FILE_A; // up-right
            atk |= (bb << 7) & NOT_FILE_H; // up-left
            atk |= (bb >> 7) & NOT_FILE_A; // down-right
            atk |= (bb >> 9) & NOT_FILE_H; // down-left
            table[sq as usize] = atk;
        }
        table
    });
}

#[inline(always)]
pub fn knight_attacks(sq: Square) -> u64 {
    KNIGHT_ATTACKS.get().unwrap()[sq as usize]
}

#[inline(always)]
pub fn king_attacks(sq: Square) -> u64 {
    KING_ATTACKS.get().unwrap()[sq as usize]
}

#[inline(always)]
pub fn pawn_attacks(color: Color, sq: Square) -> u64 {
    let bb = 1u64 << sq;
    if color == WHITE {
        ((bb << 7) & NOT_FILE_H) | ((bb << 9) & NOT_FILE_A)
    } else {
        ((bb >> 7) & NOT_FILE_A) | ((bb >> 9) & NOT_FILE_H)
    }
}

#[inline(always)]
pub fn pawn_attacks_bb(color: Color, pawns: u64) -> u64 {
    if color == WHITE {
        ((pawns << 7) & NOT_FILE_H) | ((pawns << 9) & NOT_FILE_A)
    } else {
        ((pawns >> 7) & NOT_FILE_A) | ((pawns >> 9) & NOT_FILE_H)
    }
}

// Ray-based sliding attacks (no magic bitboards - simpler, fast enough)
pub fn bishop_attacks(sq: Square, occ: u64) -> u64 {
    let mut attacks = 0u64;
    let dirs: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
    let r0 = (sq / 8) as i8;
    let f0 = (sq % 8) as i8;
    for &(dr, df) in &dirs {
        let mut r = r0 + dr;
        let mut f = f0 + df;
        while r >= 0 && r < 8 && f >= 0 && f < 8 {
            let s = (r * 8 + f) as u8;
            let bit = 1u64 << s;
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

pub fn rook_attacks(sq: Square, occ: u64) -> u64 {
    let mut attacks = 0u64;
    let dirs: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    let r0 = (sq / 8) as i8;
    let f0 = (sq % 8) as i8;
    for &(dr, df) in &dirs {
        let mut r = r0 + dr;
        let mut f = f0 + df;
        while r >= 0 && r < 8 && f >= 0 && f < 8 {
            let s = (r * 8 + f) as u8;
            let bit = 1u64 << s;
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

#[inline(always)]
pub fn queen_attacks(sq: Square, occ: u64) -> u64 {
    bishop_attacks(sq, occ) | rook_attacks(sq, occ)
}

// Bit manipulation helpers
#[inline(always)]
pub fn lsb(bb: u64) -> Square {
    bb.trailing_zeros() as u8
}

#[inline(always)]
pub fn pop_lsb(bb: &mut u64) -> Square {
    let sq = bb.trailing_zeros() as u8;
    *bb &= *bb - 1;
    sq
}

#[inline(always)]
pub fn popcount(bb: u64) -> u32 {
    bb.count_ones()
}
