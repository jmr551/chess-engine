use std::cell::RefCell;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};

use crate::board::{Board, UndoInfo};
use crate::bitboard::pop_lsb;
use crate::types::*;

const INPUT_DIM: usize = 768; // 2 colors * 6 pieces * 64 squares
const BIN_MAGIC: &[u8; 8] = b"VCNNUE1\0";

#[derive(Clone)]
pub struct NnueModel {
    pub hidden_dim: usize,
    pub scale: i32,
    pub b2: i32,
    pub w1: Vec<i16>, // [hidden][input]
    pub b1: Vec<i32>, // [hidden]
    pub w2: Vec<i16>, // [hidden]
}

impl NnueModel {
    pub fn new(hidden_dim: usize) -> Self {
        NnueModel {
            hidden_dim,
            scale: 64,
            b2: 0,
            w1: vec![0i16; hidden_dim * INPUT_DIM],
            b1: vec![0i32; hidden_dim],
            w2: vec![0i16; hidden_dim],
        }
    }

    /// Built-in baseline network (material-oriented) so NNUE can run without external file.
    pub fn baseline_material() -> Self {
        let mut m = Self::new(2);
        m.scale = 1;
        m.w2[0] = 1;
        m.w2[1] = -1;

        const PIECE_VALUE: [i16; 6] = [100, 320, 330, 500, 900, 0];

        for sq in 0..64usize {
            for (piece, val) in PIECE_VALUE.iter().enumerate() {
                let white_idx = feature_index(WHITE, piece as u8, sq as u8);
                let black_idx = feature_index(BLACK, piece as u8, sq as u8);
                m.w1[white_idx] = *val; // hidden 0 offset = 0
                m.w1[INPUT_DIM + black_idx] = *val; // hidden 1 offset
            }
        }

        m
    }

    pub fn evaluate_white_pov(&self, board: &Board) -> i32 {
        let sums = build_hidden_sums(board, self);
        forward_from_sums(self, &sums)
    }
}

#[inline(always)]
fn feature_index(color: Color, piece: PieceType, sq: Square) -> usize {
    color as usize * (6 * 64) + piece as usize * 64 + sq as usize
}

fn active_features(board: &Board) -> Vec<usize> {
    let mut feats = Vec::with_capacity(32);
    for color in 0..2usize {
        for piece in 0..6usize {
            let mut bb = board.pieces[color][piece];
            while bb != 0 {
                let sq = pop_lsb(&mut bb);
                feats.push(feature_index(color as u8, piece as u8, sq));
            }
        }
    }
    feats
}

fn build_hidden_sums(board: &Board, model: &NnueModel) -> Vec<i32> {
    let active = active_features(board);
    let mut sums = model.b1.clone();

    for (h, sum) in sums.iter_mut().enumerate() {
        let base = h * INPUT_DIM;
        for &idx in &active {
            *sum += model.w1[base + idx] as i32;
        }
    }

    sums
}

#[inline(always)]
fn forward_from_sums(model: &NnueModel, sums: &[i32]) -> i32 {
    let mut out = model.b2;
    for (h, &sum) in sums.iter().enumerate() {
        let act = sum.clamp(0, 255);
        out += act * model.w2[h] as i32;
    }
    if model.scale == 0 {
        out
    } else {
        out / model.scale
    }
}

fn apply_feature_delta(sums: &mut [i32], model: &NnueModel, removed: &[usize], added: &[usize]) {
    for (h, sum) in sums.iter_mut().enumerate() {
        let base = h * INPUT_DIM;
        let mut delta = 0i32;
        for &idx in removed {
            delta -= model.w1[base + idx] as i32;
        }
        for &idx in added {
            delta += model.w1[base + idx] as i32;
        }
        *sum += delta;
    }
}

fn feature_delta_from_undo(undo: &UndoInfo) -> (Vec<usize>, Vec<usize>) {
    let mv = undo.mv;
    if mv == Move::NULL || mv.is_none() {
        return (Vec::new(), Vec::new());
    }

    let mut removed = Vec::with_capacity(4);
    let mut added = Vec::with_capacity(4);

    let them = undo.captured_color;
    let us = them ^ 1;

    let from = mv.from_sq();
    let to = mv.to_sq();

    if mv.is_castle() {
        removed.push(feature_index(us, KING, from));
        added.push(feature_index(us, KING, to));

        let (rfrom, rto) = if to > from {
            (from + 3, from + 1)
        } else {
            (from - 4, from - 1)
        };
        removed.push(feature_index(us, ROOK, rfrom));
        added.push(feature_index(us, ROOK, rto));
    } else if mv.is_ep() {
        removed.push(feature_index(us, PAWN, from));
        added.push(feature_index(us, PAWN, to));
        let cap_sq = if us == WHITE { to - 8 } else { to + 8 };
        removed.push(feature_index(them, PAWN, cap_sq));
    } else if mv.is_promotion() {
        removed.push(feature_index(us, PAWN, from));
        added.push(feature_index(us, mv.promo_piece(), to));
        if undo.captured_piece != NO_PIECE {
            removed.push(feature_index(them, undo.captured_piece, to));
        }
    } else {
        removed.push(feature_index(us, mv.piece(), from));
        added.push(feature_index(us, mv.piece(), to));
        if undo.captured_piece != NO_PIECE {
            removed.push(feature_index(them, undo.captured_piece, to));
        }
    }

    (removed, added)
}

#[derive(Clone)]
struct IncrementalStack {
    model_version: u64,
    root_history_len: usize,
    hidden_dim: usize,
    sums_stack: Vec<Vec<i32>>, // depth 0..N (relative to root_history_len)
    hash_stack: Vec<u64>,      // hash at each relative depth
}

impl IncrementalStack {
    fn rebuild_at(board: &Board, model: &NnueModel, model_version: u64) -> Self {
        Self {
            model_version,
            root_history_len: board.history.len(),
            hidden_dim: model.hidden_dim,
            sums_stack: vec![build_hidden_sums(board, model)],
            hash_stack: vec![board.hash],
        }
    }
}

#[inline(always)]
fn child_hash_for_abs_history_index(board: &Board, abs_idx: usize) -> u64 {
    if abs_idx + 1 < board.history.len() {
        board.history[abs_idx + 1].hash
    } else {
        board.hash
    }
}

fn align_stack_to_board(stack: &mut IncrementalStack, board: &Board, model: &NnueModel) -> bool {
    if board.history.len() < stack.root_history_len {
        return false;
    }

    let target_depth = board.history.len() - stack.root_history_len;

    while stack.sums_stack.len() > target_depth + 1 {
        stack.sums_stack.pop();
        stack.hash_stack.pop();
    }

    while stack.sums_stack.len() < target_depth + 1 {
        let parent_depth = stack.sums_stack.len() - 1;
        let abs_idx = stack.root_history_len + parent_depth;

        if abs_idx >= board.history.len() {
            return false;
        }
        if stack.hash_stack[parent_depth] != board.history[abs_idx].hash {
            return false;
        }

        let undo = &board.history[abs_idx];
        let (removed, added) = feature_delta_from_undo(undo);

        let mut child = stack.sums_stack[parent_depth].clone();
        apply_feature_delta(&mut child, model, &removed, &added);

        stack.sums_stack.push(child);
        stack
            .hash_stack
            .push(child_hash_for_abs_history_index(board, abs_idx));
    }

    if stack.hash_stack[target_depth] != board.hash {
        if target_depth == 0 {
            return false;
        }
        let abs_idx = stack.root_history_len + target_depth - 1;
        if abs_idx >= board.history.len() {
            return false;
        }
        if stack.hash_stack[target_depth - 1] != board.history[abs_idx].hash {
            return false;
        }

        let undo = &board.history[abs_idx];
        let (removed, added) = feature_delta_from_undo(undo);
        let mut child = stack.sums_stack[target_depth - 1].clone();
        apply_feature_delta(&mut child, model, &removed, &added);

        stack.sums_stack[target_depth] = child;
        stack.hash_stack[target_depth] = board.hash;
    }

    true
}

thread_local! {
    static TLS_STACK: RefCell<Option<IncrementalStack>> = const { RefCell::new(None) };
}

static MODEL_VERSION: AtomicU64 = AtomicU64::new(1);

fn evaluate_white_pov_incremental(board: &Board, model: &NnueModel, model_version: u64) -> i32 {
    TLS_STACK.with(|tls| {
        let mut slot = tls.borrow_mut();

        let needs_rebuild = match slot.as_ref() {
            None => true,
            Some(stack) => {
                stack.model_version != model_version
                    || stack.hidden_dim != model.hidden_dim
                    || board.history.len() < stack.root_history_len
            }
        };

        if needs_rebuild {
            *slot = Some(IncrementalStack::rebuild_at(board, model, model_version));
        }

        let aligned = {
            let stack = slot.as_mut().unwrap();
            align_stack_to_board(stack, board, model)
        };

        if !aligned {
            *slot = Some(IncrementalStack::rebuild_at(board, model, model_version));
        }

        let stack = slot.as_ref().unwrap();
        let depth = board.history.len() - stack.root_history_len;
        forward_from_sums(model, &stack.sums_stack[depth])
    })
}

fn read_u32_le(data: &[u8], offset: &mut usize) -> Result<u32, String> {
    if *offset + 4 > data.len() {
        return Err("Unexpected EOF reading u32".to_string());
    }
    let mut b = [0u8; 4];
    b.copy_from_slice(&data[*offset..*offset + 4]);
    *offset += 4;
    Ok(u32::from_le_bytes(b))
}

fn read_i32_le(data: &[u8], offset: &mut usize) -> Result<i32, String> {
    if *offset + 4 > data.len() {
        return Err("Unexpected EOF reading i32".to_string());
    }
    let mut b = [0u8; 4];
    b.copy_from_slice(&data[*offset..*offset + 4]);
    *offset += 4;
    Ok(i32::from_le_bytes(b))
}

fn read_i16_le(data: &[u8], offset: &mut usize) -> Result<i16, String> {
    if *offset + 2 > data.len() {
        return Err("Unexpected EOF reading i16".to_string());
    }
    let mut b = [0u8; 2];
    b.copy_from_slice(&data[*offset..*offset + 2]);
    *offset += 2;
    Ok(i16::from_le_bytes(b))
}

fn parse_binary_model(data: &[u8]) -> Result<NnueModel, String> {
    if data.len() < BIN_MAGIC.len() + 12 {
        return Err("Binary model too small".to_string());
    }
    if &data[..BIN_MAGIC.len()] != BIN_MAGIC {
        return Err("Binary model magic mismatch".to_string());
    }

    let mut off = BIN_MAGIC.len();
    let hidden = read_u32_le(data, &mut off)? as usize;
    let scale = read_i32_le(data, &mut off)?;
    let b2 = read_i32_le(data, &mut off)?;

    if hidden == 0 || hidden > 4096 {
        return Err(format!("Invalid hidden size: {}", hidden));
    }
    if scale == 0 {
        return Err("Scale must be non-zero".to_string());
    }

    let mut model = NnueModel::new(hidden);
    model.scale = scale;
    model.b2 = b2;

    for h in 0..hidden {
        let base = h * INPUT_DIM;
        for i in 0..INPUT_DIM {
            model.w1[base + i] = read_i16_le(data, &mut off)?;
        }
    }
    for h in 0..hidden {
        model.b1[h] = read_i32_le(data, &mut off)?;
    }
    for h in 0..hidden {
        model.w2[h] = read_i16_le(data, &mut off)?;
    }

    if off != data.len() {
        return Err(format!(
            "Unexpected trailing bytes in binary model: {}",
            data.len() - off
        ));
    }

    Ok(model)
}

#[derive(Clone)]
struct NnueState {
    enabled: bool,
    model: NnueModel,
    eval_file: Option<String>,
    blend_percent: u8,
}

impl Default for NnueState {
    fn default() -> Self {
        Self {
            enabled: false,
            model: NnueModel::baseline_material(),
            eval_file: None,
            blend_percent: 20,
        }
    }
}

static STATE: OnceLock<RwLock<NnueState>> = OnceLock::new();

fn state() -> &'static RwLock<NnueState> {
    STATE.get_or_init(|| RwLock::new(NnueState::default()))
}

pub fn init_nnue() {
    let _ = state();
}

pub fn is_enabled() -> bool {
    state().read().unwrap().enabled
}

pub fn set_enabled(enabled: bool) {
    state().write().unwrap().enabled = enabled;
}

pub fn reset_thread_cache() {
    TLS_STACK.with(|tls| {
        *tls.borrow_mut() = None;
    });
}

pub fn eval_file() -> Option<String> {
    state().read().unwrap().eval_file.clone()
}

pub fn blend_percent() -> i32 {
    state().read().unwrap().blend_percent as i32
}

pub fn set_blend_percent(percent: usize) {
    let clamped = percent.min(100) as u8;
    state().write().unwrap().blend_percent = clamped;
}

/// Load a very simple text model format:
/// `hidden scale b2` then `hidden*768` w1 entries, then `hidden` b1 entries, then `hidden` w2 entries.
pub fn load_eval_file(path: &str) -> Result<(), String> {
    let data = fs::read(path).map_err(|e| format!("Cannot read NNUE file '{}': {}", path, e))?;

    let model = match parse_binary_model(&data) {
        Ok(m) => m,
        Err(_) => {
            let text = std::str::from_utf8(&data)
                .map_err(|e| format!("NNUE text decode error '{}': {}", path, e))?;
            let nums: Vec<i32> = text
                .split_whitespace()
                .filter_map(|x| x.parse::<i32>().ok())
                .collect();

            if nums.len() < 3 {
                return Err("NNUE file is too small".to_string());
            }

            let hidden = nums[0] as usize;
            let scale = nums[1];
            let b2 = nums[2];

            if hidden == 0 {
                return Err("NNUE hidden dimension must be > 0".to_string());
            }
            if scale == 0 {
                return Err("NNUE scale must be non-zero".to_string());
            }

            let need = 3 + hidden * INPUT_DIM + hidden + hidden;
            if nums.len() < need {
                return Err(format!(
                    "NNUE file missing values: need {}, got {}",
                    need,
                    nums.len()
                ));
            }
            if nums.len() > need {
                return Err(format!(
                    "NNUE file has trailing values: expected {}, got {}",
                    need,
                    nums.len()
                ));
            }

            let mut p = 3usize;
            let mut m = NnueModel::new(hidden);
            m.scale = scale;
            m.b2 = b2;

            for h in 0..hidden {
                let base = h * INPUT_DIM;
                for i in 0..INPUT_DIM {
                    m.w1[base + i] = nums[p] as i16;
                    p += 1;
                }
            }

            for h in 0..hidden {
                m.b1[h] = nums[p];
                p += 1;
            }

            for h in 0..hidden {
                m.w2[h] = nums[p] as i16;
                p += 1;
            }

            m
        }
    };

    let mut st = state().write().unwrap();
    st.model = model;
    st.eval_file = Some(path.to_string());
    MODEL_VERSION.fetch_add(1, Ordering::Relaxed);

    Ok(())
}

/// Returns score from side-to-move perspective in centipawns.
pub fn evaluate(board: &Board) -> i32 {
    let st = state().read().unwrap();
    let model_version = MODEL_VERSION.load(Ordering::Relaxed);
    let white_pov = evaluate_white_pov_incremental(board, &st.model, model_version);
    if board.side == WHITE {
        white_pov
    } else {
        -white_pov
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitboard::init_tables;
    use crate::board::{Board, init_zobrist};
    use crate::movegen::generate_legal_moves;

    fn init_all() {
        crate::magic::init_magics();
        init_tables();
        init_zobrist();
    }

    #[test]
    fn incremental_matches_full_along_line() {
        init_all();

        let model = NnueModel::baseline_material();
        let mut board = Board::startpos();
        reset_thread_cache();

        for ply in 0..24usize {
            let full = model.evaluate_white_pov(&board);
            let inc = evaluate_white_pov_incremental(&board, &model, 1);
            assert_eq!(full, inc, "forward mismatch at ply {}", ply);

            let moves = generate_legal_moves(&mut board);
            if moves.is_empty() {
                break;
            }
            let mv = moves[(ply * 7) % moves.len()];
            board.make_move(mv);
        }

        while !board.history.is_empty() {
            let full = model.evaluate_white_pov(&board);
            let inc = evaluate_white_pov_incremental(&board, &model, 1);
            assert_eq!(full, inc, "mismatch while unmaking");
            board.unmake_move();
        }

        let full = model.evaluate_white_pov(&board);
        let inc = evaluate_white_pov_incremental(&board, &model, 1);
        assert_eq!(full, inc, "mismatch at root after unmake");
    }

    #[test]
    fn parse_binary_model_roundtrip_like() {
        let model = NnueModel::baseline_material();
        let mut bytes = Vec::new();
        bytes.extend_from_slice(BIN_MAGIC);
        bytes.extend_from_slice(&(model.hidden_dim as u32).to_le_bytes());
        bytes.extend_from_slice(&model.scale.to_le_bytes());
        bytes.extend_from_slice(&model.b2.to_le_bytes());
        for w in &model.w1 {
            bytes.extend_from_slice(&w.to_le_bytes());
        }
        for b in &model.b1 {
            bytes.extend_from_slice(&b.to_le_bytes());
        }
        for w in &model.w2 {
            bytes.extend_from_slice(&w.to_le_bytes());
        }

        let parsed = parse_binary_model(&bytes).expect("binary model should parse");
        assert_eq!(parsed.hidden_dim, model.hidden_dim);
        assert_eq!(parsed.scale, model.scale);
        assert_eq!(parsed.b2, model.b2);
        assert_eq!(parsed.w1, model.w1);
        assert_eq!(parsed.b1, model.b1);
        assert_eq!(parsed.w2, model.w2);
    }
}
