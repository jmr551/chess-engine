use crate::types::Square;

// Magic bitboard tables for O(1) sliding piece attack lookups.
// Magics are found at init time using brute-force with a fixed-seed PRNG.

const BISHOP_TABLE_SIZE: usize = 5248;
const ROOK_TABLE_SIZE: usize = 102400;

static mut BISHOP_TABLE: [u64; BISHOP_TABLE_SIZE] = [0u64; BISHOP_TABLE_SIZE];
static mut ROOK_TABLE: [u64; ROOK_TABLE_SIZE] = [0u64; ROOK_TABLE_SIZE];

static mut BISHOP_MASKS: [u64; 64] = [0u64; 64];
static mut BISHOP_MAGICS_NUM: [u64; 64] = [0u64; 64];
static mut BISHOP_SHIFTS: [u32; 64] = [0u32; 64];
static mut BISHOP_OFFSETS: [usize; 64] = [0usize; 64];

static mut ROOK_MASKS: [u64; 64] = [0u64; 64];
static mut ROOK_MAGICS_NUM: [u64; 64] = [0u64; 64];
static mut ROOK_SHIFTS: [u32; 64] = [0u32; 64];
static mut ROOK_OFFSETS: [usize; 64] = [0usize; 64];

// Number of relevant bits per square
const BISHOP_BITS: [u32; 64] = [
    6, 5, 5, 5, 5, 5, 5, 6,
    5, 5, 5, 5, 5, 5, 5, 5,
    5, 5, 7, 7, 7, 7, 5, 5,
    5, 5, 7, 9, 9, 7, 5, 5,
    5, 5, 7, 9, 9, 7, 5, 5,
    5, 5, 7, 7, 7, 7, 5, 5,
    5, 5, 5, 5, 5, 5, 5, 5,
    6, 5, 5, 5, 5, 5, 5, 6,
];

const ROOK_BITS: [u32; 64] = [
    12, 11, 11, 11, 11, 11, 11, 12,
    11, 10, 10, 10, 10, 10, 10, 11,
    11, 10, 10, 10, 10, 10, 10, 11,
    11, 10, 10, 10, 10, 10, 10, 11,
    11, 10, 10, 10, 10, 10, 10, 11,
    11, 10, 10, 10, 10, 10, 10, 11,
    11, 10, 10, 10, 10, 10, 10, 11,
    12, 11, 11, 11, 11, 11, 11, 12,
];

// Simple xorshift64 PRNG
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    // Sparse random number (good for magic candidates)
    fn sparse(&mut self) -> u64 {
        self.next() & self.next() & self.next()
    }
}

fn bishop_mask(sq: u32) -> u64 {
    let r = (sq / 8) as i32;
    let f = (sq % 8) as i32;
    let mut mask = 0u64;
    for &(dr, df) in &[(1i32, 1i32), (1, -1), (-1, 1), (-1, -1)] {
        let (mut cr, mut cf) = (r + dr, f + df);
        while cr > 0 && cr < 7 && cf > 0 && cf < 7 {
            mask |= 1u64 << (cr * 8 + cf);
            cr += dr;
            cf += df;
        }
    }
    mask
}

fn rook_mask(sq: u32) -> u64 {
    let r = (sq / 8) as i32;
    let f = (sq % 8) as i32;
    let mut mask = 0u64;
    for cf in (f + 1)..7 { mask |= 1u64 << (r * 8 + cf); }
    for cf in 1..f { mask |= 1u64 << (r * 8 + cf); }
    for cr in (r + 1)..7 { mask |= 1u64 << (cr * 8 + f); }
    for cr in 1..r { mask |= 1u64 << (cr * 8 + f); }
    mask
}

fn sliding_attacks(sq: u32, occ: u64, is_bishop: bool) -> u64 {
    let r = (sq / 8) as i32;
    let f = (sq % 8) as i32;
    let mut attacks = 0u64;
    let dirs: &[(i32, i32)] = if is_bishop {
        &[(1, 1), (1, -1), (-1, 1), (-1, -1)]
    } else {
        &[(1, 0), (-1, 0), (0, 1), (0, -1)]
    };
    for &(dr, df) in dirs {
        let (mut cr, mut cf) = (r + dr, f + df);
        while cr >= 0 && cr < 8 && cf >= 0 && cf < 8 {
            let bit = 1u64 << (cr * 8 + cf);
            attacks |= bit;
            if occ & bit != 0 { break; }
            cr += dr;
            cf += df;
        }
    }
    attacks
}

// Enumerate all subsets of a mask using Carry-Rippler
fn index_to_occ(index: usize, mask: u64) -> u64 {
    let mut occ = 0u64;
    let mut m = mask;
    let mut i = index;
    while m != 0 {
        let lsb = m & m.wrapping_neg();
        if i & 1 != 0 {
            occ |= lsb;
        }
        m &= m - 1;
        i >>= 1;
    }
    occ
}

fn find_magic(sq: u32, bits: u32, is_bishop: bool, rng: &mut Rng) -> (u64, Vec<u64>) {
    let mask = if is_bishop { bishop_mask(sq) } else { rook_mask(sq) };
    let shift = 64 - bits;
    let n = 1usize << mask.count_ones();
    let table_size = 1usize << bits;

    // Precompute all occupancies and their attacks
    let mut occupancies = vec![0u64; n];
    let mut attacks = vec![0u64; n];
    for i in 0..n {
        occupancies[i] = index_to_occ(i, mask);
        attacks[i] = sliding_attacks(sq, occupancies[i], is_bishop);
    }

    // Try random magics until one works
    let mut used = vec![0u64; table_size];
    loop {
        let magic = rng.sparse();

        // Quick check: top bits must have enough set bits
        if ((mask.wrapping_mul(magic)) >> 56).count_ones() < 6 {
            continue;
        }

        // Clear used table
        for v in used.iter_mut() { *v = 0; }

        let mut fail = false;
        for i in 0..n {
            let index = ((occupancies[i].wrapping_mul(magic)) >> shift) as usize;
            if used[index] == 0 {
                used[index] = attacks[i];
            } else if used[index] != attacks[i] {
                fail = true;
                break;
            }
        }

        if !fail {
            return (magic, used);
        }
    }
}

pub fn init_magics() {
    let mut rng = Rng(1070372);

    // Initialize bishop magics
    let mut offset = 0usize;
    for sq in 0..64u32 {
        let mask = bishop_mask(sq);
        let bits = BISHOP_BITS[sq as usize];
        let (magic, table) = find_magic(sq, bits, true, &mut rng);

        unsafe {
            BISHOP_MASKS[sq as usize] = mask;
            BISHOP_MAGICS_NUM[sq as usize] = magic;
            BISHOP_SHIFTS[sq as usize] = 64 - bits;
            BISHOP_OFFSETS[sq as usize] = offset;
            for (i, &val) in table.iter().enumerate() {
                BISHOP_TABLE[offset + i] = val;
            }
        }

        offset += table.len();
    }

    // Initialize rook magics
    let mut offset = 0usize;
    for sq in 0..64u32 {
        let mask = rook_mask(sq);
        let bits = ROOK_BITS[sq as usize];
        let (magic, table) = find_magic(sq, bits, false, &mut rng);

        unsafe {
            ROOK_MASKS[sq as usize] = mask;
            ROOK_MAGICS_NUM[sq as usize] = magic;
            ROOK_SHIFTS[sq as usize] = 64 - bits;
            ROOK_OFFSETS[sq as usize] = offset;
            for (i, &val) in table.iter().enumerate() {
                ROOK_TABLE[offset + i] = val;
            }
        }

        offset += table.len();
    }
}

#[inline(always)]
pub fn bishop_attacks(sq: Square, occ: u64) -> u64 {
    unsafe {
        let mask = *BISHOP_MASKS.get_unchecked(sq as usize);
        let magic = *BISHOP_MAGICS_NUM.get_unchecked(sq as usize);
        let shift = *BISHOP_SHIFTS.get_unchecked(sq as usize);
        let offset = *BISHOP_OFFSETS.get_unchecked(sq as usize);
        let index = ((occ & mask).wrapping_mul(magic) >> shift) as usize;
        *BISHOP_TABLE.get_unchecked(offset + index)
    }
}

#[inline(always)]
pub fn rook_attacks(sq: Square, occ: u64) -> u64 {
    unsafe {
        let mask = *ROOK_MASKS.get_unchecked(sq as usize);
        let magic = *ROOK_MAGICS_NUM.get_unchecked(sq as usize);
        let shift = *ROOK_SHIFTS.get_unchecked(sq as usize);
        let offset = *ROOK_OFFSETS.get_unchecked(sq as usize);
        let index = ((occ & mask).wrapping_mul(magic) >> shift) as usize;
        *ROOK_TABLE.get_unchecked(offset + index)
    }
}

#[inline(always)]
pub fn queen_attacks(sq: Square, occ: u64) -> u64 {
    bishop_attacks(sq, occ) | rook_attacks(sq, occ)
}
