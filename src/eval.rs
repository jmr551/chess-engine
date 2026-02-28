use crate::bitboard::*;
use crate::board::{Board, zobrist};
use crate::types::*;

// Pawn hash table for caching pawn structure evaluation
#[derive(Clone, Copy, Default)]
struct PawnEntry {
    key: u64,
    mg: [i32; 2],
    eg: [i32; 2],
    passed: [u64; 2], // bitboards of passed pawns per side
}

pub struct PawnTable {
    table: Vec<PawnEntry>,
    mask: usize,
}

impl PawnTable {
    pub fn new() -> Self {
        let size = 16384; // 16K entries, small but effective
        PawnTable {
            table: vec![PawnEntry::default(); size],
            mask: size - 1,
        }
    }
}

// Global pawn table (thread-local for safety)
static mut PAWN_TABLE: Option<PawnTable> = None;

pub fn init_pawn_table() {
    unsafe {
        PAWN_TABLE = Some(PawnTable::new());
    }
}

fn pawn_table() -> &'static mut PawnTable {
    unsafe { PAWN_TABLE.as_mut().unwrap() }
}

/// Compute a hash key for just the pawns
pub fn pawn_hash(board: &Board) -> u64 {
    let z = zobrist();
    let mut h = 0u64;
    for color in 0..2usize {
        let mut bb = board.pieces[color][PAWN as usize];
        while bb != 0 {
            let sq = pop_lsb(&mut bb);
            h ^= z.piece_sq[color][PAWN as usize][sq as usize];
        }
    }
    h
}

// PeSTO piece values
const MG_VALUE: [i32; 6] = [82, 337, 365, 477, 1025, 0];
const EG_VALUE: [i32; 6] = [94, 281, 297, 512, 936, 0];

// Phase weights
const PHASE_WEIGHT: [i32; 6] = [0, 1, 1, 2, 4, 0];
const TOTAL_PHASE: i32 = 24;

// PeSTO Piece-Square Tables (from White's perspective, a1 = index 0)
// Source: Chess Programming Wiki PeSTO page

const MG_PAWN_TABLE: [i32; 64] = [
      0,   0,   0,   0,   0,   0,  0,   0,
     98, 134,  61,  95,  68, 126, 34, -11,
     -6,   7,  26,  31,  65,  56, 25, -20,
    -14,  13,   6,  21,  23,  12, 17, -23,
    -27,  -2,  -5,  12,  17,   6, 10, -25,
    -26,  -4,  -4, -10,   3,   3, 33, -12,
    -35,  -1, -20, -23, -15,  24, 38, -22,
      0,   0,   0,   0,   0,   0,  0,   0,
];

const EG_PAWN_TABLE: [i32; 64] = [
      0,   0,   0,   0,   0,   0,   0,   0,
    178, 173, 158, 134, 147, 132, 165, 187,
     94, 100,  85,  67,  56,  53,  82,  84,
     32,  24,  13,   5,  -2,   4,  17,  17,
     13,   9,  -3,  -7,  -7,  -8,   3,  -1,
      4,   7,  -6,   1,   0,  -5,  -1,  -8,
     13,   8,   8,  10,  13,   0,   2,  -7,
      0,   0,   0,   0,   0,   0,   0,   0,
];

const MG_KNIGHT_TABLE: [i32; 64] = [
    -167, -89, -34, -49,  61, -97, -15, -107,
     -73, -41,  72,  36,  23,  62,   7,  -17,
     -47,  60,  37,  65,  84, 129,  73,   44,
      -9,  17,  19,  53,  37,  69,  18,   22,
     -13,   4,  16,  13,  28,  19,  21,   -8,
     -23,  -9,  12,  10,  19,  17,  25,  -16,
     -29, -53, -12,  -3,  -1,  18, -14,  -19,
    -105, -21, -58, -33, -17, -28, -19,  -23,
];

const EG_KNIGHT_TABLE: [i32; 64] = [
    -58, -38, -13, -28, -31, -27, -63, -99,
    -25,  -8, -25,  -2,  -9, -25, -24, -52,
    -24, -20,  10,   9,  -1,  -9, -19, -41,
    -17,   3,  22,  22,  22,  11,   8, -18,
    -18,  -6,  16,  25,  16,  17,   4, -18,
    -23,  -3,  -1,  15,  10,  -3, -20, -22,
    -42, -20, -10,  -5,  -2, -20, -23, -44,
    -29, -51, -23, -15, -22, -18, -50, -64,
];

const MG_BISHOP_TABLE: [i32; 64] = [
    -29,   4, -82, -37, -25, -42,   7,  -8,
    -26,  16, -18, -13,  30,  59,  18, -47,
    -16,  37,  43,  40,  35,  50,  37,  -2,
     -4,   5,  19,  50,  37,  37,   7,  -2,
     -6,  13,  13,  26,  34,  12,  10,   4,
      0,  15,  15,  15,  14,  27,  18,  10,
      4,  15,  16,   0,   7,  21,  33,   1,
    -33,  -3, -14, -21, -13, -12, -39, -21,
];

const EG_BISHOP_TABLE: [i32; 64] = [
    -14, -21, -11,  -8, -7,  -9, -17, -24,
     -8,  -4,   7, -12, -3, -13,  -4, -14,
      2,  -8,   0,  -1, -2,   6,   0,   4,
     -3,   9,  12,   9, 14,  10,   3,   2,
     -6,   3,  13,  19,  7,  10,  -3,  -9,
    -12,  -3,   8,  10, 13,   3,  -7, -15,
    -14, -18,  -7,  -1,  4,  -9, -15, -27,
    -23,  -9, -23,  -5, -9, -16,  -5, -17,
];

const MG_ROOK_TABLE: [i32; 64] = [
     32,  42,  32,  51, 63,  9,  31,  43,
     27,  32,  58,  62, 80, 67,  26,  44,
     -5,  19,  26,  36, 17, 45,  61,  16,
    -24, -11,   7,  26, 24, 35,  -8, -20,
    -36, -26, -12,  -1,  9, -7,   6, -23,
    -45, -25, -16, -17,  3,  0,  -5, -33,
    -44, -16, -20,  -9, -1, 11,  -6, -71,
    -19, -13,   1,  17, 16,  7, -37, -26,
];

const EG_ROOK_TABLE: [i32; 64] = [
    13, 10, 18, 15, 12,  12,   8,   5,
    11, 13, 13, 11, -3,   3,   8,   3,
     7,  7,  7,  5,  4,  -3,  -5,  -3,
     4,  3, 13,  1,  2,   1,  -1,   2,
     3,  5,  8,  4, -5,  -6,  -8, -11,
    -4,  0, -5, -1, -7, -12,  -8, -16,
    -6, -6,  0,  2, -9,  -9, -11,  -3,
    -9,  2,  3, -1, -5, -13,   4, -20,
];

const MG_QUEEN_TABLE: [i32; 64] = [
    -28,   0,  29,  12,  59,  44,  43,  45,
    -24, -39,  -5,   1, -16,  57,  28,  54,
    -13, -17,   7,   8,  29,  56,  47,  57,
    -27, -27, -16, -16,  -1,  17,  -2,   1,
     -9, -26,  -9, -10,  -2,  -4,   3,  -3,
    -14,   2, -11,  -2,  -5,   2,  14,   5,
    -35,  -8,  11,   2,   8,  15,  -3,   1,
     -1, -18,  -9,  11, -25, -31, -50, -27,
];

const EG_QUEEN_TABLE: [i32; 64] = [
     -9,  22,  22,  27,  27,  19,  10,  20,
    -17,  20,  32,  41,  58,  25,  30,   0,
    -20,   6,   9,  49,  47,  35,  19,   9,
      3,  22,  24,  45,  57,  40,  57,  36,
    -18,  28,  19,  47,  31,  34,  39,  23,
    -16, -27,  15,   6,   9,  17,  10,   5,
    -22, -23, -30, -16, -16, -23, -36, -32,
    -33, -28, -22, -43,  -5, -32, -20, -41,
];

const MG_KING_TABLE: [i32; 64] = [
    -65,  23,  16, -15, -56, -34,   2,  13,
     29,  -1, -20,  -7,  -8,  -4, -38, -29,
     -9,  24,   2, -16, -20,   6,  22, -22,
    -17, -20, -12, -27, -30, -25, -14, -36,
    -49,  -1, -27, -39, -46, -44, -33, -51,
    -14, -14, -22, -46, -44, -30, -15, -27,
      1,   7,  -8, -64, -43, -16,   9,   8,
    -15,  36,  12, -54,   8, -28,  24,  14,
];

const EG_KING_TABLE: [i32; 64] = [
    -74, -35, -18, -18, -11,  15,   4, -17,
    -12,  17,  14,  17,  17,  38,  23,  11,
     10,  17,  23,  15,  20,  45,  44,  13,
     -8,  22,  24,  27,  26,  33,  26,   3,
    -18,  -4,  21,  24,  27,  23,   9, -11,
    -19,  -3,  11,  21,  23,  16,   7,  -9,
    -27, -11,   4,  13,  14,   4,  -5, -17,
    -53, -34, -21, -11, -28, -14, -24, -43,
];

const MG_TABLES: [[i32; 64]; 6] = [
    MG_PAWN_TABLE,
    MG_KNIGHT_TABLE,
    MG_BISHOP_TABLE,
    MG_ROOK_TABLE,
    MG_QUEEN_TABLE,
    MG_KING_TABLE,
];

const EG_TABLES: [[i32; 64]; 6] = [
    EG_PAWN_TABLE,
    EG_KNIGHT_TABLE,
    EG_BISHOP_TABLE,
    EG_ROOK_TABLE,
    EG_QUEEN_TABLE,
    EG_KING_TABLE,
];

// Passed pawn bonuses by rank (from White's perspective, rank 2..7)
const PASSED_PAWN_MG: [i32; 8] = [0, 5, 10, 20, 35, 60, 100, 0];
const PASSED_PAWN_EG: [i32; 8] = [0, 10, 20, 40, 70, 120, 200, 0];

// Bishop pair bonus
const BISHOP_PAIR_MG: i32 = 30;
const BISHOP_PAIR_EG: i32 = 50;

// Rook on open/semi-open file
const ROOK_OPEN_FILE_MG: i32 = 20;
const ROOK_OPEN_FILE_EG: i32 = 15;
const ROOK_SEMI_OPEN_FILE_MG: i32 = 10;
const ROOK_SEMI_OPEN_FILE_EG: i32 = 8;
const ROOK_ON_7TH_MG: i32 = 30;
const ROOK_ON_7TH_EG: i32 = 40;
const ROOK_CUTOFF_KING_EG: i32 = 20; // rook on rank/file separating enemy king from center
const CONNECTED_ROOKS_MG: i32 = 10;
const CONNECTED_ROOKS_EG: i32 = 15;

// King safety: weight per attacker type in the king zone
const KING_ATTACK_WEIGHT: [i32; 6] = [0, 20, 20, 30, 45, 0]; // P, N, B, R, Q, K
// Safe check bonus: extra attack units if piece can give check on safe square
const SAFE_CHECK_BONUS: [i32; 6] = [0, 15, 12, 18, 25, 0]; // N, B, R, Q

// Quadratic king safety table: maps attack_units to penalty (scaled by units squared)
// attack_units = sum of weights of pieces attacking the king zone
// This makes 2 attackers much more dangerous than 1
const KING_SAFETY_THRESHOLD: i32 = 15; // Start applying penalty above this

// Pawn structure penalties
const DOUBLED_PAWN_MG: i32 = -10;
const DOUBLED_PAWN_EG: i32 = -20;
const ISOLATED_PAWN_MG: i32 = -15;
const ISOLATED_PAWN_EG: i32 = -20;
const BACKWARD_PAWN_MG: i32 = -10;
const BACKWARD_PAWN_EG: i32 = -15;
const CONNECTED_PAWN_MG: i32 = 5;
const CONNECTED_PAWN_EG: i32 = 8;

// Mobility bonuses (per legal square beyond minimum)
const KNIGHT_MOBILITY_MG: i32 = 4;
const KNIGHT_MOBILITY_EG: i32 = 4;
const BISHOP_MOBILITY_MG: i32 = 5;
const BISHOP_MOBILITY_EG: i32 = 5;
const ROOK_MOBILITY_MG: i32 = 3;
const ROOK_MOBILITY_EG: i32 = 4;
const QUEEN_MOBILITY_MG: i32 = 1;
const QUEEN_MOBILITY_EG: i32 = 2;

// King open file penalties
const KING_OPEN_FILE_MG: i32 = -25;
const KING_SEMI_OPEN_FILE_MG: i32 = -10;

// Bishop bad pawns: penalty per own pawn on same color complex as bishop
const BAD_BISHOP_PAWN_MG: i32 = -3;
const BAD_BISHOP_PAWN_EG: i32 = -5;

// Rook behind passed pawn bonus
const ROOK_BEHIND_PASSER_MG: i32 = 15;
const ROOK_BEHIND_PASSER_EG: i32 = 25;

// Space: bonus per safe square in center controlled by our pieces
const SPACE_BONUS_MG: i32 = 2;

// King pawn proximity: bonus per own pawn close to king in endgame
const KING_PAWN_PROXIMITY_EG: i32 = 5;

// Pawn shield for king
const PAWN_SHIELD_MG: i32 = 15; // per shield pawn

// Tempo bonus: side to move has a small advantage
const TEMPO_MG: i32 = 15;
const TEMPO_EG: i32 = 8;

// Knight outpost: knight on rank 4-6 protected by pawn, not attackable by enemy pawns
const KNIGHT_OUTPOST_MG: i32 = 25;
const KNIGHT_OUTPOST_EG: i32 = 15;

// Bishop outpost: bishop on rank 4-6 protected by pawn, not attackable by enemy pawns
const BISHOP_OUTPOST_MG: i32 = 15;
const BISHOP_OUTPOST_EG: i32 = 10;

// Free passer: passed pawn with no enemy pieces blocking path to promotion
const FREE_PASSER_MG: [i32; 8] = [0, 0, 5, 10, 20, 40, 60, 0];
const FREE_PASSER_EG: [i32; 8] = [0, 0, 10, 20, 40, 80, 120, 0];
const BLOCKED_PASSER_MG: i32 = -5;
const BLOCKED_PASSER_EG: i32 = -10;

// Piece threats: bonus for attacking higher-value enemy pieces
const THREAT_BY_PAWN_MG: i32 = 40;
const THREAT_BY_PAWN_EG: i32 = 20;
const THREAT_BY_MINOR_MG: i32 = 30;
const THREAT_BY_MINOR_EG: i32 = 20;
const THREAT_BY_ROOK_MG: i32 = 15;
const THREAT_BY_ROOK_EG: i32 = 10;

// Pawn storm: bonus for advancing pawns toward enemy king on opposite wing
const PAWN_STORM_MG: [i32; 8] = [0, 0, 0, 5, 10, 15, 20, 0];

// Enemy pawns storming our king: penalty by rank proximity (relative rank from enemy's view)
const ENEMY_STORM_MG: [i32; 8] = [0, 0, 0, -3, -8, -15, -25, 0];

// Pawn advancement bonus: EG bonus for advanced non-passed pawns (by relative rank)
const PAWN_ADVANCE_EG: [i32; 8] = [0, 0, 0, 0, 10, 25, 0, 0];

// Weak squares: bonus for controlling holes in enemy position
const WEAK_SQUARE_MG: i32 = 3;
const WEAK_SQUARE_EG: i32 = 2;

// Bishop long diagonal: bonus for bishop on long diagonal with good mobility
const BISHOP_LONG_DIAG_MG: i32 = 15;
const BISHOP_LONG_DIAG_EG: i32 = 10;

// Hanging pieces: penalty for undefended pieces attacked by enemy
const HANGING_PIECE_MG: i32 = 20;
const HANGING_PIECE_EG: i32 = 15;

// King centralization bonus in endgame
const KING_CENTER_EG: i32 = 8;

// King tropism: MG bonus for pieces close to enemy king
const KNIGHT_TROPISM_MG: i32 = 6;
const BISHOP_TROPISM_MG: i32 = 3;
const ROOK_TROPISM_MG: i32 = 3;
const QUEEN_TROPISM_MG: i32 = 4;
const QUEEN_TROPISM_EG: i32 = 3;

pub fn evaluate(board: &Board) -> i32 {
    let mut mg = [0i32; 2];
    let mut eg = [0i32; 2];
    let mut phase = 0i32;

    for color in 0..2usize {
        for piece in 0..6usize {
            let mut bb = board.pieces[color][piece];
            while bb != 0 {
                let sq = pop_lsb(&mut bb) as usize;
                let table_sq = if color == 0 { sq } else { sq ^ 56 };
                mg[color] += MG_VALUE[piece] + MG_TABLES[piece][table_sq];
                eg[color] += EG_VALUE[piece] + EG_TABLES[piece][table_sq];
                phase += PHASE_WEIGHT[piece];
            }
        }
    }

    let phase = phase.min(TOTAL_PHASE);

    // === Pawn structure (cached in pawn hash table) ===
    let pawn_key = pawn_hash(board);
    let pt = pawn_table();
    let pt_idx = (pawn_key as usize) & pt.mask;
    let cached = &pt.table[pt_idx];

    let (pawn_mg, pawn_eg, passed_pawns) = if cached.key == pawn_key {
        // Cache hit
        (cached.mg, cached.eg, cached.passed)
    } else {
        // Cache miss: evaluate pawn structure
        let mut pmg = [0i32; 2];
        let mut peg = [0i32; 2];
        let mut passed = [0u64; 2];

        for color in 0..2usize {
            let our_pawns = board.pieces[color][PAWN as usize];
            let their_pawns = board.pieces[color ^ 1][PAWN as usize];

            // === Passed pawns ===
            let mut pawns = our_pawns;
            while pawns != 0 {
                let sq = pop_lsb(&mut pawns);
                let file = (sq % 8) as usize;
                let rank = (sq / 8) as usize;
                let mut block_mask = FILE_MASKS[file];
                if file > 0 { block_mask |= FILE_MASKS[file - 1]; }
                if file < 7 { block_mask |= FILE_MASKS[file + 1]; }
                let ahead_mask = if color == 0 {
                    if rank < 7 { !0u64 << ((rank + 1) * 8) } else { 0 }
                } else {
                    if rank > 0 { (1u64 << (rank * 8)) - 1 } else { 0 }
                };
                let front_span = block_mask & ahead_mask;
                if front_span & their_pawns == 0 {
                    passed[color] |= 1u64 << sq;
                    let bonus_rank = if color == 0 { rank } else { 7 - rank };
                    pmg[color] += PASSED_PAWN_MG[bonus_rank];
                    peg[color] += PASSED_PAWN_EG[bonus_rank];
                    if front_span & our_pawns == 0 && bonus_rank >= 4 {
                        let support = if file > 0 { FILE_MASKS[file - 1] } else { 0 }
                            | if file < 7 { FILE_MASKS[file + 1] } else { 0 };
                        if support & our_pawns != 0 {
                            peg[color] += PASSED_PAWN_EG[bonus_rank] / 3;
                        }
                    }
                }
            }

            // === Doubled and isolated pawns ===
            for file in 0..8usize {
                let file_mask = FILE_MASKS[file];
                let pawns_on_file = popcount(our_pawns & file_mask);
                if pawns_on_file > 1 {
                    let extra = (pawns_on_file - 1) as i32;
                    pmg[color] += DOUBLED_PAWN_MG * extra;
                    peg[color] += DOUBLED_PAWN_EG * extra;
                }
            }
            let mut iso_pawns = our_pawns;
            while iso_pawns != 0 {
                let sq = pop_lsb(&mut iso_pawns);
                let file = (sq % 8) as usize;
                let mut adjacent = 0u64;
                if file > 0 { adjacent |= FILE_MASKS[file - 1]; }
                if file < 7 { adjacent |= FILE_MASKS[file + 1]; }
                if adjacent & our_pawns == 0 {
                    pmg[color] += ISOLATED_PAWN_MG;
                    peg[color] += ISOLATED_PAWN_EG;
                }
            }

            // === Connected pawns (defended by another pawn) ===
            let mut conn_pawns = our_pawns;
            while conn_pawns != 0 {
                let sq = pop_lsb(&mut conn_pawns);
                let defenders = pawn_attacks(
                    if color == 0 { BLACK } else { WHITE }, sq
                ) & our_pawns;
                if defenders != 0 {
                    pmg[color] += CONNECTED_PAWN_MG;
                    peg[color] += CONNECTED_PAWN_EG;
                }
            }

            // === Pawn advancement bonus (non-passed pawns) ===
            let mut adv_pawns = our_pawns;
            while adv_pawns != 0 {
                let sq = pop_lsb(&mut adv_pawns);
                let file = (sq % 8) as usize;
                let rank = (sq / 8) as usize;
                let bonus_rank = if color == 0 { rank } else { 7 - rank };
                if PAWN_ADVANCE_EG[bonus_rank] > 0 {
                    // Check if this is NOT a passed pawn
                    let mut block_mask = FILE_MASKS[file];
                    if file > 0 { block_mask |= FILE_MASKS[file - 1]; }
                    if file < 7 { block_mask |= FILE_MASKS[file + 1]; }
                    let ahead_mask = if color == 0 {
                        if rank < 7 { !0u64 << ((rank + 1) * 8) } else { 0 }
                    } else {
                        if rank > 0 { (1u64 << (rank * 8)) - 1 } else { 0 }
                    };
                    if block_mask & ahead_mask & their_pawns != 0 {
                        peg[color] += PAWN_ADVANCE_EG[bonus_rank];
                    }
                }
            }

            // === Backward pawns ===
            // A pawn is backward if no friendly pawns on adjacent files can support it
            // and the stop square is controlled by an enemy pawn.
            // Skip if the pawn is isolated (already penalized above).
            let mut bw_pawns = our_pawns;
            while bw_pawns != 0 {
                let sq = pop_lsb(&mut bw_pawns);
                let file = (sq % 8) as usize;
                let rank = sq / 8;

                let adj_files = if file > 0 { FILE_MASKS[file - 1] } else { 0 }
                    | if file < 7 { FILE_MASKS[file + 1] } else { 0 };

                // Skip isolated pawns — they're already penalized
                if adj_files & our_pawns == 0 {
                    continue;
                }

                // Behind or equal rank mask (friendly pawns that could support)
                let behind_eq = if color == 0 {
                    (1u64 << ((rank as usize + 1) * 8)) - 1
                } else {
                    !0u64 << (rank as usize * 8)
                };

                if adj_files & our_pawns & behind_eq == 0 {
                    let stop_sq = if color == 0 { sq + 8 } else { sq.wrapping_sub(8) };
                    if stop_sq < 64 {
                        let enemy_controls = pawn_attacks(
                            if color == 0 { WHITE } else { BLACK },
                            stop_sq,
                        ) & their_pawns;
                        if enemy_controls != 0 {
                            pmg[color] += BACKWARD_PAWN_MG;
                            peg[color] += BACKWARD_PAWN_EG;
                        }
                    }
                }
            }
        }

        // Store in pawn hash
        pt.table[pt_idx] = PawnEntry { key: pawn_key, mg: pmg, eg: peg, passed };
        (pmg, peg, passed)
    };

    mg[0] += pawn_mg[0];
    mg[1] += pawn_mg[1];
    eg[0] += pawn_eg[0];
    eg[1] += pawn_eg[1];

    // === Passed pawn king distance (uses cached passed pawn bitboards) ===
    for color in 0..2usize {
        let mut pp = passed_pawns[color];
        while pp != 0 {
            let sq = pop_lsb(&mut pp);
            let file = (sq % 8) as usize;
            let rank = (sq / 8) as usize;
            let bonus_rank = if color == 0 { rank } else { 7 - rank };
            if bonus_rank >= 2 {
                let promo_sq = if color == 0 { file as u8 + 56 } else { file as u8 };
                let our_king_dist = chebyshev(board.king_sq[color], promo_sq) as i32;
                let their_king_dist = chebyshev(board.king_sq[color ^ 1], promo_sq) as i32;
                let diff = their_king_dist - our_king_dist;
                let sign = if diff >= 0 { 1 } else { -1 };
                eg[color] += sign * diff * diff * 5;
            }
        }
    }

    // === Passed pawn free path / blocked passer (uses cached passed pawn bitboards) ===
    for color in 0..2usize {
        let enemy_occ = board.occupancy[color ^ 1];
        let mut pp = passed_pawns[color];
        while pp != 0 {
            let sq = pop_lsb(&mut pp);
            let file = (sq % 8) as usize;
            let rank = (sq / 8) as usize;
            let bonus_rank = if color == 0 { rank } else { 7 - rank };
            let ahead_mask = if color == 0 {
                if rank < 7 { !0u64 << ((rank + 1) * 8) } else { 0 }
            } else {
                if rank > 0 { (1u64 << (rank * 8)) - 1 } else { 0 }
            };
            let file_ahead = FILE_MASKS[file] & ahead_mask;
            if file_ahead & enemy_occ == 0 {
                mg[color] += FREE_PASSER_MG[bonus_rank];
                eg[color] += FREE_PASSER_EG[bonus_rank];
            } else {
                let stop_sq = if color == 0 { sq + 8 } else { sq.wrapping_sub(8) };
                if stop_sq < 64 && (1u64 << stop_sq) & enemy_occ != 0 {
                    mg[color] += BLOCKED_PASSER_MG;
                    eg[color] += BLOCKED_PASSER_EG;
                }
            }
        }
    }

    // === Passed pawn safe advance: bonus when stop square is not attacked by enemy ===
    for color in 0..2usize {
        let mut pp = passed_pawns[color];
        while pp != 0 {
            let sq = pop_lsb(&mut pp);
            let rank = (sq / 8) as usize;
            let bonus_rank = if color == 0 { rank } else { 7 - rank };
            if bonus_rank >= 2 && bonus_rank <= 6 {
                let stop_sq = if color == 0 { sq + 8 } else { sq.wrapping_sub(8) };
                if stop_sq < 64 && !board.is_square_attacked(stop_sq, (color ^ 1) as u8) {
                    // Safe to advance: small bonus scaled by rank
                    let advance_bonus = [0, 0, 5, 8, 15, 25, 40, 0];
                    eg[color] += advance_bonus[bonus_rank];
                }
            }
        }
    }

    // === Unstoppable passer: passed pawn that promotes before enemy king can reach ===
    if phase <= 8 {
        for color in 0..2usize {
            let mut pp = passed_pawns[color];
            while pp != 0 {
                let sq = pop_lsb(&mut pp);
                let file = (sq % 8) as usize;
                let rank = (sq / 8) as usize;
                let bonus_rank = if color == 0 { rank } else { 7 - rank };
                if bonus_rank >= 4 {
                    let promo_sq = if color == 0 { file as u8 + 56 } else { file as u8 };
                    let promo_dist = (7 - bonus_rank) as i32; // moves to promote
                    let enemy_king_dist = chebyshev(board.king_sq[color ^ 1], promo_sq) as i32;
                    // Opponent moves next, so they get 1 free tempo
                    let effective_dist = if board.side as usize == color {
                        promo_dist // our turn: we move first
                    } else {
                        promo_dist + 1 // their turn: they get a step closer
                    };
                    // Also check path is clear of ALL pieces (not just enemy)
                    let ahead_mask = if color == 0 {
                        if rank < 7 { !0u64 << ((rank + 1) * 8) } else { 0 }
                    } else {
                        if rank > 0 { (1u64 << (rank * 8)) - 1 } else { 0 }
                    };
                    let path_clear = FILE_MASKS[file] & ahead_mask & board.all == 0;
                    if path_clear && enemy_king_dist > effective_dist {
                        eg[color] += 150; // large bonus for unstoppable passer
                    }
                }
            }
        }
    }

    // === Rook behind passed pawn (uses cached passed pawn bitboards) ===
    for color in 0..2usize {
        let our_rooks = board.pieces[color][ROOK as usize];
        if our_rooks == 0 { continue; }
        let mut pp = passed_pawns[color];
        while pp != 0 {
            let sq = pop_lsb(&mut pp);
            let file = (sq % 8) as usize;
            let rank = (sq / 8) as usize;
            let behind_mask = if color == 0 {
                (1u64 << (rank * 8)) - 1
            } else {
                if rank < 7 { !0u64 << ((rank + 1) * 8) } else { 0 }
            };
            if FILE_MASKS[file] & behind_mask & our_rooks != 0 {
                mg[color] += ROOK_BEHIND_PASSER_MG;
                eg[color] += ROOK_BEHIND_PASSER_EG;
            }
        }
    }

    // === Minor piece imbalance: knights better with many pawns, bishops better with few ===
    {
        let total_pawns = (popcount(board.pieces[0][PAWN as usize])
            + popcount(board.pieces[1][PAWN as usize])) as i32;
        // Knight bonus: +3 MG/EG per pawn above 8 (closed position)
        // Knight penalty: -3 MG/EG per pawn below 8 (open position)
        // Bishop is the inverse
        let pawn_adj = (total_pawns - 8) * 3; // positive = many pawns
        for color in 0..2usize {
            let num_knights = popcount(board.pieces[color][KNIGHT as usize]) as i32;
            let num_bishops = popcount(board.pieces[color][BISHOP as usize]) as i32;
            // Knights prefer closed positions (many pawns)
            mg[color] += num_knights * pawn_adj;
            eg[color] += num_knights * pawn_adj;
            // Bishops prefer open positions (few pawns)
            mg[color] -= num_bishops * pawn_adj;
            eg[color] -= num_bishops * pawn_adj;
        }
    }

    // === Bishop pair (scaled by openness: fewer pawns = stronger bishop pair) ===
    for color in 0..2usize {
        if popcount(board.pieces[color][BISHOP as usize]) >= 2 {
            let total_pawns = (popcount(board.pieces[0][PAWN as usize])
                + popcount(board.pieces[1][PAWN as usize])) as i32;
            // Base bonus + extra per missing pawn pair (16 = max pawns)
            let open_scale = (16 - total_pawns) * 2; // 0..32 extra
            mg[color] += BISHOP_PAIR_MG + open_scale / 2;
            eg[color] += BISHOP_PAIR_EG + open_scale;
        }
    }

    // === Fianchetto bonus: bishop on g2/b2/g7/b7 with pawn shield nearby ===
    for color in 0..2usize {
        let bishops = board.pieces[color][BISHOP as usize];
        let our_pawns = board.pieces[color][PAWN as usize];
        let fia_sqs: [(u8, u64); 2] = if color == 0 {
            // White: g2(14) needs f2+h2, b2(9) needs a2+c2
            [(14, 1u64 << 13 | 1u64 << 15), (9, 1u64 << 8 | 1u64 << 10)]
        } else {
            // Black: g7(54) needs f7+h7, b7(49) needs a7+c7
            [(54, 1u64 << 53 | 1u64 << 55), (49, 1u64 << 48 | 1u64 << 50)]
        };
        for &(sq, shield) in &fia_sqs {
            if (1u64 << sq) & bishops != 0 && our_pawns & shield == shield {
                mg[color] += 15;
                eg[color] += 5;
            }
        }
    }

    // === Piece connectivity: bonus for pieces defended by other non-pawn pieces ===
    for color in 0..2usize {
        let our_pieces = board.occupancy[color] & !board.pieces[color][PAWN as usize]
            & !board.pieces[color][KING as usize];
        // Compute attack mask of all non-pawn, non-king pieces
        let mut defense = 0u64;
        let mut knights = board.pieces[color][KNIGHT as usize];
        while knights != 0 { let sq = pop_lsb(&mut knights); defense |= knight_attacks(sq); }
        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 { let sq = pop_lsb(&mut bishops); defense |= bishop_attacks(sq, board.all); }
        let mut rooks = board.pieces[color][ROOK as usize];
        while rooks != 0 { let sq = pop_lsb(&mut rooks); defense |= rook_attacks(sq, board.all); }
        let mut queens = board.pieces[color][QUEEN as usize];
        while queens != 0 { let sq = pop_lsb(&mut queens); defense |= queen_attacks(sq, board.all); }
        // Count our pieces defended by other pieces
        let connected = popcount(our_pieces & defense) as i32;
        mg[color] += connected * 3;
        eg[color] += connected * 2;
    }

    // === Bishop bad pawns: penalty for own pawns on same color complex ===
    let light_squares: u64 = 0x55AA55AA55AA55AA;
    for color in 0..2usize {
        let mut bishops = board.pieces[color][BISHOP as usize];
        let our_pawns = board.pieces[color][PAWN as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            let on_light = (1u64 << sq) & light_squares != 0;
            let same_color_pawns = if on_light {
                popcount(our_pawns & light_squares)
            } else {
                popcount(our_pawns & !light_squares)
            } as i32;
            mg[color] += same_color_pawns * BAD_BISHOP_PAWN_MG;
            eg[color] += same_color_pawns * BAD_BISHOP_PAWN_EG;
        }
    }

    // === Rook on open/semi-open files + rook on 7th rank + rook cuts off king ===
    for color in 0..2usize {
        let mut rooks = board.pieces[color][ROOK as usize];
        let our_pawns = board.pieces[color][PAWN as usize];
        let their_pawns = board.pieces[color ^ 1][PAWN as usize];
        let seventh_rank = if color == 0 { 6u8 } else { 1u8 };
        let enemy_king_rank = board.king_sq[color ^ 1] / 8;
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            let file = (sq % 8) as usize;
            let rank = sq / 8;
            let file_mask = FILE_MASKS[file];
            if file_mask & our_pawns == 0 {
                if file_mask & their_pawns == 0 {
                    mg[color] += ROOK_OPEN_FILE_MG;
                    eg[color] += ROOK_OPEN_FILE_EG;
                } else {
                    mg[color] += ROOK_SEMI_OPEN_FILE_MG;
                    eg[color] += ROOK_SEMI_OPEN_FILE_EG;
                }
            }
            if rank == seventh_rank {
                let enemy_king_on_back = if color == 0 {
                    board.king_sq[1] / 8 == 7
                } else {
                    board.king_sq[0] / 8 == 0
                };
                let enemy_pawns_on_7th = if color == 0 {
                    their_pawns & 0xFF_0000_0000_0000u64 != 0
                } else {
                    their_pawns & 0xFF00u64 != 0
                };
                if enemy_king_on_back || enemy_pawns_on_7th {
                    mg[color] += ROOK_ON_7TH_MG;
                    eg[color] += ROOK_ON_7TH_EG;
                }
            }
            // Rook cutting off enemy king: rook on rank between enemy king and center
            let rook_rank = rank;
            if color == 0 {
                // White rook on rank >= 5 and enemy king on rank >= rook_rank
                if rook_rank >= 4 && enemy_king_rank >= rook_rank {
                    eg[color] += ROOK_CUTOFF_KING_EG;
                }
            } else {
                // Black rook on rank <= 2 and enemy king on rank <= rook_rank
                if rook_rank <= 3 && enemy_king_rank <= rook_rank {
                    eg[color] += ROOK_CUTOFF_KING_EG;
                }
            }
        }

        // Connected rooks: two rooks on the same rank or file with clear line
        if popcount(board.pieces[color][ROOK as usize]) == 2 {
            let mut r2 = board.pieces[color][ROOK as usize];
            let sq1 = pop_lsb(&mut r2);
            let sq2 = pop_lsb(&mut r2);
            let f1 = sq1 % 8;
            let f2 = sq2 % 8;
            let r1 = sq1 / 8;
            let r2_rank = sq2 / 8;
            if f1 == f2 || r1 == r2_rank {
                // Check if the line between them is clear (using rook attacks)
                if rook_attacks(sq1, board.all) & (1u64 << sq2) != 0 {
                    mg[color] += CONNECTED_ROOKS_MG;
                    eg[color] += CONNECTED_ROOKS_EG;
                }
            }
        }
    }

    // === King safety (quadratic scaling based on attack units) ===
    for color in 0..2usize {
        let them = color ^ 1;
        let king_sq = board.king_sq[them] as usize;
        let king_zone = king_attacks(board.king_sq[them]) | (1u64 << king_sq);

        let mut attack_units = 0i32;
        let mut num_attackers = 0i32;

        // Pawn attacks on king zone
        let our_pawn_atk = pawn_attacks_bb(
            if color == 0 { WHITE } else { BLACK },
            board.pieces[color][PAWN as usize],
        );
        let pawn_atk_count = popcount(our_pawn_atk & king_zone) as i32;
        if pawn_atk_count > 0 {
            attack_units += pawn_atk_count * KING_ATTACK_WEIGHT[PAWN as usize];
            num_attackers += 1;
        }

        // Knight attacks on king zone
        let mut knights = board.pieces[color][KNIGHT as usize];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            if knight_attacks(sq) & king_zone != 0 {
                attack_units += KING_ATTACK_WEIGHT[KNIGHT as usize];
                num_attackers += 1;
            }
        }

        // Bishop attacks on king zone
        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            if bishop_attacks(sq, board.all) & king_zone != 0 {
                attack_units += KING_ATTACK_WEIGHT[BISHOP as usize];
                num_attackers += 1;
            }
        }

        // Rook attacks on king zone
        let mut rooks = board.pieces[color][ROOK as usize];
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            if rook_attacks(sq, board.all) & king_zone != 0 {
                attack_units += KING_ATTACK_WEIGHT[ROOK as usize];
                num_attackers += 1;
            }
        }

        // Queen attacks on king zone
        let mut queens = board.pieces[color][QUEEN as usize];
        while queens != 0 {
            let sq = pop_lsb(&mut queens);
            if queen_attacks(sq, board.all) & king_zone != 0 {
                attack_units += KING_ATTACK_WEIGHT[QUEEN as usize];
                num_attackers += 1;
            }
        }

        // Safe checks: bonus if pieces can deliver check on safe squares
        {
            let enemy_king = board.king_sq[them];
            let enemy_pawn_def = pawn_attacks_bb(
                if them == 0 { WHITE } else { BLACK },
                board.pieces[them][PAWN as usize],
            );
            let safe_sq = !board.occupancy[color] & !enemy_pawn_def;

            // Knight checks
            let knight_checks = knight_attacks(enemy_king) & safe_sq;
            let mut kn = board.pieces[color][KNIGHT as usize];
            while kn != 0 {
                let sq = pop_lsb(&mut kn);
                if knight_attacks(sq) & knight_checks != 0 {
                    attack_units += SAFE_CHECK_BONUS[KNIGHT as usize];
                    break;
                }
            }
            // Bishop checks
            let bishop_checks = bishop_attacks(enemy_king, board.all) & safe_sq;
            let mut bi = board.pieces[color][BISHOP as usize];
            while bi != 0 {
                let sq = pop_lsb(&mut bi);
                if bishop_attacks(sq, board.all) & bishop_checks != 0 {
                    attack_units += SAFE_CHECK_BONUS[BISHOP as usize];
                    break;
                }
            }
            // Rook checks
            let rook_checks = rook_attacks(enemy_king, board.all) & safe_sq;
            let mut ro = board.pieces[color][ROOK as usize];
            while ro != 0 {
                let sq = pop_lsb(&mut ro);
                if rook_attacks(sq, board.all) & rook_checks != 0 {
                    attack_units += SAFE_CHECK_BONUS[ROOK as usize];
                    break;
                }
            }
            // Queen checks (via rook or bishop lines)
            let queen_checks = rook_checks | bishop_checks;
            let mut qu = board.pieces[color][QUEEN as usize];
            while qu != 0 {
                let sq = pop_lsb(&mut qu);
                if queen_attacks(sq, board.all) & queen_checks != 0 {
                    attack_units += SAFE_CHECK_BONUS[QUEEN as usize];
                    break;
                }
            }
        }

        // Quadratic scaling: only dangerous with 2+ attackers
        if num_attackers >= 2 {
            // Base quadratic + small flat bonus per attacker
            let mut penalty = attack_units * attack_units / 100 + num_attackers * 5;
            // Without queen, king attack is much less dangerous
            if board.pieces[color][QUEEN as usize] == 0 {
                penalty /= 2;
            }
            mg[color] += penalty;
        }
    }

    // === King tropism: bonus for pieces near enemy king ===
    for color in 0..2usize {
        let enemy_king_sq = board.king_sq[color ^ 1];

        let mut knights = board.pieces[color][KNIGHT as usize];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            let dist = chebyshev(sq, enemy_king_sq) as i32;
            if dist <= 5 {
                mg[color] += (7 - dist) * KNIGHT_TROPISM_MG;
            }
        }

        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            let dist = chebyshev(sq, enemy_king_sq) as i32;
            if dist <= 5 {
                mg[color] += (7 - dist) * BISHOP_TROPISM_MG;
            }
        }

        let mut rooks = board.pieces[color][ROOK as usize];
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            let dist = chebyshev(sq, enemy_king_sq) as i32;
            if dist <= 5 {
                mg[color] += (7 - dist) * ROOK_TROPISM_MG;
            }
        }

        let mut queens = board.pieces[color][QUEEN as usize];
        while queens != 0 {
            let sq = pop_lsb(&mut queens);
            let dist = chebyshev(sq, enemy_king_sq) as i32;
            if dist <= 5 {
                mg[color] += (7 - dist) * QUEEN_TROPISM_MG;
                eg[color] += (7 - dist) * QUEEN_TROPISM_EG;
            }
        }
    }

    // === Mobility ===
    for color in 0..2usize {
        let our = board.occupancy[color];
        // Safe squares: not attacked by enemy pawns, and not occupied by our pieces
        let enemy_pawn_attacks = pawn_attacks_bb(
            if color == 0 { BLACK } else { WHITE },
            board.pieces[color ^ 1][PAWN as usize],
        );
        let safe = !our & !enemy_pawn_attacks;

        // Knight mobility
        let mut knights = board.pieces[color][KNIGHT as usize];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            let mob = popcount(knight_attacks(sq) & safe) as i32;
            mg[color] += (mob - 4) * KNIGHT_MOBILITY_MG;
            eg[color] += (mob - 4) * KNIGHT_MOBILITY_EG;
        }

        // Bishop mobility
        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            let mob = popcount(bishop_attacks(sq, board.all) & safe) as i32;
            mg[color] += (mob - 4) * BISHOP_MOBILITY_MG;
            eg[color] += (mob - 4) * BISHOP_MOBILITY_EG;
        }

        // Rook mobility
        let mut rooks = board.pieces[color][ROOK as usize];
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            let mob = popcount(rook_attacks(sq, board.all) & safe) as i32;
            mg[color] += (mob - 4) * ROOK_MOBILITY_MG;
            eg[color] += (mob - 4) * ROOK_MOBILITY_EG;
        }

        // Queen mobility (lower weight to avoid overvaluing queen development)
        let mut queens = board.pieces[color][QUEEN as usize];
        while queens != 0 {
            let sq = pop_lsb(&mut queens);
            let mob = popcount(queen_attacks(sq, board.all) & safe) as i32;
            mg[color] += (mob - 6) * QUEEN_MOBILITY_MG;
            eg[color] += (mob - 6) * QUEEN_MOBILITY_EG;
        }
    }

    // === Piece threats ===
    for color in 0..2usize {
        let them = color ^ 1;
        let enemy_minors = board.pieces[them][KNIGHT as usize] | board.pieces[them][BISHOP as usize];
        let enemy_rooks = board.pieces[them][ROOK as usize];
        let enemy_queens = board.pieces[them][QUEEN as usize];

        // Pawn threats on minors, rooks, queens
        let our_pawn_atk = pawn_attacks_bb(
            if color == 0 { WHITE } else { BLACK },
            board.pieces[color][PAWN as usize],
        );
        let threatened_by_pawn = our_pawn_atk & (enemy_minors | enemy_rooks | enemy_queens);
        let pawn_threats = popcount(threatened_by_pawn) as i32;
        mg[color] += pawn_threats * THREAT_BY_PAWN_MG;
        eg[color] += pawn_threats * THREAT_BY_PAWN_EG;

        // Minor threats on rooks, queens
        let mut minor_attacks = 0u64;
        let mut knights = board.pieces[color][KNIGHT as usize];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            minor_attacks |= knight_attacks(sq);
        }
        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            minor_attacks |= bishop_attacks(sq, board.all);
        }
        let threatened_by_minor = minor_attacks & (enemy_rooks | enemy_queens);
        let minor_threats = popcount(threatened_by_minor) as i32;
        mg[color] += minor_threats * THREAT_BY_MINOR_MG;
        eg[color] += minor_threats * THREAT_BY_MINOR_EG;

        // Rook threats on queens
        let mut rook_attacks_bb = 0u64;
        let mut rooks = board.pieces[color][ROOK as usize];
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            rook_attacks_bb |= rook_attacks(sq, board.all);
        }
        let threatened_by_rook = rook_attacks_bb & enemy_queens;
        let rook_threats = popcount(threatened_by_rook) as i32;
        mg[color] += rook_threats * THREAT_BY_ROOK_MG;
        eg[color] += rook_threats * THREAT_BY_ROOK_EG;
    }

    // === Loose pieces: non-pawn pieces not defended by own pawns but attacked by enemy pawns ===
    for color in 0..2usize {
        let them = color ^ 1;
        let our_pawn_def = pawn_attacks_bb(
            if color == 0 { WHITE } else { BLACK },
            board.pieces[color][PAWN as usize],
        );
        let their_pawn_atk = pawn_attacks_bb(
            if them == 0 { WHITE } else { BLACK },
            board.pieces[them][PAWN as usize],
        );
        // Our non-pawn pieces attacked by enemy pawns and not defended by our pawns
        let our_pieces = board.occupancy[color] & !board.pieces[color][PAWN as usize]
            & !board.pieces[color][KING as usize];
        let loose = our_pieces & their_pawn_atk & !our_pawn_def;
        let loose_count = popcount(loose) as i32;
        mg[them] += loose_count * HANGING_PIECE_MG;
        eg[them] += loose_count * HANGING_PIECE_EG;
    }

    // === Weak squares (holes): squares in enemy half not attackable by enemy pawns ===
    for color in 0..2usize {
        let enemy_pawns = board.pieces[color ^ 1][PAWN as usize];
        let enemy_pawn_atk = pawn_attacks_bb(
            if color == 0 { BLACK } else { WHITE },
            enemy_pawns,
        );
        // Potential pawn attacks: squares that enemy pawns could EVER attack by advancing
        let mut potential_pawn_atk = enemy_pawn_atk;
        // Add squares that pawns on adjacent files could reach
        let mut ep = enemy_pawns;
        for _ in 0..4 {
            ep = if color == 0 { ep >> 8 } else { ep << 8 }; // enemy pawns advance toward us
            potential_pawn_atk |= pawn_attacks_bb(
                if color == 0 { BLACK } else { WHITE },
                ep,
            );
        }
        // Weak squares: in enemy half, not currently or potentially attacked by enemy pawns
        let enemy_half = if color == 0 { !0u64 << 32 } else { (1u64 << 32) - 1 };
        let holes = enemy_half & !potential_pawn_atk & !board.occupancy[color ^ 1];
        // Count our minor pieces controlling these holes
        let mut minor_on_holes = 0i32;
        let mut knights = board.pieces[color][KNIGHT as usize];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            minor_on_holes += popcount(knight_attacks(sq) & holes) as i32;
        }
        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            minor_on_holes += popcount(bishop_attacks(sq, board.all) & holes) as i32;
        }
        mg[color] += minor_on_holes * WEAK_SQUARE_MG;
        eg[color] += minor_on_holes * WEAK_SQUARE_EG;
    }

    // === Pawn shield for king ===
    for color in 0..2usize {
        let king_sq = board.king_sq[color];
        let king_file = (king_sq % 8) as usize;

        // Only apply pawn shield when king is castled (on wing files)
        if king_file <= 2 || king_file >= 5 {
            let our_pawns = board.pieces[color][PAWN as usize];
            // Shield pawns: directly in front of king on king file and adjacent files
            let shield_rank = if color == 0 {
                (king_sq / 8 + 1) as usize
            } else {
                (king_sq / 8).wrapping_sub(1) as usize
            };

            if shield_rank < 8 {
                let mut shield_files = FILE_MASKS[king_file];
                if king_file > 0 { shield_files |= FILE_MASKS[king_file - 1]; }
                if king_file < 7 { shield_files |= FILE_MASKS[king_file + 1]; }

                // Count pawns on shield rank and one rank further
                let shield_rank_mask = 0xFFu64 << (shield_rank * 8);
                let shield_pawns = popcount(our_pawns & shield_files & shield_rank_mask) as i32;
                mg[color] += shield_pawns * PAWN_SHIELD_MG;

                // Penalty for gaps in shield (missing pawns on critical files)
                let start_f = king_file.saturating_sub(1);
                let end_f = (king_file + 1).min(7);
                for f in start_f..=end_f {
                    if FILE_MASKS[f] & our_pawns & shield_rank_mask == 0 {
                        // Bigger penalty if gap is directly in front of king
                        let gap_penalty = if f == king_file { -20 } else { -10 };
                        mg[color] += gap_penalty;
                    }
                }
            }
        }
    }

    // === King open file penalty ===
    for color in 0..2usize {
        let king_sq = board.king_sq[color];
        let king_file = (king_sq % 8) as usize;
        let our_pawns = board.pieces[color][PAWN as usize];
        let their_pawns = board.pieces[color ^ 1][PAWN as usize];

        for f in king_file.saturating_sub(1)..=(king_file + 1).min(7) {
            let file_mask = FILE_MASKS[f];
            if file_mask & our_pawns == 0 {
                if file_mask & their_pawns == 0 {
                    mg[color] += KING_OPEN_FILE_MG;
                } else {
                    mg[color] += KING_SEMI_OPEN_FILE_MG;
                }
            }
        }
    }

    // === Pawn storm (opposite side castling) ===
    if phase >= 12 {
        let wk_file = (board.king_sq[0] % 8) as i32;
        let bk_file = (board.king_sq[1] % 8) as i32;
        // Opposite side: one king on files 0-2, other on 5-7
        let opposite_sides = (wk_file <= 2 && bk_file >= 5) || (wk_file >= 5 && bk_file <= 2);
        if opposite_sides {
            for color in 0..2usize {
                let enemy_king_file = (board.king_sq[color ^ 1] % 8) as usize;
                let our_pawns = board.pieces[color][PAWN as usize];
                // Check pawns on files near enemy king
                for f in enemy_king_file.saturating_sub(1)..=(enemy_king_file + 1).min(7) {
                    let file_pawns = our_pawns & FILE_MASKS[f];
                    if file_pawns != 0 {
                        let mut bb = file_pawns;
                        while bb != 0 {
                            let sq = pop_lsb(&mut bb);
                            let rank = if color == 0 { (sq / 8) as usize } else { 7 - (sq / 8) as usize };
                            mg[color] += PAWN_STORM_MG[rank];
                        }
                    }
                }
            }
        }
    }

    // === Enemy pawn storm on our king ===
    if phase >= 10 {
        for color in 0..2usize {
            let king_file = (board.king_sq[color] % 8) as usize;
            let enemy_pawns = board.pieces[color ^ 1][PAWN as usize];
            for f in king_file.saturating_sub(1)..=(king_file + 1).min(7) {
                let file_pawns = enemy_pawns & FILE_MASKS[f];
                if file_pawns != 0 {
                    let mut bb = file_pawns;
                    while bb != 0 {
                        let sq = pop_lsb(&mut bb);
                        // Rank from enemy's perspective (how far they've advanced)
                        let rank = if color == 0 { 7 - (sq / 8) as usize } else { (sq / 8) as usize };
                        mg[color] += ENEMY_STORM_MG[rank];
                    }
                }
            }
        }
    }

    // === Space advantage: safe squares behind pawns on central files ===
    if phase >= 12 {
        // Central files mask: c through f (files 2-5)
        let center_files: u64 = FILE_MASKS[2] | FILE_MASKS[3] | FILE_MASKS[4] | FILE_MASKS[5];
        for color in 0..2usize {
            let our_pawns = board.pieces[color][PAWN as usize];
            let their_pawn_atk = pawn_attacks_bb(
                if color == 0 { BLACK } else { WHITE },
                board.pieces[color ^ 1][PAWN as usize],
            );
            // Behind our pawns: ranks behind the pawn from our perspective
            let behind = if color == 0 {
                // White: fill down from pawns
                let mut fill = our_pawns;
                fill |= fill >> 8;
                fill |= fill >> 16;
                fill |= fill >> 32;
                fill & !our_pawns // exclude the pawns themselves
            } else {
                // Black: fill up from pawns
                let mut fill = our_pawns;
                fill |= fill << 8;
                fill |= fill << 16;
                fill |= fill << 32;
                fill & !our_pawns
            };
            let safe_space = behind & center_files & !their_pawn_atk & !board.occupancy[color ^ 1];
            let space_count = popcount(safe_space) as i32;
            mg[color] += space_count; // +1 per safe space square
        }
    }

    // === Knight outposts ===
    for color in 0..2usize {
        let enemy_pawns = board.pieces[color ^ 1][PAWN as usize];
        let our_pawns = board.pieces[color][PAWN as usize];
        let mut knights = board.pieces[color][KNIGHT as usize];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            let rank = if color == 0 { sq / 8 } else { 7 - sq / 8 };
            let file = (sq % 8) as usize;

            // Knight on rank 4-6 (relative)
            if rank >= 3 && rank <= 5 {
                // Check if protected by our pawn
                let pawn_support = pawn_attacks(if color == 0 { BLACK } else { WHITE }, sq) & our_pawns;
                if pawn_support != 0 {
                    // Check if not attackable by enemy pawns on adjacent files
                    let adj_files = if file > 0 { FILE_MASKS[file - 1] } else { 0 }
                        | if file < 7 { FILE_MASKS[file + 1] } else { 0 };
                    // Enemy pawns that could advance to attack this square
                    let sq_rank = (sq / 8) as usize;
                    let ahead = if color == 0 {
                        if sq_rank < 7 { !0u64 << ((sq_rank + 1) * 8) } else { 0 }
                    } else {
                        if sq_rank > 0 { (1u64 << (sq_rank * 8)) - 1 } else { 0 }
                    };
                    // Actually for outpost: enemy pawns on adjacent files ahead can attack
                    // But we don't need ahead - just check if adj files have enemy pawns at all
                    // that are "behind" the knight (can still advance to attack)
                    if adj_files & enemy_pawns & ahead == 0 {
                        mg[color] += KNIGHT_OUTPOST_MG;
                        eg[color] += KNIGHT_OUTPOST_EG;
                    }
                }
            }
        }
    }

    // === Bishop outposts ===
    for color in 0..2usize {
        let enemy_pawns = board.pieces[color ^ 1][PAWN as usize];
        let our_pawns = board.pieces[color][PAWN as usize];
        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            let rank = if color == 0 { sq / 8 } else { 7 - sq / 8 };
            let file = (sq % 8) as usize;

            if rank >= 3 && rank <= 5 {
                let pawn_support = pawn_attacks(if color == 0 { BLACK } else { WHITE }, sq) & our_pawns;
                if pawn_support != 0 {
                    let adj_files = if file > 0 { FILE_MASKS[file - 1] } else { 0 }
                        | if file < 7 { FILE_MASKS[file + 1] } else { 0 };
                    let sq_rank = (sq / 8) as usize;
                    let ahead = if color == 0 {
                        if sq_rank < 7 { !0u64 << ((sq_rank + 1) * 8) } else { 0 }
                    } else {
                        if sq_rank > 0 { (1u64 << (sq_rank * 8)) - 1 } else { 0 }
                    };
                    if adj_files & enemy_pawns & ahead == 0 {
                        mg[color] += BISHOP_OUTPOST_MG;
                        eg[color] += BISHOP_OUTPOST_EG;
                    }
                }
            }
        }
    }

    // === Bishop on long diagonal ===
    // Bonus for bishop on a1-h8 or h1-a8 diagonals with good vision
    let long_diag_a1h8: u64 = 0x8040201008040201; // a1-h8
    let long_diag_h1a8: u64 = 0x0102040810204080; // h1-a8
    for color in 0..2usize {
        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            if (1u64 << sq) & (long_diag_a1h8 | long_diag_h1a8) != 0 {
                // Bishop is on a long diagonal; check if it has good mobility (>= 5 squares)
                let mob = popcount(bishop_attacks(sq, board.all));
                if mob >= 5 {
                    mg[color] += BISHOP_LONG_DIAG_MG;
                    eg[color] += BISHOP_LONG_DIAG_EG;
                }
            }
        }
    }

    // === Space evaluation ===
    // Bonus for controlling squares in the center 4 files (c-f), in the enemy half
    // Only meaningful in middlegame with enough pieces
    if phase >= 12 {
        let center_files = FILE_MASKS[2] | FILE_MASKS[3] | FILE_MASKS[4] | FILE_MASKS[5];
        for color in 0..2usize {
            let their_pawns = board.pieces[color ^ 1][PAWN as usize];
            // Enemy half: ranks 5-7 for white, ranks 0-2 for black
            let enemy_half = if color == 0 {
                !0u64 << 32 // ranks 4-7
            } else {
                (1u64 << 32) - 1 // ranks 0-3
            };
            // Space = squares in center files in enemy half, behind our pawns, not occupied
            let enemy_pawn_atk = pawn_attacks_bb(
                if color == 0 { BLACK } else { WHITE },
                their_pawns,
            );
            let safe_space = center_files & enemy_half & !enemy_pawn_atk & !board.all;
            let space_count = popcount(safe_space) as i32;
            mg[color] += space_count * SPACE_BONUS_MG;
        }
    }

    // === King pawn proximity (endgame) ===
    if phase <= 8 {
        for color in 0..2usize {
            let king_sq = board.king_sq[color];
            let mut pawns = board.pieces[color][PAWN as usize];
            while pawns != 0 {
                let sq = pop_lsb(&mut pawns);
                let dist = chebyshev(king_sq, sq);
                // Bonus for being close (max at dist=1, nothing at dist>=4)
                if dist <= 3 {
                    eg[color] += (4 - dist as i32) * KING_PAWN_PROXIMITY_EG;
                }
            }
        }
    }

    // === King centralization in endgame ===
    // Active king is critical in endgames — bonus for being near center
    if phase <= 8 {
        for color in 0..2usize {
            let ksq = board.king_sq[color];
            let kr = (ksq / 8) as i32;
            let kf = (ksq % 8) as i32;
            // Manhattan distance to center (d4/e4/d5/e5 = files 3-4, ranks 3-4)
            let center_dist = (kr - 3).abs().min((kr - 4).abs())
                + (kf - 3).abs().min((kf - 4).abs());
            // Max center_dist = 6 (corner), bonus = (6 - dist) * weight
            eg[color] += (6 - center_dist) * KING_CENTER_EG;
        }
    }

    // === Tempo: side to move bonus ===
    let side = board.side as usize;
    mg[side] += TEMPO_MG;
    eg[side] += TEMPO_EG;

    let mg_score = mg[side] - mg[side ^ 1];
    let eg_score = eg[side] - eg[side ^ 1];

    // Tapered eval
    let mut score = (mg_score * phase + eg_score * (TOTAL_PHASE - phase)) / TOTAL_PHASE;

    // Endgame scaling: reduce score in drawish positions
    let winning_side = if score > 0 { side } else { side ^ 1 };
    let ws = winning_side;

    // Lone king vs king + minor piece = draw
    let has_pawns = board.pieces[ws][PAWN as usize] != 0;
    if !has_pawns {
        let num_minors = popcount(board.pieces[ws][KNIGHT as usize] | board.pieces[ws][BISHOP as usize]);
        let num_rooks = popcount(board.pieces[ws][ROOK as usize]);
        let num_queens = popcount(board.pieces[ws][QUEEN as usize]);

        if num_queens == 0 && num_rooks == 0 && num_minors <= 1 {
            // K+minor vs K or just K vs K - scale towards draw
            score = score / 8;
        } else if num_queens == 0 && num_rooks == 0 && num_minors == 2 {
            // K+2 minors vs K - very hard to win without pawns
            score = score / 4;
        }
    }

    // KBP vs K wrong-corner bishop: rook pawn + bishop that doesn't control promo square = draw
    if has_pawns {
        let ls = ws ^ 1;
        let ws_bishops = board.pieces[ws][BISHOP as usize];
        let ws_knights = board.pieces[ws][KNIGHT as usize];
        let ws_rooks = popcount(board.pieces[ws][ROOK as usize]);
        let ws_queens = popcount(board.pieces[ws][QUEEN as usize]);
        let ws_pawns_bb = board.pieces[ws][PAWN as usize];
        let ws_pawn_count = popcount(ws_pawns_bb);
        let ls_total = popcount(board.occupancy[ls]) - 1; // minus king
        if ws_queens == 0 && ws_rooks == 0 && ws_knights == 0
            && popcount(ws_bishops) == 1 && ws_pawn_count == 1 && ls_total == 0
        {
            // Single bishop + single pawn vs lone king
            let pawn_sq = ws_pawns_bb.trailing_zeros() as u8;
            let pawn_file = pawn_sq % 8;
            // Only rook pawns (a-file or h-file)
            if pawn_file == 0 || pawn_file == 7 {
                let promo_sq = if ws == 0 { pawn_file + 56 } else { pawn_file };
                let light_squares: u64 = 0x55AA55AA55AA55AA;
                let promo_on_light = (1u64 << promo_sq) & light_squares != 0;
                let bishop_on_light = ws_bishops & light_squares != 0;
                if promo_on_light != bishop_on_light {
                    // Wrong color bishop — this is a theoretical draw
                    score = score / 16;
                }
            }
        }
    }

    // R+P vs R endgame scaling: often drawish
    if has_pawns {
        let ls = ws ^ 1; // losing side
        let ws_rooks = popcount(board.pieces[ws][ROOK as usize]);
        let ws_queens = popcount(board.pieces[ws][QUEEN as usize]);
        let ws_minors = popcount(board.pieces[ws][KNIGHT as usize] | board.pieces[ws][BISHOP as usize]);
        let ls_rooks = popcount(board.pieces[ls][ROOK as usize]);
        let ls_queens = popcount(board.pieces[ls][QUEEN as usize]);
        let ls_minors = popcount(board.pieces[ls][KNIGHT as usize] | board.pieces[ls][BISHOP as usize]);
        let ws_pawns = popcount(board.pieces[ws][PAWN as usize]);
        // R vs R with few pawns advantage: scale down
        if ws_rooks == 1 && ls_rooks == 1 && ws_queens == 0 && ls_queens == 0
            && ws_minors == 0 && ls_minors == 0 && ws_pawns <= 2
        {
            let ls_pawns = popcount(board.pieces[ls][PAWN as usize]);
            if ws_pawns == ls_pawns + 1 {
                // R+P vs R: very drawish
                score = score * 3 / 5;
            } else if ws_pawns == ls_pawns + 2 {
                // R+2P vs R: somewhat drawish
                score = score * 4 / 5;
            }
        }
    }

    // Opposite colored bishops endgame - scale down
    if phase <= 6 { // Few pieces left
        let w_bishops = board.pieces[0][BISHOP as usize];
        let b_bishops = board.pieces[1][BISHOP as usize];
        if popcount(w_bishops) == 1 && popcount(b_bishops) == 1 {
            // Check if opposite colored
            let light_squares: u64 = 0x55AA55AA55AA55AA;
            let w_on_light = w_bishops & light_squares != 0;
            let b_on_light = b_bishops & light_squares != 0;
            if w_on_light != b_on_light {
                score = score * 3 / 4; // Scale down by 25%
            }
        }
    }

    score
}

// File masks for eval
const FILE_MASKS: [u64; 8] = [
    FILE_A, FILE_A << 1, FILE_A << 2, FILE_A << 3,
    FILE_A << 4, FILE_A << 5, FILE_A << 6, FILE_H,
];

/// Chebyshev distance between two squares (king distance)
#[inline(always)]
fn chebyshev(sq1: Square, sq2: Square) -> u8 {
    let r1 = sq1 / 8;
    let f1 = sq1 % 8;
    let r2 = sq2 / 8;
    let f2 = sq2 % 8;
    let dr = if r1 > r2 { r1 - r2 } else { r2 - r1 };
    let df = if f1 > f2 { f1 - f2 } else { f2 - f1 };
    if dr > df { dr } else { df }
}
