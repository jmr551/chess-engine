use crate::board::Board;
use crate::eval::{evaluate, pawn_hash, PawnTable};
use crate::movegen::*;
use crate::movesort::*;
use crate::time_mgmt::TimeControl;
use crate::tt::*;
use crate::types::*;

use std::sync::OnceLock;
use std::sync::atomic::Ordering;

// Precomputed LMR reduction table: [depth][move_count]
static LMR_TABLE: OnceLock<[[i32; 64]; 64]> = OnceLock::new();

pub fn init_lmr() {
    LMR_TABLE.get_or_init(|| {
        let mut table = [[0i32; 64]; 64];
        for depth in 1..64 {
            for moves in 1..64 {
                table[depth][moves] =
                    1 + ((depth as f64).ln() * (moves as f64).ln() / 2.5) as i32;
            }
        }
        table
    });
}

#[inline(always)]
fn lmr_reduction(depth: i32, moves_searched: usize) -> i32 {
    let d = (depth as usize).min(63);
    let m = moves_searched.min(63);
    LMR_TABLE.get().unwrap()[d][m]
}

/// Continuation history: indexed by [prev_piece][prev_to][curr_piece][curr_to]
/// Tracks which quiet moves are good/bad after a specific previous move
pub struct ContHistory {
    data: Vec<i32>,
}

impl ContHistory {
    pub fn new() -> Self {
        ContHistory { data: vec![0i32; 6 * 64 * 6 * 64] }
    }

    #[inline(always)]
    fn idx(pp: usize, pt: usize, cp: usize, ct: usize) -> usize {
        pp * (64 * 6 * 64) + pt * (6 * 64) + cp * 64 + ct
    }

    #[inline(always)]
    pub fn get(&self, prev_piece: usize, prev_to: usize, piece: usize, to_sq: usize) -> i32 {
        self.data[Self::idx(prev_piece, prev_to, piece, to_sq)]
    }

    #[inline(always)]
    pub fn update(&mut self, prev_piece: usize, prev_to: usize, piece: usize, to_sq: usize, bonus: i32) {
        let idx = Self::idx(prev_piece, prev_to, piece, to_sq);
        let h = &mut self.data[idx];
        *h += bonus - *h * bonus.abs() / 16384;
    }
}

/// Correction history: corrects static eval based on pawn structure
/// Indexed by [side][pawn_hash & mask]
pub struct CorrectionHistory {
    data: Vec<[i32; 2]>,
    mask: usize,
}

impl CorrectionHistory {
    pub fn new() -> Self {
        let size = 16384; // 16K entries
        CorrectionHistory {
            data: vec![[0i32; 2]; size],
            mask: size - 1,
        }
    }

    #[inline(always)]
    pub fn get(&self, pawn_hash: u64, side: usize) -> i32 {
        self.data[(pawn_hash as usize) & self.mask][side]
    }

    #[inline(always)]
    pub fn update(&mut self, pawn_hash: u64, side: usize, diff: i32) {
        let entry = &mut self.data[(pawn_hash as usize) & self.mask][side];
        // Smooth update: weighted average, clamped to reasonable range
        *entry += (diff - *entry) / 16;
        *entry = (*entry).clamp(-256, 256);
    }
}

pub struct SearchInfo {
    pub nodes: u64,
    pub ply: usize,
    pub seldepth: usize,
    pub root_depth: i32,
    pub killers: [[Move; 2]; MAX_PLY],
    pub history: [[[i32; 64]; 64]; 2],
    pub cap_history: [[[i32; 6]; 64]; 6], // [piece][to_sq][captured_piece]
    pub cont_history: ContHistory,         // 1-ply: [prev_piece][prev_to][piece][to_sq]
    pub cont_history_2: ContHistory,       // 2-ply: [prev2_piece][prev2_to][piece][to_sq]
    pub countermoves: [[Move; 64]; 64],   // indexed by [from][to] of previous move
    pub eval_stack: [i32; MAX_PLY],       // static eval at each ply for improving detection
    pub move_stack: [Move; MAX_PLY],      // move made at each ply (for cont_history_2)
    pub correction: CorrectionHistory,    // pawn-structure-based eval correction
    pub pawn_table: PawnTable,            // per-thread pawn hash table
    pub tc: TimeControl,
    pub stopped: bool,
    pub best_move: Move,
    pub pv: Vec<Vec<Move>>,
    pub smp_thread_id: usize,            // 0 = main thread (prints info)
}

impl SearchInfo {
    pub fn new() -> Self {
        SearchInfo {
            nodes: 0,
            ply: 0,
            seldepth: 0,
            root_depth: 0,
            killers: [[Move::NONE; 2]; MAX_PLY],
            history: [[[0i32; 64]; 64]; 2],
            cap_history: [[[0i32; 6]; 64]; 6],
            cont_history: ContHistory::new(),
            cont_history_2: ContHistory::new(),
            countermoves: [[Move::NONE; 64]; 64],
            eval_stack: [0i32; MAX_PLY],
            move_stack: [Move::NONE; MAX_PLY],
            correction: CorrectionHistory::new(),
            pawn_table: PawnTable::new(),
            tc: TimeControl::new(),
            stopped: false,
            best_move: Move::NONE,
            pv: vec![Vec::new(); MAX_PLY + 1],
            smp_thread_id: 0,
        }
    }

    /// Age history tables by halving all values. Prevents stale data between searches.
    fn age_history(&mut self) {
        for side in 0..2 {
            for from in 0..64 {
                for to in 0..64 {
                    self.history[side][from][to] /= 2;
                }
            }
        }
        for p in 0..6 {
            for sq in 0..64 {
                for c in 0..6 {
                    self.cap_history[p][sq][c] /= 2;
                }
            }
        }
        for v in self.cont_history.data.iter_mut() {
            *v /= 2;
        }
        for v in self.cont_history_2.data.iter_mut() {
            *v /= 2;
        }
    }

    fn check_time(&mut self) {
        if self.nodes & 2047 == 0 {
            if crate::threads::STOP.load(Ordering::Relaxed) {
                self.stopped = true;
            } else if self.tc.hard_stop() {
                self.stopped = true;
            }
        }
    }
}

#[inline(always)]
fn static_eval_cp(board: &Board, pt: &mut PawnTable) -> i32 {
    let classical = evaluate(board, pt);
    if crate::nnue::is_enabled() {
        let nnue = crate::nnue::evaluate(board);
        // Blend is configurable via UCI option NNUEBlend (0..100).
        let blend = crate::nnue::blend_percent();
        (classical * (100 - blend) + nnue * blend) / 100
    } else {
        classical
    }
}

pub fn iterative_deepening(board: &mut Board, info: &mut SearchInfo, tt: &TT) {
    info.stopped = false;
    info.nodes = 0;
    info.best_move = Move::NONE;
    info.age_history();
    if crate::nnue::is_enabled() {
        crate::nnue::reset_thread_cache();
    }

    let max_depth = info.tc.max_depth;
    let mut prev_score = 0i32;
    let mut prev_best = Move::NONE;
    let mut bm_stability = 0u32;

    let is_main = info.smp_thread_id == 0;

    for depth in 1..=max_depth {
        // Lazy SMP depth diversification: helper threads skip certain depths
        // to explore different parts of the search tree
        if !is_main && depth >= 5 {
            let tid = info.smp_thread_id;
            // Odd threads search odd depths, even threads search even depths (after thread 2)
            if tid >= 2 && (depth as usize % 2) != (tid % 2) {
                continue;
            }
        }

        info.ply = 0;
        info.seldepth = 0;
        info.root_depth = depth;

        // Aspiration windows: use narrow window around previous score at depth >= 4
        let mut score = 0i32;
        if depth >= 4 {
            let mut delta = if depth >= 10 { 25 } else { 35 };
            let mut alpha = (prev_score - delta).max(-INFINITY);
            let mut beta = (prev_score + delta).min(INFINITY);

            loop {
                score = negamax(board, depth, alpha, beta, info, tt, true);

                if info.stopped {
                    break;
                }

                if score <= alpha {
                    // Fail low: widen alpha more aggressively, also open beta
                    alpha = (score - delta).max(-INFINITY);
                    beta = (prev_score + delta).min(INFINITY);
                    delta = delta * 2;
                } else if score >= beta {
                    // Fail high: widen beta
                    beta = (score + delta).min(INFINITY);
                    delta = delta * 3 / 2;
                } else {
                    break;
                }

                if delta > 800 {
                    score = negamax(board, depth, -INFINITY, INFINITY, info, tt, true);
                    break;
                }
            }

            if info.stopped {
                break;
            }
        } else {
            score = negamax(board, depth, -INFINITY, INFINITY, info, tt, true);
            if info.stopped {
                break;
            }
        }

        prev_score = score;

        info.best_move = if !info.pv[0].is_empty() {
            info.pv[0][0]
        } else {
            info.best_move
        };

        // Only main thread handles time management and info output
        if is_main {
            // Score instability: if score drops significantly, extend search time
            if depth >= 5 && !info.tc.infinite {
                let score_drop = prev_score - score;
                if score_drop > 30 {
                    let extend_pct = ((score_drop as u64) * 2).min(50);
                    let extra = info.tc.allocated_ms * extend_pct / 100;
                    info.tc.allocated_ms += extra;
                    info.tc.allocated_ms = info.tc.allocated_ms.min(info.tc.max_ms);
                }
            }

            // Track best move stability for time management
            if info.best_move == prev_best {
                bm_stability += 1;
            } else {
                bm_stability = 0;
                prev_best = info.best_move;
            }

            let elapsed = info.tc.elapsed_ms().max(1);
            let nps = info.nodes * 1000 / elapsed;
            let hashfull = tt.hashfull();
            let pv_str: String = info.pv[0]
                .iter()
                .map(|m| m.to_uci())
                .collect::<Vec<_>>()
                .join(" ");

            if score > MATE_SCORE - 100 {
                let mate_in = ((MATE_SCORE - score + 1) / 2) as i32;
                println!(
                    "info depth {} seldepth {} score mate {} nodes {} time {} nps {} hashfull {} pv {}",
                    depth, info.seldepth, mate_in, info.nodes, elapsed, nps, hashfull, pv_str
                );
            } else if score < -MATE_SCORE + 100 {
                let mate_in = -((MATE_SCORE + score + 1) / 2) as i32;
                println!(
                    "info depth {} seldepth {} score mate {} nodes {} time {} nps {} hashfull {} pv {}",
                    depth, info.seldepth, mate_in, info.nodes, elapsed, nps, hashfull, pv_str
                );
            } else {
                println!(
                    "info depth {} seldepth {} score cp {} nodes {} time {} nps {} hashfull {} pv {}",
                    depth, info.seldepth, score, info.nodes, elapsed, nps, hashfull, pv_str
                );
            }

            if info.tc.should_stop_with_stability(bm_stability) {
                break;
            }
        }
    }
}

fn negamax(
    board: &mut Board,
    depth: i32,
    mut alpha: i32,
    beta: i32,
    info: &mut SearchInfo,
    tt: &TT,
    is_pv: bool,
) -> i32 {
    // Ply overflow guard: return eval if we've gone too deep
    if info.ply >= MAX_PLY - 1 {
        return if !board.in_check() { static_eval_cp(board, &mut info.pawn_table) } else { 0 };
    }

    info.pv[info.ply].clear();

    info.nodes += 1;
    if info.ply > info.seldepth {
        info.seldepth = info.ply;
    }
    info.check_time();
    if info.stopped {
        return 0;
    }

    // Mate distance pruning: if we already found a forced mate, prune positions
    // that can't possibly yield a shorter one
    if info.ply > 0 {
        let mating_value = MATE_SCORE - info.ply as i32;
        if mating_value < beta {
            let beta = mating_value;
            if alpha >= beta {
                return beta;
            }
        }
        let mated_value = -MATE_SCORE + info.ply as i32;
        if mated_value > alpha {
            let alpha = mated_value;
            if alpha >= beta {
                return alpha;
            }
        }
    }

    // Draw detection
    if info.ply > 0 && (board.is_repetition() || board.halfmove_clock >= 100 || board.is_material_draw()) {
        return contempt(board);
    }

    if depth <= 0 {
        return quiescence(board, alpha, beta, info, tt);
    }

    let in_check = board.in_check();
    let depth = if in_check { depth + 1 } else { depth };

    // TT probe
    let mut tt_score = 0i32;
    let mut tt_depth = -1i32;
    let mut tt_flag = TT_FLAG_ALPHA;
    let tt_move = {
        let mut tt_mv = Move::NONE;
        if let Some((can_cut, score, best_mv, entry_depth, flag)) = tt.probe_full(board.hash, depth, alpha, beta) {
            tt_mv = best_mv;
            tt_score = score_from_tt(score, info.ply);
            tt_depth = entry_depth;
            tt_flag = flag;
            if can_cut && !is_pv && info.ply > 0 {
                return score_from_tt(score, info.ply);
            }
        }
        tt_mv
    };

    // Static eval for pruning decisions, corrected by pawn-structure history
    let static_eval = if !in_check {
        let raw = static_eval_cp(board, &mut info.pawn_table);
        let corr = info.correction.get(pawn_hash(board), board.side as usize);
        raw + corr
    } else {
        -INFINITY
    };

    // Store eval in stack for improving detection
    if info.ply < MAX_PLY {
        info.eval_stack[info.ply] = static_eval;
    }

    // Improving: is our static eval better than 2 plies ago?
    // Falls back to ply-4 when ply-2 was in check (eval = -INFINITY)
    let improving = !in_check && info.ply >= 2 && {
        let prev2 = info.eval_stack[info.ply - 2];
        if prev2 != -INFINITY {
            static_eval > prev2
        } else if info.ply >= 4 {
            static_eval > info.eval_stack[info.ply - 4]
        } else {
            false
        }
    };

    // Use TT score to correct eval for pruning when it provides better information
    let eval = if !in_check && tt_move != Move::NONE {
        match tt_flag {
            TT_FLAG_EXACT => tt_score,
            TT_FLAG_BETA if tt_score > static_eval => tt_score,
            TT_FLAG_ALPHA if tt_score < static_eval => tt_score,
            _ => static_eval,
        }
    } else {
        static_eval
    };

    // Razoring: at low depths, if eval is far below alpha, drop to qsearch
    if !in_check && !is_pv && depth <= 3 && info.ply > 0 {
        let razor_margin = 250 + 150 * depth;
        if eval + razor_margin < alpha {
            if depth == 1 {
                // At depth 1, just return qsearch directly (no re-check needed)
                return quiescence(board, alpha, beta, info, tt);
            }
            let qscore = quiescence(board, alpha, beta, info, tt);
            if qscore < alpha {
                return qscore;
            }
        }
    }

    // Reverse futility pruning (static null move pruning)
    if !in_check && !is_pv && depth <= 6 && info.ply > 0 {
        let rfp_margin = if improving { 50 + 60 * depth } else { 50 + 90 * depth };
        if eval - rfp_margin >= beta {
            return eval - rfp_margin;
        }
    }

    // Null move pruning
    if !in_check && !is_pv && depth >= 3 && info.ply > 0 && board.has_non_pawn_material(board.side)
        && eval >= beta
    {
        let r = 3 + depth / 3 + ((eval - beta) / 250).min(3) + if !improving { 1 } else { 0 };
        board.make_null_move();
        info.ply += 1;
        let null_score = -negamax(board, depth - 1 - r, -beta, -beta + 1, info, tt, false);
        info.ply -= 1;
        board.unmake_null_move();

        if info.stopped {
            return 0;
        }
        if null_score >= beta {
            // At high depths, verify NMP with a reduced search to prevent unsound cutoffs
            if depth >= 14 {
                let v_score = negamax(board, depth - r - 1, beta - 1, beta, info, tt, false);
                if info.stopped { return 0; }
                if v_score >= beta {
                    return beta;
                }
            } else {
                return beta;
            }
        }
    }

    // ProbCut: if a shallow search at a higher beta confirms we're way above beta, prune
    if !in_check && !is_pv && depth >= 5 && info.ply > 0
        && eval >= beta - 100
    {
        let pc_beta = beta + 200;
        let pc_depth = depth - 4;
        let mut captures = Vec::with_capacity(64);
        generate_pseudo_captures(board, &mut captures);
        let mut cap_scores: Vec<i32> = captures.iter().map(|m| score_capture(*m, board)).collect();
        let us_pc = board.side;
        for i in 0..captures.len() {
            pick_move(&mut captures, &mut cap_scores, i);
            let mv = captures[i];
            if cap_scores[i] < 0 { break; }

            board.make_move(mv);
            if board.is_square_attacked(board.king_sq[us_pc as usize], board.side) {
                board.unmake_move();
                continue;
            }
            info.ply += 1;
            let score = -negamax(board, pc_depth, -pc_beta, -pc_beta + 1, info, tt, false);
            info.ply -= 1;
            board.unmake_move();

            if info.stopped { return 0; }
            if score >= pc_beta {
                return score;
            }
        }
    }

    // IIR: Internal Iterative Reductions - reduce depth when no TT move available
    let depth = if tt_move == Move::NONE && depth >= 4 {
        depth - 1
    } else {
        depth
    };

    let mut moves = Vec::with_capacity(256);
    generate_pseudo_legal(board, &mut moves);
    let our_side = board.side;

    // Singular extensions: if TT move is significantly better, extend its search
    let mut singular_move = Move::NONE;
    let mut singular_double = false; // very clearly singular => double extend
    let mut singular_failed = false; // SE failed => negative extension for non-TT moves
    if depth >= 8 && tt_move != Move::NONE && !in_check && info.ply > 0
        && tt_depth >= depth - 3 && tt_flag != TT_FLAG_ALPHA
    {
        let s_beta = (tt_score - 2 * depth).max(-INFINITY);
        let s_depth = (depth - 1) / 2;

        // Search all moves except TT move with reduced depth and narrow window
        let mut se_best = -INFINITY;
        for mv in &moves {
            if *mv == tt_move {
                continue;
            }
            board.make_move(*mv);
            if board.is_square_attacked(board.king_sq[our_side as usize], board.side) {
                board.unmake_move();
                continue;
            }
            info.ply += 1;
            let se_score = -negamax(board, s_depth, -s_beta - 1, -s_beta, info, tt, false);
            info.ply -= 1;
            board.unmake_move();
            if info.stopped {
                return 0;
            }
            if se_score > se_best {
                se_best = se_score;
            }
            if se_best >= s_beta {
                break; // Another move is also good, don't extend
            }
        }

        if se_best < s_beta {
            singular_move = tt_move; // TT move is singular - extend it
            // Double extension: if margin is very large, extend by 2
            if tt_score - s_beta > 100 && (info.ply as i32) < 2 * info.root_depth {
                singular_double = true;
            }
        } else {
            // SE failed: not singular, other moves are also good (multi-cut signal)
            singular_failed = true;
            // Multi-cut: if alternatives are well above beta, prune entire node
            if se_best >= beta && depth >= 10 {
                return se_best;
            }
        }
    }

    let killers = if info.ply < MAX_PLY {
        info.killers[info.ply]
    } else {
        [Move::NONE; 2]
    };

    // Get countermove and previous move info for continuation history
    let (countermove, prev_piece, prev_to) = if info.ply > 0 {
        let prev_mv = board.history.last().map(|u| u.mv).unwrap_or(Move::NONE);
        if prev_mv != Move::NONE && prev_mv != Move::NULL {
            (
                info.countermoves[prev_mv.from_sq() as usize][prev_mv.to_sq() as usize],
                prev_mv.piece() as usize,
                prev_mv.to_sq() as usize,
            )
        } else {
            (Move::NONE, 6, 0)
        }
    } else {
        (Move::NONE, 6, 0)
    };

    // Get 2-ply-ago move info for cont_history_2 (our previous move)
    let (prev2_piece, prev2_to) = if info.ply >= 2 {
        let mv2 = info.move_stack[info.ply - 2];
        if mv2 != Move::NONE && mv2 != Move::NULL {
            (mv2.piece() as usize, mv2.to_sq() as usize)
        } else {
            (6, 0)
        }
    } else {
        (6, 0)
    };

    let mut scores = Vec::with_capacity(moves.len());
    score_moves(&moves, &mut scores, tt_move, &killers, countermove, &info.history, &info.cap_history, board.side, board);

    // Add continuation history bonus for quiet moves (1-ply and 2-ply)
    for i in 0..moves.len() {
        let mv = moves[i];
        if !mv.is_capture() && !mv.is_promotion() && !mv.is_ep() {
            let piece = mv.piece() as usize;
            let to = mv.to_sq() as usize;
            if piece < 6 {
                if prev_piece < 6 {
                    scores[i] += info.cont_history.get(prev_piece, prev_to, piece, to) / 2;
                }
                if prev2_piece < 6 {
                    scores[i] += info.cont_history_2.get(prev2_piece, prev2_to, piece, to) / 3;
                }
            }
        }
    }

    let mut best_score = -INFINITY;
    let mut best_move = Move::NONE;
    let mut moves_searched = 0;
    let orig_alpha = alpha;

    // Track quiet moves searched for history penalty
    let mut quiets_searched: Vec<Move> = Vec::with_capacity(32);
    // Track captures searched for capture history penalty
    let mut captures_searched: Vec<Move> = Vec::with_capacity(16);

    // Futility pruning: tighter when improving (position getting better), wider when not
    let futility_pruning = !in_check && !is_pv && depth <= 7 && info.ply > 0 && {
        let margin = if improving {
            [0, 200, 350, 500, 650, 800, 950, 1100][depth as usize]
        } else {
            [0, 300, 450, 600, 750, 900, 1050, 1200][depth as usize]
        };
        eval + margin < alpha
    };

    for i in 0..moves.len() {
        pick_move(&mut moves, &mut scores, i);
        let mv = moves[i];

        let is_quiet = !mv.is_capture() && !mv.is_promotion() && !mv.is_ep();

        // Pre-move pruning (uses pre-move board state; guarded by moves_searched > 0)
        if moves_searched > 0 {
            // Futility pruning: skip quiet moves at low depth when eval is far below alpha
            if futility_pruning && is_quiet {
                moves_searched += 1;
                continue;
            }

            // Late move pruning (LMP): at low depths, skip late quiet and bad capture moves
            let lmp_threshold = if improving { 5 + depth * depth } else { 3 + depth * depth };
            if !in_check && !is_pv && depth <= 7 && moves_searched >= lmp_threshold as usize {
                if is_quiet || (mv.is_capture() && scores[i] < 0) {
                    moves_searched += 1;
                    continue;
                }
            }

            // History pruning: skip quiet moves with very negative combined history
            if !in_check && !is_pv && depth <= 6 && is_quiet {
                let hist = info.history[our_side as usize][mv.from_sq() as usize][mv.to_sq() as usize];
                let ch = if prev_piece < 6 && (mv.piece() as usize) < 6 {
                    info.cont_history.get(prev_piece, prev_to, mv.piece() as usize, mv.to_sq() as usize)
                } else {
                    0
                };
                let combined = hist + ch / 2;
                let hist_threshold = if improving { -3000 * depth } else { -1500 * depth };
                if combined < hist_threshold {
                    moves_searched += 1;
                    continue;
                }
            }

            // SEE pruning: skip bad captures at low depths in non-PV
            if !is_pv && depth <= 5 && mv.is_capture() && !mv.is_promotion() {
                if board.see(mv) < -80 * depth {
                    moves_searched += 1;
                    continue;
                }
            }

            // SEE pruning for quiet moves: at low depth skip moves that lose material
            if !is_pv && !in_check && depth <= 8 && moves_searched > 3 && is_quiet {
                if board.see(mv) < -15 * depth * depth {
                    moves_searched += 1;
                    continue;
                }
            }
        }

        // Pre-move computations that need pre-move board state
        // Recapture detection: only in PV nodes, previous move captured on a square, this move recaptures
        let is_recapture = is_pv && mv.is_capture() && info.ply > 0 && {
            let prev_mv = board.history.last().map(|u| u.mv).unwrap_or(Move::NONE);
            prev_mv != Move::NONE && prev_mv != Move::NULL && prev_mv.is_capture() && mv.to_sq() == prev_mv.to_sq()
        };

        // Extensions: singular move (with double), recapture (PV only), pawn push, negative extension
        let extension = if mv == singular_move {
            if singular_double { 2 } else { 1 }
        } else if is_recapture {
            1
        } else if mv.piece() == PAWN && !mv.is_capture() {
            let to_rank = mv.to_sq() / 8;
            let rel_rank = if our_side == WHITE { to_rank } else { 7 - to_rank };
            if rel_rank >= 6 { 1 } else { 0 }
        } else if singular_failed && !mv.is_capture() {
            -1
        } else {
            0
        };

        // Make move and inline legality check
        board.make_move(mv);
        if board.is_square_attacked(board.king_sq[our_side as usize], board.side) {
            board.unmake_move();
            continue;
        }

        if info.ply < MAX_PLY {
            info.move_stack[info.ply] = mv;
        }
        info.ply += 1;

        let score;
        if moves_searched == 0 {
            score = -negamax(board, depth - 1 + extension, -beta, -alpha, info, tt, is_pv);
        } else {
            // LMR
            let mut reduction = 0;
            if depth >= 3 && moves_searched >= 2 && !in_check {
                if is_quiet {
                    reduction = lmr_reduction(depth, moves_searched);
                    // Adjustments
                    if improving { reduction -= 1; }
                    if !is_pv { reduction += 1; }
                    // Reduce less for killer and countermove
                    if mv == killers[0] || mv == killers[1] || mv == countermove {
                        reduction -= 1;
                    }
                    // Reduce more/less based on history
                    let hist = info.history[board.side as usize ^ 1][mv.from_sq() as usize][mv.to_sq() as usize];
                    reduction -= (hist / 5000).clamp(-2, 2);
                    // Continuation history LMR adjustment + extra for terrible combined
                    let piece = mv.piece() as usize;
                    let to = mv.to_sq() as usize;
                    if piece < 6 {
                        let mut ch = 0i32;
                        if prev_piece < 6 {
                            ch = info.cont_history.get(prev_piece, prev_to, piece, to);
                            reduction -= (ch / 5000).clamp(-1, 1);
                        }
                        if prev2_piece < 6 {
                            let ch2 = info.cont_history_2.get(prev2_piece, prev2_to, piece, to);
                            reduction -= (ch2 / 8000).clamp(-1, 1);
                        }
                        if hist + ch < -8000 {
                            reduction += 1;
                        }
                    }
                    // Eval-based: reduce more when eval is well above beta
                    if eval > beta + 100 {
                        reduction += 1;
                    }
                } else if mv.is_capture() {
                    // LMR for captures: multi-tier SEE + capture history
                    let p = mv.piece() as usize;
                    let t = mv.to_sq() as usize;
                    let c = mv.captured() as usize;
                    let see_val = board.see(mv);
                    if see_val < -50 {
                        reduction = 2 + if !is_pv { 1 } else { 0 };
                    } else if see_val < 0 {
                        reduction = 1 + if !is_pv { 1 } else { 0 };
                    } else if see_val == 0 {
                        reduction = if !is_pv { 1 } else { 0 };
                    }
                    // Adjust based on capture history
                    if p < 6 && c < 6 {
                        let ch_score = info.cap_history[p][t][c];
                        reduction -= (ch_score / 5000).clamp(-1, 1);
                        // Extra reduction for very bad capture history
                        if ch_score < -3000 {
                            reduction += 1;
                        }
                    }
                }
                reduction = reduction.clamp(0, depth - 2);
            }

            let new_depth = depth - 1 + extension - reduction;
            let mut s = -negamax(board, new_depth, -alpha - 1, -alpha, info, tt, false);

            if reduction > 0 && s > alpha {
                s = -negamax(board, depth - 1 + extension, -alpha - 1, -alpha, info, tt, false);
            }

            if s > alpha && s < beta {
                s = -negamax(board, depth - 1 + extension, -beta, -alpha, info, tt, is_pv);
            }

            score = s;
        }

        info.ply -= 1;
        board.unmake_move();

        if info.stopped {
            return 0;
        }

        if score > best_score {
            best_score = score;
            best_move = mv;

            if score > alpha {
                alpha = score;

                let ply = info.ply;
                let child_pv: Vec<Move> = info.pv[ply + 1].clone();
                info.pv[ply].clear();
                info.pv[ply].push(mv);
                info.pv[ply].extend_from_slice(&child_pv);

                if score >= beta {
                    let bonus = (depth * depth) as i32;
                    if is_quiet {
                        if info.ply < MAX_PLY {
                            info.killers[info.ply][1] = info.killers[info.ply][0];
                            info.killers[info.ply][0] = mv;
                        }

                        // History bonus for the move that caused cutoff
                        let h = &mut info.history[board.side as usize][mv.from_sq() as usize]
                            [mv.to_sq() as usize];
                        *h += bonus - *h * bonus.abs() / 16384;

                        // History gravity: penalize all quiet moves that were searched
                        // but didn't cause cutoff
                        for &qm in &quiets_searched {
                            let h = &mut info.history[board.side as usize][qm.from_sq() as usize]
                                [qm.to_sq() as usize];
                            *h -= bonus - *h * bonus.abs() / 16384;
                        }

                        // Update countermove table
                        if info.ply > 0 {
                            let prev_mv = board.history.last().map(|u| u.mv).unwrap_or(Move::NONE);
                            if prev_mv != Move::NONE && prev_mv != Move::NULL {
                                info.countermoves[prev_mv.from_sq() as usize][prev_mv.to_sq() as usize] = mv;
                            }
                        }

                        // Continuation history: bonus for cutoff move, penalty for tried quiets
                        if prev_piece < 6 {
                            let piece = mv.piece() as usize;
                            let to = mv.to_sq() as usize;
                            if piece < 6 {
                                info.cont_history.update(prev_piece, prev_to, piece, to, bonus);
                            }
                            for &qm in &quiets_searched {
                                let qp = qm.piece() as usize;
                                let qt = qm.to_sq() as usize;
                                if qp < 6 {
                                    info.cont_history.update(prev_piece, prev_to, qp, qt, -bonus);
                                }
                            }
                        }
                        // 2-ply continuation history update
                        if prev2_piece < 6 {
                            let piece = mv.piece() as usize;
                            let to = mv.to_sq() as usize;
                            if piece < 6 {
                                info.cont_history_2.update(prev2_piece, prev2_to, piece, to, bonus);
                            }
                            for &qm in &quiets_searched {
                                let qp = qm.piece() as usize;
                                let qt = qm.to_sq() as usize;
                                if qp < 6 {
                                    info.cont_history_2.update(prev2_piece, prev2_to, qp, qt, -bonus);
                                }
                            }
                        }
                    } else if mv.is_capture() {
                        // Capture history bonus for cutoff capture
                        let p = mv.piece() as usize;
                        let t = mv.to_sq() as usize;
                        let c = mv.captured() as usize;
                        if p < 6 && c < 6 {
                            let h = &mut info.cap_history[p][t][c];
                            *h += bonus - *h * bonus.abs() / 16384;
                        }
                        // Capture history gravity: penalize captures that didn't cause cutoff
                        for &cm in &captures_searched {
                            let cp = cm.piece() as usize;
                            let ct = cm.to_sq() as usize;
                            let cc = cm.captured() as usize;
                            if cp < 6 && cc < 6 {
                                let h = &mut info.cap_history[cp][ct][cc];
                                *h -= bonus - *h * bonus.abs() / 16384;
                            }
                        }
                    }
                    break;
                }
            }
        }

        // Track moves that didn't cause a cutoff
        if is_quiet {
            quiets_searched.push(mv);
        } else if mv.is_capture() {
            captures_searched.push(mv);
        }

        moves_searched += 1;
    }

    // Mate/stalemate detection: no legal move found
    if best_score == -INFINITY {
        if in_check {
            return -MATE_SCORE + info.ply as i32;
        } else {
            return 0;
        }
    }

    let flag = if best_score >= beta {
        TT_FLAG_BETA
    } else if alpha != orig_alpha {
        TT_FLAG_EXACT
    } else {
        TT_FLAG_ALPHA
    };

    if !info.stopped {
        let tt_score = score_to_tt(best_score, info.ply);
        tt.store(board.hash, depth, tt_score, best_move, flag);

        // Update correction history when we have a reliable score
        if !in_check && best_score.abs() < MATE_SCORE - 100 && static_eval != -INFINITY {
            let diff = best_score - static_eval;
            info.correction.update(pawn_hash(board), board.side as usize, diff);
        }
    }

    best_score
}

/// Adjust mate scores for TT storage: convert from search-relative to position-relative
#[inline(always)]
fn score_to_tt(score: i32, ply: usize) -> i16 {
    if score > MATE_SCORE - 100 {
        (score + ply as i32) as i16
    } else if score < -MATE_SCORE + 100 {
        (score - ply as i32) as i16
    } else {
        score as i16
    }
}

/// Adjust mate scores from TT: convert from position-relative to search-relative
#[inline(always)]
fn score_from_tt(score: i16, ply: usize) -> i32 {
    let s = score as i32;
    if s > MATE_SCORE - 100 {
        s - ply as i32
    } else if s < -MATE_SCORE + 100 {
        s + ply as i32
    } else {
        s
    }
}

// Contempt: dynamic based on game phase. More negative in middlegame (avoid draws),
// neutral in endgame (draws are natural with few pieces).
#[inline(always)]
fn contempt(board: &Board) -> i32 {
    let phase = board.phase(); // 0 (endgame) to 24 (opening)
    -(phase * 15) / 24 // -15 in middlegame, 0 in endgame
}

fn quiescence(board: &mut Board, mut alpha: i32, beta: i32, info: &mut SearchInfo, tt: &TT) -> i32 {
    if info.ply >= MAX_PLY - 1 {
        return if !board.in_check() { static_eval_cp(board, &mut info.pawn_table) } else { 0 };
    }

    info.nodes += 1;
    if info.ply > info.seldepth {
        info.seldepth = info.ply;
    }
    info.check_time();
    if info.stopped {
        return 0;
    }

    let in_check = board.in_check();

    // When in check, we must search all evasions (not just captures)
    if in_check {
        let mut moves = Vec::with_capacity(256);
        generate_pseudo_legal(board, &mut moves);
        let us_check = board.side;

        // Score evasions: captures get MVV-LVA + 10000, promotions 9000, quiets 0
        let mut scores: Vec<i32> = moves.iter().map(|m| {
            if m.is_capture() {
                score_capture(*m, board) + 10000
            } else if m.is_promotion() {
                9000
            } else {
                0
            }
        }).collect();

        let mut best_score = -INFINITY;
        for i in 0..moves.len() {
            pick_move(&mut moves, &mut scores, i);
            let mv = moves[i];
            board.make_move(mv);
            if board.is_square_attacked(board.king_sq[us_check as usize], board.side) {
                board.unmake_move();
                continue;
            }
            info.ply += 1;
            let score = -quiescence(board, -beta, -alpha, info, tt);
            info.ply -= 1;
            board.unmake_move();

            if info.stopped {
                return 0;
            }

            if score > best_score {
                best_score = score;
            }
            if score >= beta {
                return beta;
            }
            if score > alpha {
                alpha = score;
            }
        }
        if best_score == -INFINITY {
            return -MATE_SCORE + info.ply as i32;
        }
        return best_score;
    }

    // TT probe in quiescence
    let mut tt_move_qs = Move::NONE;
    let mut tt_score_qs = 0i16;
    let mut tt_flag_qs = TT_FLAG_ALPHA;
    let mut tt_hit = false;
    if let Some((can_cut, score, best_mv, _depth, flag)) = tt.probe_full(board.hash, 0, alpha, beta) {
        tt_move_qs = best_mv;
        tt_score_qs = score;
        tt_flag_qs = flag;
        tt_hit = true;
        if can_cut {
            return score_from_tt(score, info.ply);
        }
    }

    let static_eval = static_eval_cp(board, &mut info.pawn_table);

    // Use TT score to correct stand_pat (similar to main search eval correction)
    let stand_pat = if tt_hit {
        let ts = score_from_tt(tt_score_qs, info.ply);
        match tt_flag_qs {
            TT_FLAG_BETA if ts > static_eval => ts,
            TT_FLAG_ALPHA if ts < static_eval => ts,
            TT_FLAG_EXACT => ts,
            _ => static_eval,
        }
    } else {
        static_eval
    };

    if stand_pat >= beta {
        return beta;
    }

    let orig_alpha = alpha;
    if stand_pat > alpha {
        alpha = stand_pat;
    }

    let mut captures = Vec::with_capacity(64);
    generate_pseudo_captures(board, &mut captures);
    let mut scores: Vec<i32> = captures.iter().map(|m| score_capture(*m, board)).collect();
    let mut best_move = Move::NONE;
    let us_qs = board.side;

    // Boost captures with capture history (differentiates same-SEE captures)
    for i in 0..captures.len() {
        let mv = captures[i];
        let p = mv.piece() as usize;
        let t = mv.to_sq() as usize;
        let c = mv.captured() as usize;
        if p < 6 && c < 6 {
            scores[i] += info.cap_history[p][t][c] / 64;
        }
    }

    // Boost TT move in capture ordering
    if tt_move_qs != Move::NONE {
        for i in 0..captures.len() {
            if captures[i] == tt_move_qs {
                scores[i] = 100_000;
                break;
            }
        }
    }

    // Delta margin: tighter in middlegame (more captures, prune harder), wider in endgame
    let delta_margin = 150 + (24 - board.phase()) * 3; // MG ~150, EG ~222

    for i in 0..captures.len() {
        pick_move(&mut captures, &mut scores, i);
        let mv = captures[i];

        // Skip bad captures (SEE < 0) in qsearch
        if scores[i] < 0 {
            break; // All remaining are also bad since we sorted
        }

        // Delta pruning
        if !mv.is_promotion() && stand_pat + piece_value(mv.captured()) + delta_margin < alpha {
            continue;
        }

        board.make_move(mv);
        if board.is_square_attacked(board.king_sq[us_qs as usize], board.side) {
            board.unmake_move();
            continue;
        }
        info.ply += 1;
        let score = -quiescence(board, -beta, -alpha, info, tt);
        info.ply -= 1;
        board.unmake_move();

        if info.stopped {
            return 0;
        }

        if score >= beta {
            // TT store: beta cutoff
            if !info.stopped {
                tt.store(board.hash, 0, score_to_tt(score, info.ply), mv, TT_FLAG_BETA);
            }
            return beta;
        }
        if score > alpha {
            alpha = score;
            best_move = mv;
        }
    }

    // TT store
    if !info.stopped {
        let flag = if alpha > orig_alpha { TT_FLAG_EXACT } else { TT_FLAG_ALPHA };
        tt.store(board.hash, 0, score_to_tt(alpha, info.ply), best_move, flag);
    }

    alpha
}

fn piece_value(piece: PieceType) -> i32 {
    match piece {
        PAWN => 100,
        KNIGHT => 320,
        BISHOP => 330,
        ROOK => 500,
        QUEEN => 900,
        _ => 0,
    }
}
