use crate::bitboard::*;
use crate::types::*;
use std::sync::OnceLock;

// Zobrist keys
pub struct ZobristKeys {
    pub piece_sq: [[[u64; 64]; 6]; 2], // [color][piece][square]
    pub side: u64,
    pub castling: [u64; 16],
    pub ep_file: [u64; 8],
}

fn xorshift64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

static ZOBRIST: OnceLock<ZobristKeys> = OnceLock::new();

pub fn init_zobrist() {
    ZOBRIST.get_or_init(|| {
        let mut seed: u64 = 0x12345678DEADBEEF;
        let mut keys = ZobristKeys {
            piece_sq: [[[0u64; 64]; 6]; 2],
            side: 0,
            castling: [0u64; 16],
            ep_file: [0u64; 8],
        };
        for color in 0..2 {
            for piece in 0..6 {
                for sq in 0..64 {
                    keys.piece_sq[color][piece][sq] = xorshift64(&mut seed);
                }
            }
        }
        keys.side = xorshift64(&mut seed);
        for i in 0..16 {
            keys.castling[i] = xorshift64(&mut seed);
        }
        for i in 0..8 {
            keys.ep_file[i] = xorshift64(&mut seed);
        }
        keys
    });
}

#[inline(always)]
pub fn zobrist() -> &'static ZobristKeys {
    ZOBRIST.get().unwrap()
}

#[derive(Clone, Copy)]
pub struct UndoInfo {
    pub captured_piece: PieceType,
    pub captured_color: Color,
    pub castle_rights: u8,
    pub ep_square: u8, // 64 = none
    pub halfmove_clock: u16,
    pub hash: u64,
    pub mv: Move,
}

#[derive(Clone)]
pub struct Board {
    pub pieces: [[u64; 6]; 2],
    pub occupancy: [u64; 2],
    pub all: u64,
    pub mailbox: [u8; 64], // piece_type at square, NO_PIECE if empty
    pub colors: [u8; 64],  // color at square, meaningless if empty
    pub side: Color,
    pub castle_rights: u8,
    pub ep_square: u8, // 64 = none
    pub halfmove_clock: u16,
    pub fullmove: u16,
    pub hash: u64,
    pub history: Vec<UndoInfo>,
    // King squares cached for fast lookup
    pub king_sq: [Square; 2],
}

impl Board {
    pub fn new() -> Self {
        Board {
            pieces: [[0; 6]; 2],
            occupancy: [0; 2],
            all: 0,
            mailbox: [NO_PIECE; 64],
            colors: [0; 64],
            side: WHITE,
            castle_rights: 0,
            ep_square: 64,
            halfmove_clock: 0,
            fullmove: 1,
            hash: 0,
            history: Vec::with_capacity(512),
            king_sq: [0; 2],
        }
    }

    pub fn startpos() -> Self {
        Self::from_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1")
    }

    pub fn from_fen(fen: &str) -> Self {
        let mut board = Board::new();
        let parts: Vec<&str> = fen.split_whitespace().collect();

        // Parse pieces
        let mut rank: i8 = 7;
        let mut file: i8 = 0;
        for c in parts[0].chars() {
            match c {
                '/' => {
                    rank -= 1;
                    file = 0;
                }
                '1'..='8' => {
                    file += (c as i8) - ('0' as i8);
                }
                _ => {
                    let (color, piece) = match c {
                        'P' => (WHITE, PAWN),
                        'N' => (WHITE, KNIGHT),
                        'B' => (WHITE, BISHOP),
                        'R' => (WHITE, ROOK),
                        'Q' => (WHITE, QUEEN),
                        'K' => (WHITE, KING),
                        'p' => (BLACK, PAWN),
                        'n' => (BLACK, KNIGHT),
                        'b' => (BLACK, BISHOP),
                        'r' => (BLACK, ROOK),
                        'q' => (BLACK, QUEEN),
                        'k' => (BLACK, KING),
                        _ => continue,
                    };
                    let sq = (rank * 8 + file) as u8;
                    board.put_piece(color, piece, sq);
                    file += 1;
                }
            }
        }

        // Side to move
        if parts.len() > 1 {
            board.side = if parts[1] == "b" { BLACK } else { WHITE };
        }

        // Castling
        if parts.len() > 2 {
            for c in parts[2].chars() {
                match c {
                    'K' => board.castle_rights |= WK_CASTLE,
                    'Q' => board.castle_rights |= WQ_CASTLE,
                    'k' => board.castle_rights |= BK_CASTLE,
                    'q' => board.castle_rights |= BQ_CASTLE,
                    _ => {}
                }
            }
        }

        // En passant
        if parts.len() > 3 && parts[3] != "-" {
            if let Some(sq) = sq_from_str(parts[3]) {
                board.ep_square = sq;
            }
        }

        // Halfmove clock
        if parts.len() > 4 {
            board.halfmove_clock = parts[4].parse().unwrap_or(0);
        }
        // Fullmove
        if parts.len() > 5 {
            board.fullmove = parts[5].parse().unwrap_or(1);
        }

        board.hash = board.compute_hash();
        board
    }

    fn put_piece(&mut self, color: Color, piece: PieceType, sq: Square) {
        let bit = 1u64 << sq;
        self.pieces[color as usize][piece as usize] |= bit;
        self.occupancy[color as usize] |= bit;
        self.all |= bit;
        self.mailbox[sq as usize] = piece;
        self.colors[sq as usize] = color;
        if piece == KING {
            self.king_sq[color as usize] = sq;
        }
    }

    fn remove_piece(&mut self, color: Color, piece: PieceType, sq: Square) {
        let bit = 1u64 << sq;
        self.pieces[color as usize][piece as usize] ^= bit;
        self.occupancy[color as usize] ^= bit;
        self.all ^= bit;
        self.mailbox[sq as usize] = NO_PIECE;
    }

    fn move_piece(&mut self, color: Color, piece: PieceType, from: Square, to: Square) {
        let from_to = (1u64 << from) | (1u64 << to);
        self.pieces[color as usize][piece as usize] ^= from_to;
        self.occupancy[color as usize] ^= from_to;
        self.all ^= from_to;
        self.mailbox[from as usize] = NO_PIECE;
        self.mailbox[to as usize] = piece;
        self.colors[to as usize] = color;
        if piece == KING {
            self.king_sq[color as usize] = to;
        }
    }

    pub fn compute_hash(&self) -> u64 {
        let z = zobrist();
        let mut h = 0u64;
        for color in 0..2 {
            for piece in 0..6 {
                let mut bb = self.pieces[color][piece];
                while bb != 0 {
                    let sq = pop_lsb(&mut bb);
                    h ^= z.piece_sq[color][piece][sq as usize];
                }
            }
        }
        if self.side == BLACK {
            h ^= z.side;
        }
        h ^= z.castling[self.castle_rights as usize];
        if self.ep_square < 64 {
            h ^= z.ep_file[file_of(self.ep_square) as usize];
        }
        h
    }

    // Castle rights update table: indexed by square, gives bits to clear
    const CASTLE_MASK: [u8; 64] = {
        let mut mask = [ALL_CASTLES; 64];
        mask[0] = ALL_CASTLES ^ WQ_CASTLE; // a1 rook
        mask[7] = ALL_CASTLES ^ WK_CASTLE; // h1 rook
        mask[4] = ALL_CASTLES ^ (WK_CASTLE | WQ_CASTLE); // e1 king
        mask[56] = ALL_CASTLES ^ BQ_CASTLE; // a8 rook
        mask[63] = ALL_CASTLES ^ BK_CASTLE; // h8 rook
        mask[60] = ALL_CASTLES ^ (BK_CASTLE | BQ_CASTLE); // e8 king
        mask
    };

    pub fn make_move(&mut self, mv: Move) {
        let z = zobrist();
        let us = self.side;
        let them = us ^ 1;
        let from = mv.from_sq();
        let to = mv.to_sq();
        let piece = mv.piece();

        // Save undo info
        let undo = UndoInfo {
            captured_piece: mv.captured(),
            captured_color: them,
            castle_rights: self.castle_rights,
            ep_square: self.ep_square,
            halfmove_clock: self.halfmove_clock,
            hash: self.hash,
            mv,
        };
        self.history.push(undo);

        // Remove old ep hash
        if self.ep_square < 64 {
            self.hash ^= z.ep_file[file_of(self.ep_square) as usize];
        }

        // Remove old castling hash
        self.hash ^= z.castling[self.castle_rights as usize];

        self.halfmove_clock += 1;
        self.ep_square = 64;

        if mv.is_castle() {
            // King move
            self.move_piece(us, KING, from, to);
            self.hash ^= z.piece_sq[us as usize][KING as usize][from as usize];
            self.hash ^= z.piece_sq[us as usize][KING as usize][to as usize];
            // Rook move
            let (rfrom, rto) = if to > from {
                // Kingside
                (from + 3, from + 1)
            } else {
                // Queenside
                (from - 4, from - 1)
            };
            self.move_piece(us, ROOK, rfrom, rto);
            self.hash ^= z.piece_sq[us as usize][ROOK as usize][rfrom as usize];
            self.hash ^= z.piece_sq[us as usize][ROOK as usize][rto as usize];
        } else if mv.is_ep() {
            // Capture the pawn
            let cap_sq = if us == WHITE { to - 8 } else { to + 8 };
            self.remove_piece(them, PAWN, cap_sq);
            self.hash ^= z.piece_sq[them as usize][PAWN as usize][cap_sq as usize];
            // Move our pawn
            self.move_piece(us, PAWN, from, to);
            self.hash ^= z.piece_sq[us as usize][PAWN as usize][from as usize];
            self.hash ^= z.piece_sq[us as usize][PAWN as usize][to as usize];
            self.halfmove_clock = 0;
        } else if mv.is_promotion() {
            // Remove captured piece if any
            if mv.is_capture() {
                let cap = mv.captured();
                self.remove_piece(them, cap, to);
                self.hash ^= z.piece_sq[them as usize][cap as usize][to as usize];
            }
            // Remove pawn from origin
            self.remove_piece(us, PAWN, from);
            self.hash ^= z.piece_sq[us as usize][PAWN as usize][from as usize];
            // Place promoted piece
            let promo = mv.promo_piece();
            self.put_piece(us, promo, to);
            self.hash ^= z.piece_sq[us as usize][promo as usize][to as usize];
            self.halfmove_clock = 0;
        } else {
            // Normal move
            if mv.is_capture() {
                let cap = mv.captured();
                self.remove_piece(them, cap, to);
                self.hash ^= z.piece_sq[them as usize][cap as usize][to as usize];
                self.halfmove_clock = 0;
            }
            self.move_piece(us, piece, from, to);
            self.hash ^= z.piece_sq[us as usize][piece as usize][from as usize];
            self.hash ^= z.piece_sq[us as usize][piece as usize][to as usize];

            if piece == PAWN {
                self.halfmove_clock = 0;
                if mv.is_double_push() {
                    self.ep_square = if us == WHITE { from + 8 } else { from - 8 };
                }
            }
        }

        // Update castle rights
        self.castle_rights &= Self::CASTLE_MASK[from as usize] & Self::CASTLE_MASK[to as usize];

        // Add new castling hash
        self.hash ^= z.castling[self.castle_rights as usize];

        // Add new ep hash
        if self.ep_square < 64 {
            self.hash ^= z.ep_file[file_of(self.ep_square) as usize];
        }

        // Switch side
        self.side ^= 1;
        self.hash ^= z.side;

        if self.side == WHITE {
            self.fullmove += 1;
        }
    }

    pub fn unmake_move(&mut self) {
        let undo = self.history.pop().unwrap();
        let mv = undo.mv;

        // Switch side back
        self.side ^= 1;
        if self.side == BLACK {
            self.fullmove -= 1;
        }
        let us = self.side;
        let them = us ^ 1;
        let from = mv.from_sq();
        let to = mv.to_sq();

        if mv.is_castle() {
            // Undo king
            self.move_piece(us, KING, to, from);
            // Undo rook
            let (rfrom, rto) = if to > from {
                (from + 3, from + 1)
            } else {
                (from - 4, from - 1)
            };
            self.move_piece(us, ROOK, rto, rfrom);
        } else if mv.is_ep() {
            self.move_piece(us, PAWN, to, from);
            let cap_sq = if us == WHITE { to - 8 } else { to + 8 };
            self.put_piece(them, PAWN, cap_sq);
        } else if mv.is_promotion() {
            let promo = mv.promo_piece();
            self.remove_piece(us, promo, to);
            self.put_piece(us, PAWN, from);
            if undo.captured_piece != NO_PIECE {
                self.put_piece(them, undo.captured_piece, to);
            }
        } else {
            let piece = mv.piece();
            self.move_piece(us, piece, to, from);
            if undo.captured_piece != NO_PIECE {
                self.put_piece(them, undo.captured_piece, to);
            }
        }

        self.castle_rights = undo.castle_rights;
        self.ep_square = undo.ep_square;
        self.halfmove_clock = undo.halfmove_clock;
        self.hash = undo.hash;
    }

    pub fn make_null_move(&mut self) {
        let z = zobrist();
        let undo = UndoInfo {
            captured_piece: NO_PIECE,
            captured_color: 0,
            castle_rights: self.castle_rights,
            ep_square: self.ep_square,
            halfmove_clock: self.halfmove_clock,
            hash: self.hash,
            mv: Move::NULL,
        };
        self.history.push(undo);

        if self.ep_square < 64 {
            self.hash ^= z.ep_file[file_of(self.ep_square) as usize];
        }
        self.ep_square = 64;
        self.side ^= 1;
        self.hash ^= z.side;
    }

    pub fn unmake_null_move(&mut self) {
        let undo = self.history.pop().unwrap();
        self.side ^= 1;
        self.ep_square = undo.ep_square;
        self.halfmove_clock = undo.halfmove_clock;
        self.hash = undo.hash;
    }

    pub fn is_square_attacked(&self, sq: Square, by_color: Color) -> bool {
        let them = &self.pieces[by_color as usize];
        // Pawn attacks
        if pawn_attacks(by_color ^ 1, sq) & them[PAWN as usize] != 0 {
            return true;
        }
        // Knight attacks
        if knight_attacks(sq) & them[KNIGHT as usize] != 0 {
            return true;
        }
        // King attacks
        if king_attacks(sq) & them[KING as usize] != 0 {
            return true;
        }
        // Bishop/Queen diagonal
        if bishop_attacks(sq, self.all) & (them[BISHOP as usize] | them[QUEEN as usize]) != 0 {
            return true;
        }
        // Rook/Queen straight
        if rook_attacks(sq, self.all) & (them[ROOK as usize] | them[QUEEN as usize]) != 0 {
            return true;
        }
        false
    }

    #[inline(always)]
    pub fn in_check(&self) -> bool {
        self.is_square_attacked(self.king_sq[self.side as usize], self.side ^ 1)
    }

    pub fn has_non_pawn_material(&self, color: Color) -> bool {
        let c = color as usize;
        self.pieces[c][KNIGHT as usize] != 0
            || self.pieces[c][BISHOP as usize] != 0
            || self.pieces[c][ROOK as usize] != 0
            || self.pieces[c][QUEEN as usize] != 0
    }

    /// Game phase: 0 (endgame) to 24 (opening). Based on non-pawn material.
    pub fn phase(&self) -> i32 {
        let mut phase = 0i32;
        for color in 0..2usize {
            phase += popcount(self.pieces[color][KNIGHT as usize]) as i32;
            phase += popcount(self.pieces[color][BISHOP as usize]) as i32;
            phase += popcount(self.pieces[color][ROOK as usize]) as i32 * 2;
            phase += popcount(self.pieces[color][QUEEN as usize]) as i32 * 4;
        }
        phase.min(24)
    }

    /// Static Exchange Evaluation: returns the material gain/loss of a capture sequence on `to`.
    /// Positive means the capture is winning material.
    pub fn see(&self, mv: Move) -> i32 {
        const SEE_VALUES: [i32; 8] = [100, 320, 330, 500, 900, 20000, 0, 0];

        let from = mv.from_sq();
        let to = mv.to_sq();

        // Start with the value of the captured piece
        let mut gain = [0i32; 32];
        let mut d = 0;

        let mut from_set = 1u64 << from;
        let mut occ = self.all;
        let mut attacker_piece = mv.piece();

        // For en passant, captured piece is on a different square
        if mv.is_ep() {
            gain[0] = SEE_VALUES[PAWN as usize];
            // Also remove the captured pawn from occupancy
            let ep_cap_sq = if self.side == WHITE { to - 8 } else { to + 8 };
            occ ^= 1u64 << ep_cap_sq;
        } else if mv.captured() != NO_PIECE {
            gain[0] = SEE_VALUES[mv.captured() as usize];
        } else {
            gain[0] = 0;
        }

        let mut side = self.side;

        // Pre-compute all attackers to the target square (we'll update as pieces are removed)
        loop {
            d += 1;
            gain[d] = SEE_VALUES[attacker_piece as usize] - gain[d - 1]; // speculative store

            // Pruning: if even capturing this piece can't improve, stop
            if (-gain[d - 1]).max(gain[d]) < 0 {
                break;
            }

            // Remove attacker from occupancy
            occ ^= from_set;

            side ^= 1;

            // Find the least valuable attacker for `side` on square `to`
            // This naturally discovers x-ray attacks because we pass updated `occ`
            // to bishop_attacks/rook_attacks which will see through removed pieces
            let result = self.least_valuable_attacker(to, side, occ);
            if result.0 == 0 {
                break;
            }
            from_set = result.0;
            attacker_piece = result.1;
        }

        // Negamax the gain array
        while d > 1 {
            d -= 1;
            gain[d] = -((-gain[d]).max(gain[d + 1]));
        }

        gain[0]
    }

    /// Find the least valuable piece of `side` that attacks `sq` through `occ`.
    /// Returns (bit of attacker, piece type). (0, 0) if none.
    fn least_valuable_attacker(&self, sq: Square, side: Color, occ: u64) -> (u64, PieceType) {
        use crate::bitboard::*;

        // Pawns
        let pawn_atk = pawn_attacks(side ^ 1, sq);
        let pawns = pawn_atk & self.pieces[side as usize][PAWN as usize] & occ;
        if pawns != 0 { return (pawns & pawns.wrapping_neg(), PAWN); }

        // Knights
        let knight_atk = knight_attacks(sq);
        let knights = knight_atk & self.pieces[side as usize][KNIGHT as usize] & occ;
        if knights != 0 { return (knights & knights.wrapping_neg(), KNIGHT); }

        // Bishops
        let bishop_atk = bishop_attacks(sq, occ);
        let bishops = bishop_atk & self.pieces[side as usize][BISHOP as usize] & occ;
        if bishops != 0 { return (bishops & bishops.wrapping_neg(), BISHOP); }

        // Rooks
        let rook_atk = rook_attacks(sq, occ);
        let rooks = rook_atk & self.pieces[side as usize][ROOK as usize] & occ;
        if rooks != 0 { return (rooks & rooks.wrapping_neg(), ROOK); }

        // Queens
        let queen_atk = bishop_atk | rook_atk;
        let queens = queen_atk & self.pieces[side as usize][QUEEN as usize] & occ;
        if queens != 0 { return (queens & queens.wrapping_neg(), QUEEN); }

        // King
        let king_atk = king_attacks(sq);
        let kings = king_atk & self.pieces[side as usize][KING as usize] & occ;
        if kings != 0 { return (kings & kings.wrapping_neg(), KING); }

        (0, NO_PIECE)
    }

    /// Insufficient material draw: KvK, KNvK, KBvK, KBvKB same color
    pub fn is_material_draw(&self) -> bool {
        // Any pawns, rooks, or queens => not a material draw
        if self.pieces[0][PAWN as usize] != 0 || self.pieces[1][PAWN as usize] != 0 {
            return false;
        }
        if self.pieces[0][ROOK as usize] != 0 || self.pieces[1][ROOK as usize] != 0 {
            return false;
        }
        if self.pieces[0][QUEEN as usize] != 0 || self.pieces[1][QUEEN as usize] != 0 {
            return false;
        }

        let w_knights = popcount(self.pieces[0][KNIGHT as usize]);
        let b_knights = popcount(self.pieces[1][KNIGHT as usize]);
        let w_bishops = popcount(self.pieces[0][BISHOP as usize]);
        let b_bishops = popcount(self.pieces[1][BISHOP as usize]);

        let w_minors = w_knights + w_bishops;
        let b_minors = b_knights + b_bishops;

        // KvK
        if w_minors == 0 && b_minors == 0 { return true; }
        // KN vs K or KB vs K
        if w_minors <= 1 && b_minors == 0 { return true; }
        if b_minors <= 1 && w_minors == 0 { return true; }
        // KB vs KB same color
        if w_knights == 0 && b_knights == 0 && w_bishops == 1 && b_bishops == 1 {
            let light: u64 = 0x55AA55AA55AA55AA;
            let w_light = self.pieces[0][BISHOP as usize] & light != 0;
            let b_light = self.pieces[1][BISHOP as usize] & light != 0;
            if w_light == b_light { return true; }
        }
        false
    }

    // Check for repetition (scan history for same position)
    pub fn is_repetition(&self) -> bool {
        let len = self.history.len();
        if len < 2 {
            return false;
        }
        let start = if len > self.halfmove_clock as usize {
            len - self.halfmove_clock as usize
        } else {
            0
        };
        // history[len-1].hash = position BEFORE last move (opposite side to current)
        // history[len-2].hash = position BEFORE second-to-last move (same side as current)
        // Step by 2 to only check same-side positions; start from len-2 via skip(1)
        for i in (start..len).rev().skip(1).step_by(2) {
            if self.history[i].hash == self.hash {
                return true;
            }
        }
        false
    }
}
