use std::sync::OnceLock;

/// Flat parameter count used by tuner (`to_vec` order).
pub const NUM_PARAMS: usize = 924;

/// All tunable evaluation parameters as `f64`.
#[derive(Clone)]
pub struct EvalParams {
    // Piece values (P,N,B,R,Q). King remains fixed at 0 in eval.
    pub mg_value: [f64; 5],
    pub eg_value: [f64; 5],

    // Piece-square tables [piece][square], piece order P,N,B,R,Q,K.
    pub mg_pst: [[f64; 64]; 6],
    pub eg_pst: [[f64; 64]; 6],

    pub passed_pawn_mg: [f64; 8],
    pub passed_pawn_eg: [f64; 8],
    pub free_passer_mg: [f64; 8],
    pub free_passer_eg: [f64; 8],

    pub blocked_passer_mg: f64,
    pub blocked_passer_eg: f64,

    pub doubled_pawn_mg: f64,
    pub doubled_pawn_eg: f64,
    pub isolated_pawn_mg: f64,
    pub isolated_pawn_eg: f64,
    pub backward_pawn_mg: f64,
    pub backward_pawn_eg: f64,
    pub connected_pawn_mg: f64,
    pub connected_pawn_eg: f64,

    pub pawn_advance_eg: [f64; 8],
    pub passed_safe_advance_eg: [f64; 8],
    pub unstoppable_passer_eg: f64,

    pub bishop_pair_mg: f64,
    pub bishop_pair_eg: f64,

    pub rook_open_file_mg: f64,
    pub rook_open_file_eg: f64,
    pub rook_semi_open_file_mg: f64,
    pub rook_semi_open_file_eg: f64,
    pub rook_on_7th_mg: f64,
    pub rook_on_7th_eg: f64,
    pub rook_cutoff_king_eg: f64,
    pub connected_rooks_mg: f64,
    pub connected_rooks_eg: f64,
    pub rook_behind_passer_mg: f64,
    pub rook_behind_passer_eg: f64,

    pub king_attack_weight: [f64; 6],
    pub safe_check_bonus: [f64; 6],

    pub knight_mobility_mg: f64,
    pub knight_mobility_eg: f64,
    pub bishop_mobility_mg: f64,
    pub bishop_mobility_eg: f64,
    pub rook_mobility_mg: f64,
    pub rook_mobility_eg: f64,
    pub queen_mobility_mg: f64,
    pub queen_mobility_eg: f64,

    pub king_open_file_mg: f64,
    pub king_semi_open_file_mg: f64,

    pub bad_bishop_pawn_mg: f64,
    pub bad_bishop_pawn_eg: f64,

    pub space_bonus_mg: f64,
    pub king_pawn_proximity_eg: f64,

    pub pawn_shield_mg: f64,
    pub shield_gap_king_file_mg: f64,
    pub shield_gap_adj_file_mg: f64,

    pub tempo_mg: f64,
    pub tempo_eg: f64,

    pub knight_outpost_mg: f64,
    pub knight_outpost_eg: f64,
    pub bishop_outpost_mg: f64,
    pub bishop_outpost_eg: f64,

    pub bishop_long_diag_mg: f64,
    pub bishop_long_diag_eg: f64,

    pub hanging_piece_mg: f64,
    pub hanging_piece_eg: f64,

    pub king_center_eg: f64,

    pub knight_tropism_mg: f64,
    pub bishop_tropism_mg: f64,
    pub rook_tropism_mg: f64,
    pub queen_tropism_mg: f64,
    pub queen_tropism_eg: f64,

    pub threat_by_pawn_mg: f64,
    pub threat_by_pawn_eg: f64,
    pub threat_by_minor_mg: f64,
    pub threat_by_minor_eg: f64,
    pub threat_by_rook_mg: f64,
    pub threat_by_rook_eg: f64,

    pub weak_square_mg: f64,
    pub weak_square_eg: f64,

    pub pawn_storm_mg: [f64; 8],
    pub enemy_storm_mg: [f64; 8],

    pub fianchetto_mg: f64,
    pub fianchetto_eg: f64,

    pub connectivity_mg: f64,
    pub connectivity_eg: f64,

    pub minor_pawn_adj: f64,
}

static DEFAULT_PARAMS: OnceLock<EvalParams> = OnceLock::new();

impl Default for EvalParams {
    fn default() -> Self {
        DEFAULT_PARAMS.get_or_init(load_defaults_from_eval_rs).clone()
    }
}

fn load_defaults_from_eval_rs() -> EvalParams {
    let src = include_str!("eval.rs");

    let mg_value_all: [f64; 6] = parse_const_array(src, "MG_VALUE");
    let eg_value_all: [f64; 6] = parse_const_array(src, "EG_VALUE");

    let mg_value = [
        mg_value_all[0],
        mg_value_all[1],
        mg_value_all[2],
        mg_value_all[3],
        mg_value_all[4],
    ];
    let eg_value = [
        eg_value_all[0],
        eg_value_all[1],
        eg_value_all[2],
        eg_value_all[3],
        eg_value_all[4],
    ];

    let mg_pst = [
        parse_const_array(src, "MG_PAWN_TABLE"),
        parse_const_array(src, "MG_KNIGHT_TABLE"),
        parse_const_array(src, "MG_BISHOP_TABLE"),
        parse_const_array(src, "MG_ROOK_TABLE"),
        parse_const_array(src, "MG_QUEEN_TABLE"),
        parse_const_array(src, "MG_KING_TABLE"),
    ];

    let eg_pst = [
        parse_const_array(src, "EG_PAWN_TABLE"),
        parse_const_array(src, "EG_KNIGHT_TABLE"),
        parse_const_array(src, "EG_BISHOP_TABLE"),
        parse_const_array(src, "EG_ROOK_TABLE"),
        parse_const_array(src, "EG_QUEEN_TABLE"),
        parse_const_array(src, "EG_KING_TABLE"),
    ];

    EvalParams {
        mg_value,
        eg_value,
        mg_pst,
        eg_pst,
        passed_pawn_mg: parse_const_array(src, "PASSED_PAWN_MG"),
        passed_pawn_eg: parse_const_array(src, "PASSED_PAWN_EG"),
        free_passer_mg: parse_const_array(src, "FREE_PASSER_MG"),
        free_passer_eg: parse_const_array(src, "FREE_PASSER_EG"),
        blocked_passer_mg: parse_const_scalar(src, "BLOCKED_PASSER_MG"),
        blocked_passer_eg: parse_const_scalar(src, "BLOCKED_PASSER_EG"),
        doubled_pawn_mg: parse_const_scalar(src, "DOUBLED_PAWN_MG"),
        doubled_pawn_eg: parse_const_scalar(src, "DOUBLED_PAWN_EG"),
        isolated_pawn_mg: parse_const_scalar(src, "ISOLATED_PAWN_MG"),
        isolated_pawn_eg: parse_const_scalar(src, "ISOLATED_PAWN_EG"),
        backward_pawn_mg: parse_const_scalar(src, "BACKWARD_PAWN_MG"),
        backward_pawn_eg: parse_const_scalar(src, "BACKWARD_PAWN_EG"),
        connected_pawn_mg: parse_const_scalar(src, "CONNECTED_PAWN_MG"),
        connected_pawn_eg: parse_const_scalar(src, "CONNECTED_PAWN_EG"),
        pawn_advance_eg: parse_const_array(src, "PAWN_ADVANCE_EG"),
        // Inline in eval.rs, extracted as tunable params for tuner path.
        passed_safe_advance_eg: [0.0, 0.0, 5.0, 8.0, 15.0, 25.0, 40.0, 0.0],
        unstoppable_passer_eg: 150.0,
        bishop_pair_mg: parse_const_scalar(src, "BISHOP_PAIR_MG"),
        bishop_pair_eg: parse_const_scalar(src, "BISHOP_PAIR_EG"),
        rook_open_file_mg: parse_const_scalar(src, "ROOK_OPEN_FILE_MG"),
        rook_open_file_eg: parse_const_scalar(src, "ROOK_OPEN_FILE_EG"),
        rook_semi_open_file_mg: parse_const_scalar(src, "ROOK_SEMI_OPEN_FILE_MG"),
        rook_semi_open_file_eg: parse_const_scalar(src, "ROOK_SEMI_OPEN_FILE_EG"),
        rook_on_7th_mg: parse_const_scalar(src, "ROOK_ON_7TH_MG"),
        rook_on_7th_eg: parse_const_scalar(src, "ROOK_ON_7TH_EG"),
        rook_cutoff_king_eg: parse_const_scalar(src, "ROOK_CUTOFF_KING_EG"),
        connected_rooks_mg: parse_const_scalar(src, "CONNECTED_ROOKS_MG"),
        connected_rooks_eg: parse_const_scalar(src, "CONNECTED_ROOKS_EG"),
        rook_behind_passer_mg: parse_const_scalar(src, "ROOK_BEHIND_PASSER_MG"),
        rook_behind_passer_eg: parse_const_scalar(src, "ROOK_BEHIND_PASSER_EG"),
        king_attack_weight: parse_const_array(src, "KING_ATTACK_WEIGHT"),
        safe_check_bonus: parse_const_array(src, "SAFE_CHECK_BONUS"),
        knight_mobility_mg: parse_const_scalar(src, "KNIGHT_MOBILITY_MG"),
        knight_mobility_eg: parse_const_scalar(src, "KNIGHT_MOBILITY_EG"),
        bishop_mobility_mg: parse_const_scalar(src, "BISHOP_MOBILITY_MG"),
        bishop_mobility_eg: parse_const_scalar(src, "BISHOP_MOBILITY_EG"),
        rook_mobility_mg: parse_const_scalar(src, "ROOK_MOBILITY_MG"),
        rook_mobility_eg: parse_const_scalar(src, "ROOK_MOBILITY_EG"),
        queen_mobility_mg: parse_const_scalar(src, "QUEEN_MOBILITY_MG"),
        queen_mobility_eg: parse_const_scalar(src, "QUEEN_MOBILITY_EG"),
        king_open_file_mg: parse_const_scalar(src, "KING_OPEN_FILE_MG"),
        king_semi_open_file_mg: parse_const_scalar(src, "KING_SEMI_OPEN_FILE_MG"),
        bad_bishop_pawn_mg: parse_const_scalar(src, "BAD_BISHOP_PAWN_MG"),
        bad_bishop_pawn_eg: parse_const_scalar(src, "BAD_BISHOP_PAWN_EG"),
        space_bonus_mg: parse_const_scalar(src, "SPACE_BONUS_MG"),
        king_pawn_proximity_eg: parse_const_scalar(src, "KING_PAWN_PROXIMITY_EG"),
        pawn_shield_mg: parse_const_scalar(src, "PAWN_SHIELD_MG"),
        shield_gap_king_file_mg: -20.0,
        shield_gap_adj_file_mg: -10.0,
        tempo_mg: parse_const_scalar(src, "TEMPO_MG"),
        tempo_eg: parse_const_scalar(src, "TEMPO_EG"),
        knight_outpost_mg: parse_const_scalar(src, "KNIGHT_OUTPOST_MG"),
        knight_outpost_eg: parse_const_scalar(src, "KNIGHT_OUTPOST_EG"),
        bishop_outpost_mg: parse_const_scalar(src, "BISHOP_OUTPOST_MG"),
        bishop_outpost_eg: parse_const_scalar(src, "BISHOP_OUTPOST_EG"),
        bishop_long_diag_mg: parse_const_scalar(src, "BISHOP_LONG_DIAG_MG"),
        bishop_long_diag_eg: parse_const_scalar(src, "BISHOP_LONG_DIAG_EG"),
        hanging_piece_mg: parse_const_scalar(src, "HANGING_PIECE_MG"),
        hanging_piece_eg: parse_const_scalar(src, "HANGING_PIECE_EG"),
        king_center_eg: parse_const_scalar(src, "KING_CENTER_EG"),
        knight_tropism_mg: parse_const_scalar(src, "KNIGHT_TROPISM_MG"),
        bishop_tropism_mg: parse_const_scalar(src, "BISHOP_TROPISM_MG"),
        rook_tropism_mg: parse_const_scalar(src, "ROOK_TROPISM_MG"),
        queen_tropism_mg: parse_const_scalar(src, "QUEEN_TROPISM_MG"),
        queen_tropism_eg: parse_const_scalar(src, "QUEEN_TROPISM_EG"),
        threat_by_pawn_mg: parse_const_scalar(src, "THREAT_BY_PAWN_MG"),
        threat_by_pawn_eg: parse_const_scalar(src, "THREAT_BY_PAWN_EG"),
        threat_by_minor_mg: parse_const_scalar(src, "THREAT_BY_MINOR_MG"),
        threat_by_minor_eg: parse_const_scalar(src, "THREAT_BY_MINOR_EG"),
        threat_by_rook_mg: parse_const_scalar(src, "THREAT_BY_ROOK_MG"),
        threat_by_rook_eg: parse_const_scalar(src, "THREAT_BY_ROOK_EG"),
        weak_square_mg: parse_const_scalar(src, "WEAK_SQUARE_MG"),
        weak_square_eg: parse_const_scalar(src, "WEAK_SQUARE_EG"),
        pawn_storm_mg: parse_const_array(src, "PAWN_STORM_MG"),
        enemy_storm_mg: parse_const_array(src, "ENEMY_STORM_MG"),
        fianchetto_mg: 15.0,
        fianchetto_eg: 5.0,
        connectivity_mg: 3.0,
        connectivity_eg: 2.0,
        minor_pawn_adj: 3.0,
    }
}

fn extract_const_expr<'a>(src: &'a str, name: &str) -> &'a str {
    let marker = format!("const {}:", name);
    let start = src
        .find(&marker)
        .unwrap_or_else(|| panic!("Missing const {} in eval.rs", name));

    let after_marker = &src[start..];
    let eq_rel = after_marker
        .find('=')
        .unwrap_or_else(|| panic!("Missing '=' for const {}", name));
    let mut i = start + eq_rel + 1;
    let bytes = src.as_bytes();

    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }

    let mut depth = 0i32;
    let mut j = i;
    while j < bytes.len() {
        match bytes[j] as char {
            '[' => depth += 1,
            ']' => depth -= 1,
            ';' if depth == 0 => break,
            _ => {}
        }
        j += 1;
    }

    src[i..j].trim()
}

fn parse_numbers(expr: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut token = String::new();

    for ch in expr.chars() {
        if ch.is_ascii_digit() || ch == '-' || ch == '+' {
            token.push(ch);
        } else if !token.is_empty() {
            if token != "-" && token != "+" {
                out.push(
                    token
                        .parse::<f64>()
                        .unwrap_or_else(|_| panic!("Bad numeric token '{}' in expr {}", token, expr)),
                );
            }
            token.clear();
        }
    }

    if !token.is_empty() && token != "-" && token != "+" {
        out.push(
            token
                .parse::<f64>()
                .unwrap_or_else(|_| panic!("Bad numeric token '{}' in expr {}", token, expr)),
        );
    }

    out
}

fn parse_const_scalar(src: &str, name: &str) -> f64 {
    let expr = extract_const_expr(src, name);
    let nums = parse_numbers(expr);
    *nums
        .first()
        .unwrap_or_else(|| panic!("No scalar value parsed for const {}", name))
}

fn parse_const_array<const N: usize>(src: &str, name: &str) -> [f64; N] {
    let expr = extract_const_expr(src, name);
    let nums = parse_numbers(expr);
    assert!(
        nums.len() == N,
        "Const {} expected {} values, got {}",
        name,
        N,
        nums.len()
    );
    nums.try_into().unwrap_or_else(|_| panic!("Failed to parse const {}", name))
}

#[inline(always)]
fn take<const N: usize>(v: &[f64], idx: &mut usize) -> [f64; N] {
    let start = *idx;
    let end = start + N;
    *idx = end;
    v[start..end]
        .try_into()
        .unwrap_or_else(|_| panic!("Slice to array conversion failed for {} elements", N))
}

#[inline(always)]
fn take1(v: &[f64], idx: &mut usize) -> f64 {
    let val = v[*idx];
    *idx += 1;
    val
}

impl EvalParams {
    pub fn zeros() -> Self {
        Self::from_vec(&vec![0.0; NUM_PARAMS])
    }

    pub fn to_vec(&self) -> Vec<f64> {
        let mut v = Vec::with_capacity(NUM_PARAMS);

        v.extend_from_slice(&self.mg_value);
        v.extend_from_slice(&self.eg_value);

        for p in 0..6 {
            v.extend_from_slice(&self.mg_pst[p]);
        }
        for p in 0..6 {
            v.extend_from_slice(&self.eg_pst[p]);
        }

        v.extend_from_slice(&self.passed_pawn_mg);
        v.extend_from_slice(&self.passed_pawn_eg);
        v.extend_from_slice(&self.free_passer_mg);
        v.extend_from_slice(&self.free_passer_eg);

        v.push(self.blocked_passer_mg);
        v.push(self.blocked_passer_eg);

        v.push(self.doubled_pawn_mg);
        v.push(self.doubled_pawn_eg);
        v.push(self.isolated_pawn_mg);
        v.push(self.isolated_pawn_eg);
        v.push(self.backward_pawn_mg);
        v.push(self.backward_pawn_eg);
        v.push(self.connected_pawn_mg);
        v.push(self.connected_pawn_eg);

        v.extend_from_slice(&self.pawn_advance_eg);
        v.extend_from_slice(&self.passed_safe_advance_eg);
        v.push(self.unstoppable_passer_eg);

        v.push(self.bishop_pair_mg);
        v.push(self.bishop_pair_eg);

        v.push(self.rook_open_file_mg);
        v.push(self.rook_open_file_eg);
        v.push(self.rook_semi_open_file_mg);
        v.push(self.rook_semi_open_file_eg);
        v.push(self.rook_on_7th_mg);
        v.push(self.rook_on_7th_eg);
        v.push(self.rook_cutoff_king_eg);
        v.push(self.connected_rooks_mg);
        v.push(self.connected_rooks_eg);
        v.push(self.rook_behind_passer_mg);
        v.push(self.rook_behind_passer_eg);

        v.extend_from_slice(&self.king_attack_weight);
        v.extend_from_slice(&self.safe_check_bonus);

        v.push(self.knight_mobility_mg);
        v.push(self.knight_mobility_eg);
        v.push(self.bishop_mobility_mg);
        v.push(self.bishop_mobility_eg);
        v.push(self.rook_mobility_mg);
        v.push(self.rook_mobility_eg);
        v.push(self.queen_mobility_mg);
        v.push(self.queen_mobility_eg);

        v.push(self.king_open_file_mg);
        v.push(self.king_semi_open_file_mg);

        v.push(self.bad_bishop_pawn_mg);
        v.push(self.bad_bishop_pawn_eg);

        v.push(self.space_bonus_mg);
        v.push(self.king_pawn_proximity_eg);

        v.push(self.pawn_shield_mg);
        v.push(self.shield_gap_king_file_mg);
        v.push(self.shield_gap_adj_file_mg);

        v.push(self.tempo_mg);
        v.push(self.tempo_eg);

        v.push(self.knight_outpost_mg);
        v.push(self.knight_outpost_eg);
        v.push(self.bishop_outpost_mg);
        v.push(self.bishop_outpost_eg);

        v.push(self.bishop_long_diag_mg);
        v.push(self.bishop_long_diag_eg);

        v.push(self.hanging_piece_mg);
        v.push(self.hanging_piece_eg);

        v.push(self.king_center_eg);

        v.push(self.knight_tropism_mg);
        v.push(self.bishop_tropism_mg);
        v.push(self.rook_tropism_mg);
        v.push(self.queen_tropism_mg);
        v.push(self.queen_tropism_eg);

        v.push(self.threat_by_pawn_mg);
        v.push(self.threat_by_pawn_eg);
        v.push(self.threat_by_minor_mg);
        v.push(self.threat_by_minor_eg);
        v.push(self.threat_by_rook_mg);
        v.push(self.threat_by_rook_eg);

        v.push(self.weak_square_mg);
        v.push(self.weak_square_eg);

        v.extend_from_slice(&self.pawn_storm_mg);
        v.extend_from_slice(&self.enemy_storm_mg);

        v.push(self.fianchetto_mg);
        v.push(self.fianchetto_eg);

        v.push(self.connectivity_mg);
        v.push(self.connectivity_eg);

        v.push(self.minor_pawn_adj);

        debug_assert_eq!(v.len(), NUM_PARAMS);
        v
    }

    pub fn from_vec(v: &[f64]) -> Self {
        assert_eq!(v.len(), NUM_PARAMS, "Expected {} parameters, got {}", NUM_PARAMS, v.len());

        let mut idx = 0usize;

        let mg_value = take::<5>(v, &mut idx);
        let eg_value = take::<5>(v, &mut idx);

        let mut mg_pst = [[0.0; 64]; 6];
        for item in &mut mg_pst {
            *item = take::<64>(v, &mut idx);
        }
        let mut eg_pst = [[0.0; 64]; 6];
        for item in &mut eg_pst {
            *item = take::<64>(v, &mut idx);
        }

        let passed_pawn_mg = take::<8>(v, &mut idx);
        let passed_pawn_eg = take::<8>(v, &mut idx);
        let free_passer_mg = take::<8>(v, &mut idx);
        let free_passer_eg = take::<8>(v, &mut idx);

        let blocked_passer_mg = take1(v, &mut idx);
        let blocked_passer_eg = take1(v, &mut idx);

        let doubled_pawn_mg = take1(v, &mut idx);
        let doubled_pawn_eg = take1(v, &mut idx);
        let isolated_pawn_mg = take1(v, &mut idx);
        let isolated_pawn_eg = take1(v, &mut idx);
        let backward_pawn_mg = take1(v, &mut idx);
        let backward_pawn_eg = take1(v, &mut idx);
        let connected_pawn_mg = take1(v, &mut idx);
        let connected_pawn_eg = take1(v, &mut idx);

        let pawn_advance_eg = take::<8>(v, &mut idx);
        let passed_safe_advance_eg = take::<8>(v, &mut idx);
        let unstoppable_passer_eg = take1(v, &mut idx);

        let bishop_pair_mg = take1(v, &mut idx);
        let bishop_pair_eg = take1(v, &mut idx);

        let rook_open_file_mg = take1(v, &mut idx);
        let rook_open_file_eg = take1(v, &mut idx);
        let rook_semi_open_file_mg = take1(v, &mut idx);
        let rook_semi_open_file_eg = take1(v, &mut idx);
        let rook_on_7th_mg = take1(v, &mut idx);
        let rook_on_7th_eg = take1(v, &mut idx);
        let rook_cutoff_king_eg = take1(v, &mut idx);
        let connected_rooks_mg = take1(v, &mut idx);
        let connected_rooks_eg = take1(v, &mut idx);
        let rook_behind_passer_mg = take1(v, &mut idx);
        let rook_behind_passer_eg = take1(v, &mut idx);

        let king_attack_weight = take::<6>(v, &mut idx);
        let safe_check_bonus = take::<6>(v, &mut idx);

        let knight_mobility_mg = take1(v, &mut idx);
        let knight_mobility_eg = take1(v, &mut idx);
        let bishop_mobility_mg = take1(v, &mut idx);
        let bishop_mobility_eg = take1(v, &mut idx);
        let rook_mobility_mg = take1(v, &mut idx);
        let rook_mobility_eg = take1(v, &mut idx);
        let queen_mobility_mg = take1(v, &mut idx);
        let queen_mobility_eg = take1(v, &mut idx);

        let king_open_file_mg = take1(v, &mut idx);
        let king_semi_open_file_mg = take1(v, &mut idx);

        let bad_bishop_pawn_mg = take1(v, &mut idx);
        let bad_bishop_pawn_eg = take1(v, &mut idx);

        let space_bonus_mg = take1(v, &mut idx);
        let king_pawn_proximity_eg = take1(v, &mut idx);

        let pawn_shield_mg = take1(v, &mut idx);
        let shield_gap_king_file_mg = take1(v, &mut idx);
        let shield_gap_adj_file_mg = take1(v, &mut idx);

        let tempo_mg = take1(v, &mut idx);
        let tempo_eg = take1(v, &mut idx);

        let knight_outpost_mg = take1(v, &mut idx);
        let knight_outpost_eg = take1(v, &mut idx);
        let bishop_outpost_mg = take1(v, &mut idx);
        let bishop_outpost_eg = take1(v, &mut idx);

        let bishop_long_diag_mg = take1(v, &mut idx);
        let bishop_long_diag_eg = take1(v, &mut idx);

        let hanging_piece_mg = take1(v, &mut idx);
        let hanging_piece_eg = take1(v, &mut idx);

        let king_center_eg = take1(v, &mut idx);

        let knight_tropism_mg = take1(v, &mut idx);
        let bishop_tropism_mg = take1(v, &mut idx);
        let rook_tropism_mg = take1(v, &mut idx);
        let queen_tropism_mg = take1(v, &mut idx);
        let queen_tropism_eg = take1(v, &mut idx);

        let threat_by_pawn_mg = take1(v, &mut idx);
        let threat_by_pawn_eg = take1(v, &mut idx);
        let threat_by_minor_mg = take1(v, &mut idx);
        let threat_by_minor_eg = take1(v, &mut idx);
        let threat_by_rook_mg = take1(v, &mut idx);
        let threat_by_rook_eg = take1(v, &mut idx);

        let weak_square_mg = take1(v, &mut idx);
        let weak_square_eg = take1(v, &mut idx);

        let pawn_storm_mg = take::<8>(v, &mut idx);
        let enemy_storm_mg = take::<8>(v, &mut idx);

        let fianchetto_mg = take1(v, &mut idx);
        let fianchetto_eg = take1(v, &mut idx);

        let connectivity_mg = take1(v, &mut idx);
        let connectivity_eg = take1(v, &mut idx);

        let minor_pawn_adj = take1(v, &mut idx);

        assert_eq!(idx, NUM_PARAMS, "Internal param decoding mismatch: {} != {}", idx, NUM_PARAMS);

        Self {
            mg_value,
            eg_value,
            mg_pst,
            eg_pst,
            passed_pawn_mg,
            passed_pawn_eg,
            free_passer_mg,
            free_passer_eg,
            blocked_passer_mg,
            blocked_passer_eg,
            doubled_pawn_mg,
            doubled_pawn_eg,
            isolated_pawn_mg,
            isolated_pawn_eg,
            backward_pawn_mg,
            backward_pawn_eg,
            connected_pawn_mg,
            connected_pawn_eg,
            pawn_advance_eg,
            passed_safe_advance_eg,
            unstoppable_passer_eg,
            bishop_pair_mg,
            bishop_pair_eg,
            rook_open_file_mg,
            rook_open_file_eg,
            rook_semi_open_file_mg,
            rook_semi_open_file_eg,
            rook_on_7th_mg,
            rook_on_7th_eg,
            rook_cutoff_king_eg,
            connected_rooks_mg,
            connected_rooks_eg,
            rook_behind_passer_mg,
            rook_behind_passer_eg,
            king_attack_weight,
            safe_check_bonus,
            knight_mobility_mg,
            knight_mobility_eg,
            bishop_mobility_mg,
            bishop_mobility_eg,
            rook_mobility_mg,
            rook_mobility_eg,
            queen_mobility_mg,
            queen_mobility_eg,
            king_open_file_mg,
            king_semi_open_file_mg,
            bad_bishop_pawn_mg,
            bad_bishop_pawn_eg,
            space_bonus_mg,
            king_pawn_proximity_eg,
            pawn_shield_mg,
            shield_gap_king_file_mg,
            shield_gap_adj_file_mg,
            tempo_mg,
            tempo_eg,
            knight_outpost_mg,
            knight_outpost_eg,
            bishop_outpost_mg,
            bishop_outpost_eg,
            bishop_long_diag_mg,
            bishop_long_diag_eg,
            hanging_piece_mg,
            hanging_piece_eg,
            king_center_eg,
            knight_tropism_mg,
            bishop_tropism_mg,
            rook_tropism_mg,
            queen_tropism_mg,
            queen_tropism_eg,
            threat_by_pawn_mg,
            threat_by_pawn_eg,
            threat_by_minor_mg,
            threat_by_minor_eg,
            threat_by_rook_mg,
            threat_by_rook_eg,
            weak_square_mg,
            weak_square_eg,
            pawn_storm_mg,
            enemy_storm_mg,
            fianchetto_mg,
            fianchetto_eg,
            connectivity_mg,
            connectivity_eg,
            minor_pawn_adj,
        }
    }

    pub fn num_params(&self) -> usize {
        NUM_PARAMS
    }

    pub fn tunable_mask(&self) -> Vec<bool> {
        let mut mask = vec![true; NUM_PARAMS];

        // Offsets in to_vec order.
        let off_mg_pst = 10usize;
        let off_eg_pst = off_mg_pst + 384;
        let off_pp = off_eg_pst + 384;
        let off_fp = off_pp + 16;
        let off_pawn_adv = off_fp + 16 + 2 + 8;
        let off_safe_adv = off_pawn_adv + 8;
        let off_king_attack = 10 + 768 + 16 + 16 + 2 + 8 + 8 + 8 + 1 + 2 + 11;

        // Pawn PST rank 1 and rank 8 are structural zeros.
        for file in 0..8 {
            mask[off_mg_pst + file] = false;
            mask[off_mg_pst + 56 + file] = false;
            mask[off_eg_pst + file] = false;
            mask[off_eg_pst + 56 + file] = false;
        }

        // Passed pawn boundary ranks.
        mask[off_pp] = false;
        mask[off_pp + 7] = false;
        mask[off_pp + 8] = false;
        mask[off_pp + 15] = false;

        // Free passer fixed endpoints.
        mask[off_fp] = false;
        mask[off_fp + 1] = false;
        mask[off_fp + 7] = false;
        mask[off_fp + 8] = false;
        mask[off_fp + 9] = false;
        mask[off_fp + 15] = false;

        // Pawn advance fixed zero ranks.
        for r in [0usize, 1, 2, 3, 6, 7] {
            mask[off_pawn_adv + r] = false;
        }

        // Passed safe advance fixed endpoints.
        for r in [0usize, 1, 7] {
            mask[off_safe_adv + r] = false;
        }

        // King attack / safe check P and K are fixed zeros.
        mask[off_king_attack] = false;
        mask[off_king_attack + 5] = false;
        let off_safe_check = off_king_attack + 6;
        mask[off_safe_check] = false;
        mask[off_safe_check + 5] = false;

        // Pawn storm fixed endpoints.
        let off_pawn_storm = 903usize;
        let off_enemy_storm = off_pawn_storm + 8;
        for r in [0usize, 1, 2, 7] {
            mask[off_pawn_storm + r] = false;
            mask[off_enemy_storm + r] = false;
        }

        mask
    }

    pub fn emit_rust_code(&self) -> String {
        let mut s = String::new();
        s.push_str("// === Auto-generated by Texel tuner ===\n\n");

        s.push_str(&format!(
            "const MG_VALUE: [i32; 6] = [{}, {}, {}, {}, {}, 0];\n",
            self.mg_value[0] as i32,
            self.mg_value[1] as i32,
            self.mg_value[2] as i32,
            self.mg_value[3] as i32,
            self.mg_value[4] as i32
        ));
        s.push_str(&format!(
            "const EG_VALUE: [i32; 6] = [{}, {}, {}, {}, {}, 0];\n\n",
            self.eg_value[0] as i32,
            self.eg_value[1] as i32,
            self.eg_value[2] as i32,
            self.eg_value[3] as i32,
            self.eg_value[4] as i32
        ));

        let mg_names = [
            "MG_PAWN_TABLE",
            "MG_KNIGHT_TABLE",
            "MG_BISHOP_TABLE",
            "MG_ROOK_TABLE",
            "MG_QUEEN_TABLE",
            "MG_KING_TABLE",
        ];
        let eg_names = [
            "EG_PAWN_TABLE",
            "EG_KNIGHT_TABLE",
            "EG_BISHOP_TABLE",
            "EG_ROOK_TABLE",
            "EG_QUEEN_TABLE",
            "EG_KING_TABLE",
        ];

        for (p, name) in mg_names.iter().enumerate() {
            s.push_str(&format!("const {}: [i32; 64] = [\n", name));
            for rank in 0..8 {
                s.push_str("    ");
                for file in 0..8 {
                    let sq = rank * 8 + file;
                    s.push_str(&format!("{:4}", self.mg_pst[p][sq] as i32));
                    if file < 7 {
                        s.push_str(", ");
                    } else {
                        s.push(',');
                    }
                }
                s.push('\n');
            }
            s.push_str("];\n\n");
        }

        for (p, name) in eg_names.iter().enumerate() {
            s.push_str(&format!("const {}: [i32; 64] = [\n", name));
            for rank in 0..8 {
                s.push_str("    ");
                for file in 0..8 {
                    let sq = rank * 8 + file;
                    s.push_str(&format!("{:4}", self.eg_pst[p][sq] as i32));
                    if file < 7 {
                        s.push_str(", ");
                    } else {
                        s.push(',');
                    }
                }
                s.push('\n');
            }
            s.push_str("];\n\n");
        }

        fn fmt_arr8(name: &str, arr: &[f64; 8]) -> String {
            format!(
                "const {}: [i32; 8] = [{}, {}, {}, {}, {}, {}, {}, {}];\n",
                name,
                arr[0] as i32,
                arr[1] as i32,
                arr[2] as i32,
                arr[3] as i32,
                arr[4] as i32,
                arr[5] as i32,
                arr[6] as i32,
                arr[7] as i32
            )
        }

        s.push_str(&fmt_arr8("PASSED_PAWN_MG", &self.passed_pawn_mg));
        s.push_str(&fmt_arr8("PASSED_PAWN_EG", &self.passed_pawn_eg));
        s.push_str(&fmt_arr8("FREE_PASSER_MG", &self.free_passer_mg));
        s.push_str(&fmt_arr8("FREE_PASSER_EG", &self.free_passer_eg));
        s.push_str(&format!("const BLOCKED_PASSER_MG: i32 = {};\n", self.blocked_passer_mg as i32));
        s.push_str(&format!("const BLOCKED_PASSER_EG: i32 = {};\n\n", self.blocked_passer_eg as i32));

        s.push_str(&format!("const DOUBLED_PAWN_MG: i32 = {};\n", self.doubled_pawn_mg as i32));
        s.push_str(&format!("const DOUBLED_PAWN_EG: i32 = {};\n", self.doubled_pawn_eg as i32));
        s.push_str(&format!("const ISOLATED_PAWN_MG: i32 = {};\n", self.isolated_pawn_mg as i32));
        s.push_str(&format!("const ISOLATED_PAWN_EG: i32 = {};\n", self.isolated_pawn_eg as i32));
        s.push_str(&format!("const BACKWARD_PAWN_MG: i32 = {};\n", self.backward_pawn_mg as i32));
        s.push_str(&format!("const BACKWARD_PAWN_EG: i32 = {};\n", self.backward_pawn_eg as i32));
        s.push_str(&format!("const CONNECTED_PAWN_MG: i32 = {};\n", self.connected_pawn_mg as i32));
        s.push_str(&format!("const CONNECTED_PAWN_EG: i32 = {};\n\n", self.connected_pawn_eg as i32));

        s.push_str(&fmt_arr8("PAWN_ADVANCE_EG", &self.pawn_advance_eg));
        s.push_str(&fmt_arr8("PASSED_SAFE_ADVANCE_EG", &self.passed_safe_advance_eg));
        s.push_str(&format!("const UNSTOPPABLE_PASSER_EG: i32 = {};\n\n", self.unstoppable_passer_eg as i32));

        s.push_str(&format!("const BISHOP_PAIR_MG: i32 = {};\n", self.bishop_pair_mg as i32));
        s.push_str(&format!("const BISHOP_PAIR_EG: i32 = {};\n\n", self.bishop_pair_eg as i32));

        s.push_str(&format!("const ROOK_OPEN_FILE_MG: i32 = {};\n", self.rook_open_file_mg as i32));
        s.push_str(&format!("const ROOK_OPEN_FILE_EG: i32 = {};\n", self.rook_open_file_eg as i32));
        s.push_str(&format!("const ROOK_SEMI_OPEN_FILE_MG: i32 = {};\n", self.rook_semi_open_file_mg as i32));
        s.push_str(&format!("const ROOK_SEMI_OPEN_FILE_EG: i32 = {};\n", self.rook_semi_open_file_eg as i32));
        s.push_str(&format!("const ROOK_ON_7TH_MG: i32 = {};\n", self.rook_on_7th_mg as i32));
        s.push_str(&format!("const ROOK_ON_7TH_EG: i32 = {};\n", self.rook_on_7th_eg as i32));
        s.push_str(&format!("const ROOK_CUTOFF_KING_EG: i32 = {};\n", self.rook_cutoff_king_eg as i32));
        s.push_str(&format!("const CONNECTED_ROOKS_MG: i32 = {};\n", self.connected_rooks_mg as i32));
        s.push_str(&format!("const CONNECTED_ROOKS_EG: i32 = {};\n", self.connected_rooks_eg as i32));
        s.push_str(&format!("const ROOK_BEHIND_PASSER_MG: i32 = {};\n", self.rook_behind_passer_mg as i32));
        s.push_str(&format!("const ROOK_BEHIND_PASSER_EG: i32 = {};\n\n", self.rook_behind_passer_eg as i32));

        s.push_str(&format!(
            "const KING_ATTACK_WEIGHT: [i32; 6] = [{}, {}, {}, {}, {}, {}];\n",
            self.king_attack_weight[0] as i32,
            self.king_attack_weight[1] as i32,
            self.king_attack_weight[2] as i32,
            self.king_attack_weight[3] as i32,
            self.king_attack_weight[4] as i32,
            self.king_attack_weight[5] as i32,
        ));
        s.push_str(&format!(
            "const SAFE_CHECK_BONUS: [i32; 6] = [{}, {}, {}, {}, {}, {}];\n\n",
            self.safe_check_bonus[0] as i32,
            self.safe_check_bonus[1] as i32,
            self.safe_check_bonus[2] as i32,
            self.safe_check_bonus[3] as i32,
            self.safe_check_bonus[4] as i32,
            self.safe_check_bonus[5] as i32,
        ));

        s.push_str(&format!("const KNIGHT_MOBILITY_MG: i32 = {};\n", self.knight_mobility_mg as i32));
        s.push_str(&format!("const KNIGHT_MOBILITY_EG: i32 = {};\n", self.knight_mobility_eg as i32));
        s.push_str(&format!("const BISHOP_MOBILITY_MG: i32 = {};\n", self.bishop_mobility_mg as i32));
        s.push_str(&format!("const BISHOP_MOBILITY_EG: i32 = {};\n", self.bishop_mobility_eg as i32));
        s.push_str(&format!("const ROOK_MOBILITY_MG: i32 = {};\n", self.rook_mobility_mg as i32));
        s.push_str(&format!("const ROOK_MOBILITY_EG: i32 = {};\n", self.rook_mobility_eg as i32));
        s.push_str(&format!("const QUEEN_MOBILITY_MG: i32 = {};\n", self.queen_mobility_mg as i32));
        s.push_str(&format!("const QUEEN_MOBILITY_EG: i32 = {};\n\n", self.queen_mobility_eg as i32));

        s.push_str(&format!("const KING_OPEN_FILE_MG: i32 = {};\n", self.king_open_file_mg as i32));
        s.push_str(&format!("const KING_SEMI_OPEN_FILE_MG: i32 = {};\n\n", self.king_semi_open_file_mg as i32));

        s.push_str(&format!("const BAD_BISHOP_PAWN_MG: i32 = {};\n", self.bad_bishop_pawn_mg as i32));
        s.push_str(&format!("const BAD_BISHOP_PAWN_EG: i32 = {};\n\n", self.bad_bishop_pawn_eg as i32));

        s.push_str(&format!("const SPACE_BONUS_MG: i32 = {};\n", self.space_bonus_mg as i32));
        s.push_str(&format!("const KING_PAWN_PROXIMITY_EG: i32 = {};\n", self.king_pawn_proximity_eg as i32));
        s.push_str(&format!("const PAWN_SHIELD_MG: i32 = {};\n", self.pawn_shield_mg as i32));
        s.push_str(&format!("const SHIELD_GAP_KING_FILE_MG: i32 = {};\n", self.shield_gap_king_file_mg as i32));
        s.push_str(&format!("const SHIELD_GAP_ADJ_FILE_MG: i32 = {};\n\n", self.shield_gap_adj_file_mg as i32));

        s.push_str(&format!("const TEMPO_MG: i32 = {};\n", self.tempo_mg as i32));
        s.push_str(&format!("const TEMPO_EG: i32 = {};\n\n", self.tempo_eg as i32));

        s.push_str(&format!("const KNIGHT_OUTPOST_MG: i32 = {};\n", self.knight_outpost_mg as i32));
        s.push_str(&format!("const KNIGHT_OUTPOST_EG: i32 = {};\n", self.knight_outpost_eg as i32));
        s.push_str(&format!("const BISHOP_OUTPOST_MG: i32 = {};\n", self.bishop_outpost_mg as i32));
        s.push_str(&format!("const BISHOP_OUTPOST_EG: i32 = {};\n\n", self.bishop_outpost_eg as i32));

        s.push_str(&format!("const BISHOP_LONG_DIAG_MG: i32 = {};\n", self.bishop_long_diag_mg as i32));
        s.push_str(&format!("const BISHOP_LONG_DIAG_EG: i32 = {};\n\n", self.bishop_long_diag_eg as i32));

        s.push_str(&format!("const HANGING_PIECE_MG: i32 = {};\n", self.hanging_piece_mg as i32));
        s.push_str(&format!("const HANGING_PIECE_EG: i32 = {};\n\n", self.hanging_piece_eg as i32));

        s.push_str(&format!("const KING_CENTER_EG: i32 = {};\n\n", self.king_center_eg as i32));

        s.push_str(&format!("const KNIGHT_TROPISM_MG: i32 = {};\n", self.knight_tropism_mg as i32));
        s.push_str(&format!("const BISHOP_TROPISM_MG: i32 = {};\n", self.bishop_tropism_mg as i32));
        s.push_str(&format!("const ROOK_TROPISM_MG: i32 = {};\n", self.rook_tropism_mg as i32));
        s.push_str(&format!("const QUEEN_TROPISM_MG: i32 = {};\n", self.queen_tropism_mg as i32));
        s.push_str(&format!("const QUEEN_TROPISM_EG: i32 = {};\n\n", self.queen_tropism_eg as i32));

        s.push_str(&format!("const THREAT_BY_PAWN_MG: i32 = {};\n", self.threat_by_pawn_mg as i32));
        s.push_str(&format!("const THREAT_BY_PAWN_EG: i32 = {};\n", self.threat_by_pawn_eg as i32));
        s.push_str(&format!("const THREAT_BY_MINOR_MG: i32 = {};\n", self.threat_by_minor_mg as i32));
        s.push_str(&format!("const THREAT_BY_MINOR_EG: i32 = {};\n", self.threat_by_minor_eg as i32));
        s.push_str(&format!("const THREAT_BY_ROOK_MG: i32 = {};\n", self.threat_by_rook_mg as i32));
        s.push_str(&format!("const THREAT_BY_ROOK_EG: i32 = {};\n\n", self.threat_by_rook_eg as i32));

        s.push_str(&format!("const WEAK_SQUARE_MG: i32 = {};\n", self.weak_square_mg as i32));
        s.push_str(&format!("const WEAK_SQUARE_EG: i32 = {};\n\n", self.weak_square_eg as i32));

        s.push_str(&fmt_arr8("PAWN_STORM_MG", &self.pawn_storm_mg));
        s.push_str(&fmt_arr8("ENEMY_STORM_MG", &self.enemy_storm_mg));

        s.push_str(&format!("const FIANCHETTO_MG: i32 = {};\n", self.fianchetto_mg as i32));
        s.push_str(&format!("const FIANCHETTO_EG: i32 = {};\n", self.fianchetto_eg as i32));
        s.push_str(&format!("const CONNECTIVITY_MG: i32 = {};\n", self.connectivity_mg as i32));
        s.push_str(&format!("const CONNECTIVITY_EG: i32 = {};\n", self.connectivity_eg as i32));
        s.push_str(&format!("const MINOR_PAWN_ADJ: i32 = {};\n", self.minor_pawn_adj as i32));

        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_vec() {
        let p = EvalParams::default();
        let v = p.to_vec();
        assert_eq!(v.len(), NUM_PARAMS);
        let p2 = EvalParams::from_vec(&v);
        let v2 = p2.to_vec();
        assert_eq!(v.len(), v2.len());
        for i in 0..v.len() {
            assert!(
                (v[i] - v2[i]).abs() < 1e-10,
                "Mismatch at {}: {} vs {}",
                i,
                v[i],
                v2[i]
            );
        }
    }

    #[test]
    fn tunable_mask_size_and_bounds() {
        let p = EvalParams::default();
        let mask = p.tunable_mask();
        assert_eq!(mask.len(), NUM_PARAMS);
        let tunable = mask.iter().filter(|x| **x).count();
        assert!(tunable > 800, "Unexpectedly low tunable param count: {}", tunable);
    }
}
