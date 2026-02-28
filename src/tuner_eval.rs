use std::sync::OnceLock;

use crate::bitboard::*;
use crate::board::Board;
use crate::eval::{self, PawnTable};
use crate::eval_params::{EvalParams, NUM_PARAMS};
use crate::types::*;

/// Sparse gradient trace: `(param_index, coefficient)` where coefficient is
/// `d(eval_cp) / d(param)` at the current linearization point.
#[derive(Clone, Debug, Default)]
pub struct EvalTrace {
    pub coeffs: Vec<(usize, f64)>,
}

const TOTAL_PHASE: f64 = 24.0;

const FILE_MASKS: [u64; 8] = [
    FILE_A,
    FILE_A << 1,
    FILE_A << 2,
    FILE_A << 3,
    FILE_A << 4,
    FILE_A << 5,
    FILE_A << 6,
    FILE_H,
];

#[inline(always)]
fn chebyshev(sq1: Square, sq2: Square) -> i32 {
    let r1 = sq1 / 8;
    let f1 = sq1 % 8;
    let r2 = sq2 / 8;
    let f2 = sq2 % 8;
    let dr = if r1 > r2 { r1 - r2 } else { r2 - r1 };
    let df = if f1 > f2 { f1 - f2 } else { f2 - f1 };
    if dr > df { dr as i32 } else { df as i32 }
}

/// Parameterized evaluation with trace.
///
/// Current implementation keeps exact base score from `eval::evaluate` and applies
/// a first-order correction from the extracted feature trace:
/// `eval(params) ~= eval(default) + trace · (params - default)`.
pub fn evaluate_with_trace(board: &Board, params: &EvalParams) -> (f64, EvalTrace) {
    let mut pawn_table = PawnTable::new();
    let base_score = eval::evaluate(board, &mut pawn_table) as f64;

    let mut tr = EvalParams::zeros();

    let mut phase = 0i32;
    for color in 0..2usize {
        phase += popcount(board.pieces[color][KNIGHT as usize]) as i32;
        phase += popcount(board.pieces[color][BISHOP as usize]) as i32;
        phase += popcount(board.pieces[color][ROOK as usize]) as i32 * 2;
        phase += popcount(board.pieces[color][QUEEN as usize]) as i32 * 4;
    }
    let phase = (phase.min(TOTAL_PHASE as i32)) as f64;
    let mg_w = phase / TOTAL_PHASE;
    let eg_w = (TOTAL_PHASE - phase) / TOTAL_PHASE;

    let side = board.side as usize;

    // Piece values + PSTs
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };

        for piece in 0..6usize {
            let mut bb = board.pieces[color][piece];
            while bb != 0 {
                let sq = pop_lsb(&mut bb) as usize;
                let table_sq = if color == WHITE as usize { sq } else { sq ^ 56 };

                if piece < 5 {
                    tr.mg_value[piece] += sign * mg_w;
                    tr.eg_value[piece] += sign * eg_w;
                }

                tr.mg_pst[piece][table_sq] += sign * mg_w;
                tr.eg_pst[piece][table_sq] += sign * eg_w;
            }
        }
    }

    // Pawn structure, passed pawns, free/blocked passers, safe advance, unstoppable.
    let mut passed_pawns = [0u64; 2];
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };
        let our_pawns = board.pieces[color][PAWN as usize];
        let their_pawns = board.pieces[color ^ 1][PAWN as usize];

        let mut pawns = our_pawns;
        while pawns != 0 {
            let sq = pop_lsb(&mut pawns);
            let file = (sq % 8) as usize;
            let rank = (sq / 8) as usize;
            let bonus_rank = if color == WHITE as usize { rank } else { 7 - rank };

            // Passed pawns.
            let mut block_mask = FILE_MASKS[file];
            if file > 0 {
                block_mask |= FILE_MASKS[file - 1];
            }
            if file < 7 {
                block_mask |= FILE_MASKS[file + 1];
            }
            let ahead_mask = if color == WHITE as usize {
                if rank < 7 { !0u64 << ((rank + 1) * 8) } else { 0 }
            } else if rank > 0 {
                (1u64 << (rank * 8)) - 1
            } else {
                0
            };
            let front_span = block_mask & ahead_mask;
            if front_span & their_pawns == 0 {
                passed_pawns[color] |= 1u64 << sq;
                tr.passed_pawn_mg[bonus_rank] += sign * mg_w;
                tr.passed_pawn_eg[bonus_rank] += sign * eg_w;
                if front_span & our_pawns == 0 && bonus_rank >= 4 {
                    let support = if file > 0 { FILE_MASKS[file - 1] } else { 0 }
                        | if file < 7 { FILE_MASKS[file + 1] } else { 0 };
                    if support & our_pawns != 0 {
                        tr.passed_pawn_eg[bonus_rank] += sign * eg_w / 3.0;
                    }
                }
            }

            // Connected pawns.
            let defenders = pawn_attacks(
                if color == WHITE as usize { BLACK } else { WHITE },
                sq,
            ) & our_pawns;
            if defenders != 0 {
                tr.connected_pawn_mg += sign * mg_w;
                tr.connected_pawn_eg += sign * eg_w;
            }

            // Pawn advancement bonus for non-passed pawns.
            if params.pawn_advance_eg[bonus_rank] != 0.0 {
                if block_mask & ahead_mask & their_pawns != 0 {
                    tr.pawn_advance_eg[bonus_rank] += sign * eg_w;
                }
            }

            // Isolated pawn.
            let mut adjacent = 0u64;
            if file > 0 {
                adjacent |= FILE_MASKS[file - 1];
            }
            if file < 7 {
                adjacent |= FILE_MASKS[file + 1];
            }
            if adjacent & our_pawns == 0 {
                tr.isolated_pawn_mg += sign * mg_w;
                tr.isolated_pawn_eg += sign * eg_w;
            }

            // Backward pawn (same condition as eval.rs).
            if adjacent & our_pawns != 0 {
                let behind_eq = if color == WHITE as usize {
                    (1u64 << ((rank + 1) * 8)) - 1
                } else {
                    !0u64 << (rank * 8)
                };
                if adjacent & our_pawns & behind_eq == 0 {
                    let stop_sq = if color == WHITE as usize { sq + 8 } else { sq.wrapping_sub(8) };
                    if stop_sq < 64 {
                        let enemy_controls = pawn_attacks(
                            if color == WHITE as usize { WHITE } else { BLACK },
                            stop_sq,
                        ) & their_pawns;
                        if enemy_controls != 0 {
                            tr.backward_pawn_mg += sign * mg_w;
                            tr.backward_pawn_eg += sign * eg_w;
                        }
                    }
                }
            }
        }

        // Doubled pawns are counted per file.
        for file in 0..8usize {
            let pawns_on_file = popcount(our_pawns & FILE_MASKS[file]) as i32;
            if pawns_on_file > 1 {
                let extra = (pawns_on_file - 1) as f64;
                tr.doubled_pawn_mg += sign * mg_w * extra;
                tr.doubled_pawn_eg += sign * eg_w * extra;
            }
        }
    }

    // Passed pawn extras and rook behind passer.
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };
        let enemy_occ = board.occupancy[color ^ 1];
        let our_rooks = board.pieces[color][ROOK as usize];
        let mut pp = passed_pawns[color];
        while pp != 0 {
            let sq = pop_lsb(&mut pp);
            let file = (sq % 8) as usize;
            let rank = (sq / 8) as usize;
            let bonus_rank = if color == WHITE as usize { rank } else { 7 - rank };

            let ahead_mask = if color == WHITE as usize {
                if rank < 7 { !0u64 << ((rank + 1) * 8) } else { 0 }
            } else if rank > 0 {
                (1u64 << (rank * 8)) - 1
            } else {
                0
            };
            let file_ahead = FILE_MASKS[file] & ahead_mask;
            if file_ahead & enemy_occ == 0 {
                tr.free_passer_mg[bonus_rank] += sign * mg_w;
                tr.free_passer_eg[bonus_rank] += sign * eg_w;
            } else {
                let stop_sq = if color == WHITE as usize { sq + 8 } else { sq.wrapping_sub(8) };
                if stop_sq < 64 && (1u64 << stop_sq) & enemy_occ != 0 {
                    tr.blocked_passer_mg += sign * mg_w;
                    tr.blocked_passer_eg += sign * eg_w;
                }
            }

            if (2..=6).contains(&bonus_rank) {
                let stop_sq = if color == WHITE as usize { sq + 8 } else { sq.wrapping_sub(8) };
                if stop_sq < 64 && !board.is_square_attacked(stop_sq, (color ^ 1) as u8) {
                    tr.passed_safe_advance_eg[bonus_rank] += sign * eg_w;
                }
            }

            if phase <= 8.0 && bonus_rank >= 4 {
                let promo_sq = if color == WHITE as usize { file as u8 + 56 } else { file as u8 };
                let promo_dist = (7 - bonus_rank) as i32;
                let enemy_king_dist = chebyshev(board.king_sq[color ^ 1], promo_sq);
                let effective_dist = if board.side as usize == color {
                    promo_dist
                } else {
                    promo_dist + 1
                };
                let path_clear = FILE_MASKS[file] & ahead_mask & board.all == 0;
                if path_clear && enemy_king_dist > effective_dist {
                    tr.unstoppable_passer_eg += sign * eg_w;
                }
            }

            if our_rooks != 0 {
                let behind_mask = if color == WHITE as usize {
                    (1u64 << (rank * 8)) - 1
                } else if rank < 7 {
                    !0u64 << ((rank + 1) * 8)
                } else {
                    0
                };
                if FILE_MASKS[file] & behind_mask & our_rooks != 0 {
                    tr.rook_behind_passer_mg += sign * mg_w;
                    tr.rook_behind_passer_eg += sign * eg_w;
                }
            }
        }
    }

    // Tempo
    tr.tempo_mg += mg_w;
    tr.tempo_eg += eg_w;

    // Bishop pair
    for color in 0..2usize {
        if popcount(board.pieces[color][BISHOP as usize]) >= 2 {
            let sign = if color == side { 1.0 } else { -1.0 };
            tr.bishop_pair_mg += sign * mg_w;
            tr.bishop_pair_eg += sign * eg_w;
        }
    }

    // Minor piece imbalance (knights vs bishops by pawn count).
    {
        let total_pawns = (popcount(board.pieces[0][PAWN as usize])
            + popcount(board.pieces[1][PAWN as usize])) as i32;
        let pawn_adj = (total_pawns - 8) as f64;
        for color in 0..2usize {
            let sign = if color == side { 1.0 } else { -1.0 };
            let num_knights = popcount(board.pieces[color][KNIGHT as usize]) as f64;
            let num_bishops = popcount(board.pieces[color][BISHOP as usize]) as f64;
            tr.minor_pawn_adj += sign * (mg_w + eg_w) * (num_knights - num_bishops) * pawn_adj;
        }
    }

    // Fianchetto bonus.
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };
        let bishops = board.pieces[color][BISHOP as usize];
        let our_pawns = board.pieces[color][PAWN as usize];
        let fia_sqs: [(u8, u64); 2] = if color == WHITE as usize {
            [(14, (1u64 << 13) | (1u64 << 15)), (9, (1u64 << 8) | (1u64 << 10))]
        } else {
            [(54, (1u64 << 53) | (1u64 << 55)), (49, (1u64 << 48) | (1u64 << 50))]
        };
        for &(sq, shield) in &fia_sqs {
            if ((1u64 << sq) & bishops != 0) && (our_pawns & shield == shield) {
                tr.fianchetto_mg += sign * mg_w;
                tr.fianchetto_eg += sign * eg_w;
            }
        }
    }

    // Piece connectivity bonus.
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };
        let our_pieces = board.occupancy[color]
            & !board.pieces[color][PAWN as usize]
            & !board.pieces[color][KING as usize];

        let mut defense = 0u64;
        let mut knights = board.pieces[color][KNIGHT as usize];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            defense |= knight_attacks(sq);
        }
        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            defense |= bishop_attacks(sq, board.all);
        }
        let mut rooks = board.pieces[color][ROOK as usize];
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            defense |= rook_attacks(sq, board.all);
        }
        let mut queens = board.pieces[color][QUEEN as usize];
        while queens != 0 {
            let sq = pop_lsb(&mut queens);
            defense |= queen_attacks(sq, board.all);
        }
        let connected = popcount(our_pieces & defense) as f64;
        tr.connectivity_mg += sign * mg_w * connected;
        tr.connectivity_eg += sign * eg_w * connected;
    }

    // Bad bishop penalty.
    let light_squares: u64 = 0x55AA55AA55AA55AA;
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };
        let mut bishops = board.pieces[color][BISHOP as usize];
        let our_pawns = board.pieces[color][PAWN as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            let on_light = (1u64 << sq) & light_squares != 0;
            let same_color_pawns = if on_light {
                popcount(our_pawns & light_squares)
            } else {
                popcount(our_pawns & !light_squares)
            } as f64;
            tr.bad_bishop_pawn_mg += sign * mg_w * same_color_pawns;
            tr.bad_bishop_pawn_eg += sign * eg_w * same_color_pawns;
        }
    }

    // Rook structure features.
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };
        let mut rooks = board.pieces[color][ROOK as usize];
        let our_pawns = board.pieces[color][PAWN as usize];
        let their_pawns = board.pieces[color ^ 1][PAWN as usize];
        let seventh_rank = if color == WHITE as usize { 6u8 } else { 1u8 };
        let enemy_king_rank = board.king_sq[color ^ 1] / 8;

        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            let file = (sq % 8) as usize;
            let rank = sq / 8;
            let file_mask = FILE_MASKS[file];

            if file_mask & our_pawns == 0 {
                if file_mask & their_pawns == 0 {
                    tr.rook_open_file_mg += sign * mg_w;
                    tr.rook_open_file_eg += sign * eg_w;
                } else {
                    tr.rook_semi_open_file_mg += sign * mg_w;
                    tr.rook_semi_open_file_eg += sign * eg_w;
                }
            }

            if rank == seventh_rank {
                let enemy_king_on_back = if color == WHITE as usize {
                    board.king_sq[1] / 8 == 7
                } else {
                    board.king_sq[0] / 8 == 0
                };
                let enemy_pawns_on_7th = if color == WHITE as usize {
                    their_pawns & 0xFF_0000_0000_0000u64 != 0
                } else {
                    their_pawns & 0xFF00u64 != 0
                };
                if enemy_king_on_back || enemy_pawns_on_7th {
                    tr.rook_on_7th_mg += sign * mg_w;
                    tr.rook_on_7th_eg += sign * eg_w;
                }
            }

            if color == WHITE as usize {
                if rank >= 4 && enemy_king_rank >= rank {
                    tr.rook_cutoff_king_eg += sign * eg_w;
                }
            } else if rank <= 3 && enemy_king_rank <= rank {
                tr.rook_cutoff_king_eg += sign * eg_w;
            }
        }

        if popcount(board.pieces[color][ROOK as usize]) == 2 {
            let mut r2 = board.pieces[color][ROOK as usize];
            let sq1 = pop_lsb(&mut r2);
            let sq2 = pop_lsb(&mut r2);
            let f1 = sq1 % 8;
            let f2 = sq2 % 8;
            let r1 = sq1 / 8;
            let r2_rank = sq2 / 8;
            if (f1 == f2 || r1 == r2_rank) && (rook_attacks(sq1, board.all) & (1u64 << sq2) != 0) {
                tr.connected_rooks_mg += sign * mg_w;
                tr.connected_rooks_eg += sign * eg_w;
            }
        }
    }

    // Mobility
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };
        let our = board.occupancy[color];
        let enemy_pawn_atk = pawn_attacks_bb(
            if color == WHITE as usize { BLACK } else { WHITE },
            board.pieces[color ^ 1][PAWN as usize],
        );
        let safe = !our & !enemy_pawn_atk;

        let mut knights = board.pieces[color][KNIGHT as usize];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            let mob = popcount(knight_attacks(sq) & safe) as f64 - 4.0;
            tr.knight_mobility_mg += sign * mg_w * mob;
            tr.knight_mobility_eg += sign * eg_w * mob;
        }

        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            let mob = popcount(bishop_attacks(sq, board.all) & safe) as f64 - 4.0;
            tr.bishop_mobility_mg += sign * mg_w * mob;
            tr.bishop_mobility_eg += sign * eg_w * mob;
        }

        let mut rooks = board.pieces[color][ROOK as usize];
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            let mob = popcount(rook_attacks(sq, board.all) & safe) as f64 - 4.0;
            tr.rook_mobility_mg += sign * mg_w * mob;
            tr.rook_mobility_eg += sign * eg_w * mob;
        }

        let mut queens = board.pieces[color][QUEEN as usize];
        while queens != 0 {
            let sq = pop_lsb(&mut queens);
            let mob = popcount(queen_attacks(sq, board.all) & safe) as f64 - 6.0;
            tr.queen_mobility_mg += sign * mg_w * mob;
            tr.queen_mobility_eg += sign * eg_w * mob;
        }
    }

    // Piece threats
    for color in 0..2usize {
        let them = color ^ 1;
        let sign = if color == side { 1.0 } else { -1.0 };

        let enemy_minors = board.pieces[them][KNIGHT as usize] | board.pieces[them][BISHOP as usize];
        let enemy_rooks = board.pieces[them][ROOK as usize];
        let enemy_queens = board.pieces[them][QUEEN as usize];

        let our_pawn_atk = pawn_attacks_bb(
            if color == WHITE as usize { WHITE } else { BLACK },
            board.pieces[color][PAWN as usize],
        );
        let pawn_threats = popcount(our_pawn_atk & (enemy_minors | enemy_rooks | enemy_queens)) as f64;
        tr.threat_by_pawn_mg += sign * mg_w * pawn_threats;
        tr.threat_by_pawn_eg += sign * eg_w * pawn_threats;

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
        let minor_threats = popcount(minor_attacks & (enemy_rooks | enemy_queens)) as f64;
        tr.threat_by_minor_mg += sign * mg_w * minor_threats;
        tr.threat_by_minor_eg += sign * eg_w * minor_threats;

        let mut rook_attacks_bb = 0u64;
        let mut rooks = board.pieces[color][ROOK as usize];
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            rook_attacks_bb |= rook_attacks(sq, board.all);
        }
        let rook_threats = popcount(rook_attacks_bb & enemy_queens) as f64;
        tr.threat_by_rook_mg += sign * mg_w * rook_threats;
        tr.threat_by_rook_eg += sign * eg_w * rook_threats;
    }

    // Weak squares
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };

        let enemy_pawns = board.pieces[color ^ 1][PAWN as usize];
        let mut potential_pawn_atk = pawn_attacks_bb(
            if color == WHITE as usize { BLACK } else { WHITE },
            enemy_pawns,
        );

        let mut ep = enemy_pawns;
        for _ in 0..4 {
            ep = if color == WHITE as usize { ep >> 8 } else { ep << 8 };
            potential_pawn_atk |= pawn_attacks_bb(
                if color == WHITE as usize { BLACK } else { WHITE },
                ep,
            );
        }

        let enemy_half = if color == WHITE as usize {
            !0u64 << 32
        } else {
            (1u64 << 32) - 1
        };
        let holes = enemy_half & !potential_pawn_atk & !board.occupancy[color ^ 1];

        let mut minor_on_holes = 0f64;
        let mut knights = board.pieces[color][KNIGHT as usize];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            minor_on_holes += popcount(knight_attacks(sq) & holes) as f64;
        }
        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            minor_on_holes += popcount(bishop_attacks(sq, board.all) & holes) as f64;
        }

        tr.weak_square_mg += sign * mg_w * minor_on_holes;
        tr.weak_square_eg += sign * eg_w * minor_on_holes;
    }

    // King safety (quadratic term linearized at current point).
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };
        let them = color ^ 1;
        let king_sq = board.king_sq[them] as usize;
        let king_zone = king_attacks(board.king_sq[them]) | (1u64 << king_sq);

        let mut num_attackers = 0i32;
        let mut w_hits = [0.0f64; 6];
        let mut sc_hits = [0.0f64; 6];

        // Pawn contribution is scaled by number of attacked king-zone squares.
        let our_pawn_atk = pawn_attacks_bb(
            if color == WHITE as usize { WHITE } else { BLACK },
            board.pieces[color][PAWN as usize],
        );
        let pawn_atk_count = popcount(our_pawn_atk & king_zone) as f64;
        if pawn_atk_count > 0.0 {
            w_hits[PAWN as usize] += pawn_atk_count;
            num_attackers += 1;
        }

        let mut knights = board.pieces[color][KNIGHT as usize];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            if knight_attacks(sq) & king_zone != 0 {
                w_hits[KNIGHT as usize] += 1.0;
                num_attackers += 1;
            }
        }
        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            if bishop_attacks(sq, board.all) & king_zone != 0 {
                w_hits[BISHOP as usize] += 1.0;
                num_attackers += 1;
            }
        }
        let mut rooks = board.pieces[color][ROOK as usize];
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            if rook_attacks(sq, board.all) & king_zone != 0 {
                w_hits[ROOK as usize] += 1.0;
                num_attackers += 1;
            }
        }
        let mut queens = board.pieces[color][QUEEN as usize];
        while queens != 0 {
            let sq = pop_lsb(&mut queens);
            if queen_attacks(sq, board.all) & king_zone != 0 {
                w_hits[QUEEN as usize] += 1.0;
                num_attackers += 1;
            }
        }

        // Safe checks.
        let enemy_king = board.king_sq[them];
        let enemy_pawn_def = pawn_attacks_bb(
            if them == WHITE as usize { WHITE } else { BLACK },
            board.pieces[them][PAWN as usize],
        );
        let safe_sq = !board.occupancy[color] & !enemy_pawn_def;

        let knight_checks = knight_attacks(enemy_king) & safe_sq;
        let mut kn = board.pieces[color][KNIGHT as usize];
        while kn != 0 {
            let sq = pop_lsb(&mut kn);
            if knight_attacks(sq) & knight_checks != 0 {
                sc_hits[KNIGHT as usize] += 1.0;
                break;
            }
        }
        let bishop_checks = bishop_attacks(enemy_king, board.all) & safe_sq;
        let mut bi = board.pieces[color][BISHOP as usize];
        while bi != 0 {
            let sq = pop_lsb(&mut bi);
            if bishop_attacks(sq, board.all) & bishop_checks != 0 {
                sc_hits[BISHOP as usize] += 1.0;
                break;
            }
        }
        let rook_checks = rook_attacks(enemy_king, board.all) & safe_sq;
        let mut ro = board.pieces[color][ROOK as usize];
        while ro != 0 {
            let sq = pop_lsb(&mut ro);
            if rook_attacks(sq, board.all) & rook_checks != 0 {
                sc_hits[ROOK as usize] += 1.0;
                break;
            }
        }
        let queen_checks = rook_checks | bishop_checks;
        let mut qu = board.pieces[color][QUEEN as usize];
        while qu != 0 {
            let sq = pop_lsb(&mut qu);
            if queen_attacks(sq, board.all) & queen_checks != 0 {
                sc_hits[QUEEN as usize] += 1.0;
                break;
            }
        }

        if num_attackers >= 2 {
            let mut attack_units = 0.0f64;
            for p in 0..6usize {
                attack_units += w_hits[p] * params.king_attack_weight[p];
                attack_units += sc_hits[p] * params.safe_check_bonus[p];
            }
            let queen_scale = if board.pieces[color][QUEEN as usize] == 0 { 0.5 } else { 1.0 };
            let dpen_du = queen_scale * (2.0 * attack_units / 100.0);
            for p in 0..6usize {
                tr.king_attack_weight[p] += sign * mg_w * dpen_du * w_hits[p];
                tr.safe_check_bonus[p] += sign * mg_w * dpen_du * sc_hits[p];
            }
        }
    }

    // King tropism.
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };
        let enemy_king_sq = board.king_sq[color ^ 1];

        let mut knights = board.pieces[color][KNIGHT as usize];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            let dist = chebyshev(sq, enemy_king_sq);
            if dist <= 5 {
                tr.knight_tropism_mg += sign * mg_w * (7 - dist) as f64;
            }
        }
        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            let dist = chebyshev(sq, enemy_king_sq);
            if dist <= 5 {
                tr.bishop_tropism_mg += sign * mg_w * (7 - dist) as f64;
            }
        }
        let mut rooks = board.pieces[color][ROOK as usize];
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            let dist = chebyshev(sq, enemy_king_sq);
            if dist <= 5 {
                tr.rook_tropism_mg += sign * mg_w * (7 - dist) as f64;
            }
        }
        let mut queens = board.pieces[color][QUEEN as usize];
        while queens != 0 {
            let sq = pop_lsb(&mut queens);
            let dist = chebyshev(sq, enemy_king_sq);
            if dist <= 5 {
                let v = (7 - dist) as f64;
                tr.queen_tropism_mg += sign * mg_w * v;
                tr.queen_tropism_eg += sign * eg_w * v;
            }
        }
    }

    // Hanging pieces (loose pieces attacked by enemy pawns).
    for color in 0..2usize {
        let them = color ^ 1;
        let sign = if them == side { 1.0 } else { -1.0 };
        let our_pawn_def = pawn_attacks_bb(
            if color == WHITE as usize { WHITE } else { BLACK },
            board.pieces[color][PAWN as usize],
        );
        let their_pawn_atk = pawn_attacks_bb(
            if them == WHITE as usize { WHITE } else { BLACK },
            board.pieces[them][PAWN as usize],
        );
        let our_pieces = board.occupancy[color]
            & !board.pieces[color][PAWN as usize]
            & !board.pieces[color][KING as usize];
        let loose_count = popcount(our_pieces & their_pawn_atk & !our_pawn_def) as f64;
        tr.hanging_piece_mg += sign * mg_w * loose_count;
        tr.hanging_piece_eg += sign * eg_w * loose_count;
    }

    // Outposts.
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };
        let enemy_pawns = board.pieces[color ^ 1][PAWN as usize];
        let our_pawns = board.pieces[color][PAWN as usize];

        let mut knights = board.pieces[color][KNIGHT as usize];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            let rank = if color == WHITE as usize { sq / 8 } else { 7 - sq / 8 };
            let file = (sq % 8) as usize;
            if rank >= 3 && rank <= 5 {
                let pawn_support = pawn_attacks(
                    if color == WHITE as usize { BLACK } else { WHITE },
                    sq,
                ) & our_pawns;
                if pawn_support != 0 {
                    let adj_files = if file > 0 { FILE_MASKS[file - 1] } else { 0 }
                        | if file < 7 { FILE_MASKS[file + 1] } else { 0 };
                    let sq_rank = (sq / 8) as usize;
                    let ahead = if color == WHITE as usize {
                        if sq_rank < 7 { !0u64 << ((sq_rank + 1) * 8) } else { 0 }
                    } else if sq_rank > 0 {
                        (1u64 << (sq_rank * 8)) - 1
                    } else {
                        0
                    };
                    if adj_files & enemy_pawns & ahead == 0 {
                        tr.knight_outpost_mg += sign * mg_w;
                        tr.knight_outpost_eg += sign * eg_w;
                    }
                }
            }
        }

        let mut bishops = board.pieces[color][BISHOP as usize];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            let rank = if color == WHITE as usize { sq / 8 } else { 7 - sq / 8 };
            let file = (sq % 8) as usize;
            if rank >= 3 && rank <= 5 {
                let pawn_support = pawn_attacks(
                    if color == WHITE as usize { BLACK } else { WHITE },
                    sq,
                ) & our_pawns;
                if pawn_support != 0 {
                    let adj_files = if file > 0 { FILE_MASKS[file - 1] } else { 0 }
                        | if file < 7 { FILE_MASKS[file + 1] } else { 0 };
                    let sq_rank = (sq / 8) as usize;
                    let ahead = if color == WHITE as usize {
                        if sq_rank < 7 { !0u64 << ((sq_rank + 1) * 8) } else { 0 }
                    } else if sq_rank > 0 {
                        (1u64 << (sq_rank * 8)) - 1
                    } else {
                        0
                    };
                    if adj_files & enemy_pawns & ahead == 0 {
                        tr.bishop_outpost_mg += sign * mg_w;
                        tr.bishop_outpost_eg += sign * eg_w;
                    }
                }
            }
        }
    }

    // Bishop on long diagonal.
    {
        let long_diag = 0x8040201008040201u64 | 0x0102040810204080u64;
        for color in 0..2usize {
            let sign = if color == side { 1.0 } else { -1.0 };
            let mut bishops = board.pieces[color][BISHOP as usize];
            while bishops != 0 {
                let sq = pop_lsb(&mut bishops);
                if (1u64 << sq) & long_diag != 0 {
                    let mob = popcount(bishop_attacks(sq, board.all));
                    if mob >= 5 {
                        tr.bishop_long_diag_mg += sign * mg_w;
                        tr.bishop_long_diag_eg += sign * eg_w;
                    }
                }
            }
        }
    }

    // Space bonus term (the first SPACE_BONUS_MG usage).
    if phase >= 12.0 {
        let center_files = FILE_MASKS[2] | FILE_MASKS[3] | FILE_MASKS[4] | FILE_MASKS[5];
        for color in 0..2usize {
            let sign = if color == side { 1.0 } else { -1.0 };
            let their_pawns = board.pieces[color ^ 1][PAWN as usize];
            let enemy_half = if color == WHITE as usize { !0u64 << 32 } else { (1u64 << 32) - 1 };
            let enemy_pawn_atk = pawn_attacks_bb(
                if color == WHITE as usize { BLACK } else { WHITE },
                their_pawns,
            );
            let safe_space = center_files & enemy_half & !enemy_pawn_atk & !board.all;
            let space_count = popcount(safe_space) as f64;
            tr.space_bonus_mg += sign * mg_w * space_count;
        }
    }

    // King pawn proximity and king center in endgame.
    if phase <= 8.0 {
        for color in 0..2usize {
            let sign = if color == side { 1.0 } else { -1.0 };
            let king_sq = board.king_sq[color];
            let mut pawns = board.pieces[color][PAWN as usize];
            while pawns != 0 {
                let sq = pop_lsb(&mut pawns);
                let dist = chebyshev(king_sq, sq);
                if dist <= 3 {
                    tr.king_pawn_proximity_eg += sign * eg_w * (4 - dist) as f64;
                }
            }

            let ksq = board.king_sq[color];
            let kr = (ksq / 8) as i32;
            let kf = (ksq % 8) as i32;
            let center_dist = (kr - 3).abs().min((kr - 4).abs())
                + (kf - 3).abs().min((kf - 4).abs());
            tr.king_center_eg += sign * eg_w * (6 - center_dist) as f64;
        }
    }

    // Pawn storm.
    if phase >= 12.0 {
        let wk_file = (board.king_sq[0] % 8) as i32;
        let bk_file = (board.king_sq[1] % 8) as i32;
        let opposite_sides = (wk_file <= 2 && bk_file >= 5) || (wk_file >= 5 && bk_file <= 2);
        if opposite_sides {
            for color in 0..2usize {
                let sign = if color == side { 1.0 } else { -1.0 };
                let enemy_king_file = (board.king_sq[color ^ 1] % 8) as usize;
                let our_pawns = board.pieces[color][PAWN as usize];
                for f in enemy_king_file.saturating_sub(1)..=(enemy_king_file + 1).min(7) {
                    let mut file_pawns = our_pawns & FILE_MASKS[f];
                    while file_pawns != 0 {
                        let sq = pop_lsb(&mut file_pawns);
                        let rank = if color == WHITE as usize {
                            (sq / 8) as usize
                        } else {
                            7 - (sq / 8) as usize
                        };
                        tr.pawn_storm_mg[rank] += sign * mg_w;
                    }
                }
            }
        }
    }

    // Enemy pawn storm.
    if phase >= 10.0 {
        for color in 0..2usize {
            let sign = if color == side { 1.0 } else { -1.0 };
            let king_file = (board.king_sq[color] % 8) as usize;
            let enemy_pawns = board.pieces[color ^ 1][PAWN as usize];
            for f in king_file.saturating_sub(1)..=(king_file + 1).min(7) {
                let mut file_pawns = enemy_pawns & FILE_MASKS[f];
                while file_pawns != 0 {
                    let sq = pop_lsb(&mut file_pawns);
                    let rank = if color == WHITE as usize {
                        7 - (sq / 8) as usize
                    } else {
                        (sq / 8) as usize
                    };
                    tr.enemy_storm_mg[rank] += sign * mg_w;
                }
            }
        }
    }

    // King open/semi-open files
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };

        let king_sq = board.king_sq[color];
        let king_file = (king_sq % 8) as usize;
        let our_pawns = board.pieces[color][PAWN as usize];
        let their_pawns = board.pieces[color ^ 1][PAWN as usize];

        let mut open_count = 0f64;
        let mut semi_count = 0f64;
        for f in king_file.saturating_sub(1)..=(king_file + 1).min(7) {
            let mask = FILE_MASKS[f];
            if mask & our_pawns == 0 {
                if mask & their_pawns == 0 {
                    open_count += 1.0;
                } else {
                    semi_count += 1.0;
                }
            }
        }

        tr.king_open_file_mg += sign * mg_w * open_count;
        tr.king_semi_open_file_mg += sign * mg_w * semi_count;
    }

    // Pawn shield and shield gaps
    for color in 0..2usize {
        let sign = if color == side { 1.0 } else { -1.0 };
        let king_sq = board.king_sq[color];
        let king_file = (king_sq % 8) as usize;

        if king_file <= 2 || king_file >= 5 {
            let our_pawns = board.pieces[color][PAWN as usize];
            let shield_rank = if color == WHITE as usize {
                (king_sq / 8 + 1) as usize
            } else {
                (king_sq / 8).wrapping_sub(1) as usize
            };

            if shield_rank < 8 {
                let mut shield_files = FILE_MASKS[king_file];
                if king_file > 0 {
                    shield_files |= FILE_MASKS[king_file - 1];
                }
                if king_file < 7 {
                    shield_files |= FILE_MASKS[king_file + 1];
                }

                let shield_rank_mask = 0xFFu64 << (shield_rank * 8);
                let shield_pawns = popcount(our_pawns & shield_files & shield_rank_mask) as f64;
                tr.pawn_shield_mg += sign * mg_w * shield_pawns;

                let mut king_gap = 0f64;
                let mut adj_gap = 0f64;
                for f in king_file.saturating_sub(1)..=(king_file + 1).min(7) {
                    if FILE_MASKS[f] & our_pawns & shield_rank_mask == 0 {
                        if f == king_file {
                            king_gap += 1.0;
                        } else {
                            adj_gap += 1.0;
                        }
                    }
                }
                tr.shield_gap_king_file_mg += sign * mg_w * king_gap;
                tr.shield_gap_adj_file_mg += sign * mg_w * adj_gap;
            }
        }
    }

    let default_vec = DEFAULT_VEC.get_or_init(|| EvalParams::default().to_vec());
    let params_vec = params.to_vec();
    let trace_dense = tr.to_vec();

    let mut delta = 0.0;
    let mut sparse = Vec::new();

    for i in 0..NUM_PARAMS {
        let c = trace_dense[i];
        if c.abs() > 1e-12 {
            sparse.push((i, c));
            delta += (params_vec[i] - default_vec[i]) * c;
        }
    }

    (base_score + delta, EvalTrace { coeffs: sparse })
}

static DEFAULT_VEC: OnceLock<Vec<f64>> = OnceLock::new();

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{init_zobrist, Board};

    fn init_all() {
        crate::magic::init_magics();
        crate::bitboard::init_tables();
        init_zobrist();
    }

    #[test]
    fn default_matches_base_eval() {
        init_all();

        let params = EvalParams::default();
        let fens = [
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "r1bq1rk1/pppn1ppp/2pbpn2/8/2BP4/2N2N2/PPQ2PPP/R1B2RK1 w - - 0 9",
            "8/2k5/3p4/3P4/2K5/8/8/8 w - - 0 1",
            "r3k2r/pppq1ppp/2n5/3np3/3PP3/2N2N2/PPP2PPP/R2Q1RK1 w kq - 0 10",
        ];

        for fen in fens {
            let board = Board::from_fen(fen);
            let mut pt = PawnTable::new();
            let base = eval::evaluate(&board, &mut pt) as f64;
            let (with_trace, _) = evaluate_with_trace(&board, &params);
            assert!(
                (with_trace - base).abs() <= 1.0,
                "Mismatch for FEN {}: base={} trace={}",
                fen,
                base,
                with_trace
            );
        }
    }
}
