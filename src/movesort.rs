use crate::board::Board;
use crate::types::*;

// MVV-LVA scores: [victim][attacker]
// Higher = better capture to search first
const MVV_LVA: [[i32; 6]; 6] = [
    // attacker: P    N    B    R    Q    K
    [15, 14, 13, 12, 11, 10], // victim: Pawn
    [25, 24, 23, 22, 21, 20], // victim: Knight
    [35, 34, 33, 32, 31, 30], // victim: Bishop
    [45, 44, 43, 42, 41, 40], // victim: Rook
    [55, 54, 53, 52, 51, 50], // victim: Queen
    [0, 0, 0, 0, 0, 0],       // victim: King (shouldn't happen)
];

const TT_MOVE_SCORE: i32 = 10_000_000;
const PROMO_SCORE: i32 = 9_000_000;
const GOOD_CAPTURE_BASE: i32 = 2_000_000;
const KILLER_SCORE_0: i32 = 900_000;
const KILLER_SCORE_1: i32 = 800_000;
const COUNTERMOVE_SCORE: i32 = 700_000;
const BAD_CAPTURE_BASE: i32 = -1_000_000;

pub fn score_move(
    mv: Move,
    tt_move: Move,
    killers: &[Move; 2],
    countermove: Move,
    history: &[[[i32; 64]; 64]; 2],
    cap_history: &[[[i32; 6]; 64]; 6],
    side: u8,
    board: &Board,
) -> i32 {
    if mv == tt_move {
        return TT_MOVE_SCORE;
    }
    if mv.is_promotion() {
        return PROMO_SCORE + if mv.is_capture() { 100 } else { 0 };
    }
    if mv.is_capture() || mv.is_ep() {
        let see_val = board.see(mv);
        let victim = mv.captured() as usize;
        let attacker = mv.piece() as usize;
        let mvv_lva = if victim < 6 && attacker < 6 { MVV_LVA[victim][attacker] } else { 0 };
        // Add capture history to differentiate captures with same SEE
        let ch_bonus = if attacker < 6 && victim < 6 {
            cap_history[attacker][mv.to_sq() as usize][victim] / 32
        } else {
            0
        };
        if see_val >= 0 {
            return GOOD_CAPTURE_BASE + mvv_lva + ch_bonus;
        } else {
            // Stratify bad captures: barely-losing before heavily-losing
            return BAD_CAPTURE_BASE + see_val + mvv_lva + ch_bonus;
        }
    }
    if mv == killers[0] {
        return KILLER_SCORE_0;
    }
    if mv == killers[1] {
        return KILLER_SCORE_1;
    }
    if mv == countermove {
        return COUNTERMOVE_SCORE;
    }
    // History heuristic
    history[side as usize][mv.from_sq() as usize][mv.to_sq() as usize]
}

pub fn score_moves(
    moves: &[Move],
    scores: &mut Vec<i32>,
    tt_move: Move,
    killers: &[Move; 2],
    countermove: Move,
    history: &[[[i32; 64]; 64]; 2],
    cap_history: &[[[i32; 6]; 64]; 6],
    side: u8,
    board: &Board,
) {
    scores.clear();
    for mv in moves {
        scores.push(score_move(*mv, tt_move, killers, countermove, history, cap_history, side, board));
    }
}

/// Pick the best move (selection sort - one pass, swap best to position idx)
pub fn pick_move(moves: &mut [Move], scores: &mut [i32], idx: usize) {
    let mut best_idx = idx;
    let mut best_score = scores[idx];
    for i in (idx + 1)..moves.len() {
        if scores[i] > best_score {
            best_score = scores[i];
            best_idx = i;
        }
    }
    if best_idx != idx {
        moves.swap(idx, best_idx);
        scores.swap(idx, best_idx);
    }
}

/// Score captures for quiescence (MVV-LVA + SEE filter)
pub fn score_capture(mv: Move, board: &Board) -> i32 {
    if mv.is_promotion() {
        return 10_000;
    }
    let see_val = board.see(mv);
    let victim = mv.captured() as usize;
    let attacker = mv.piece() as usize;
    let mvv_lva = if victim < 6 && attacker < 6 { MVV_LVA[victim][attacker] } else { 0 };
    if see_val >= 0 {
        1_000 + mvv_lva
    } else {
        see_val // negative = bad capture, sorted last
    }
}
