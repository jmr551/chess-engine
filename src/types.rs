pub type Square = u8;
pub type PieceType = u8;
pub type Color = u8;

pub const PAWN: PieceType = 0;
pub const KNIGHT: PieceType = 1;
pub const BISHOP: PieceType = 2;
pub const ROOK: PieceType = 3;
pub const QUEEN: PieceType = 4;
pub const KING: PieceType = 5;
pub const NO_PIECE: PieceType = 7;

pub const WHITE: Color = 0;
pub const BLACK: Color = 1;

pub const INFINITY: i32 = 30000;
pub const MATE_SCORE: i32 = 29000;
pub const MAX_DEPTH: i32 = 64;
pub const MAX_PLY: usize = 64;

// Move encoding (u32):
// bits  0-5:  from square
// bits  6-11: to square
// bits 12-14: piece moved
// bits 15-17: captured piece (7 = none)
// bits 18-19: promotion piece offset (0=N,1=B,2=R,3=Q)
// bit  20:    is promotion
// bit  21:    is en passant
// bit  22:    is castling
// bit  23:    is double pawn push
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Move(pub u32);

impl Move {
    pub const NONE: Move = Move(0);
    pub const NULL: Move = Move(1); // sentinel for null move

    #[inline(always)]
    pub fn new(from: Square, to: Square, piece: PieceType, captured: PieceType) -> Self {
        Move((from as u32) | ((to as u32) << 6) | ((piece as u32) << 12) | ((captured as u32) << 15))
    }

    #[inline(always)]
    pub fn new_promo(from: Square, to: Square, captured: PieceType, promo: PieceType) -> Self {
        // promo: KNIGHT=1, BISHOP=2, ROOK=3, QUEEN=4 -> offset 0,1,2,3
        Move(
            (from as u32)
                | ((to as u32) << 6)
                | ((PAWN as u32) << 12)
                | ((captured as u32) << 15)
                | (((promo - 1) as u32) << 18)
                | (1 << 20),
        )
    }

    #[inline(always)]
    pub fn new_ep(from: Square, to: Square) -> Self {
        Move(
            (from as u32)
                | ((to as u32) << 6)
                | ((PAWN as u32) << 12)
                | ((PAWN as u32) << 15)
                | (1 << 21),
        )
    }

    #[inline(always)]
    pub fn new_castle(from: Square, to: Square) -> Self {
        Move(
            (from as u32)
                | ((to as u32) << 6)
                | ((KING as u32) << 12)
                | ((NO_PIECE as u32) << 15)
                | (1 << 22),
        )
    }

    #[inline(always)]
    pub fn new_double_push(from: Square, to: Square) -> Self {
        Move(
            (from as u32)
                | ((to as u32) << 6)
                | ((PAWN as u32) << 12)
                | ((NO_PIECE as u32) << 15)
                | (1 << 23),
        )
    }

    #[inline(always)]
    pub fn from_sq(self) -> Square {
        (self.0 & 0x3F) as u8
    }
    #[inline(always)]
    pub fn to_sq(self) -> Square {
        ((self.0 >> 6) & 0x3F) as u8
    }
    #[inline(always)]
    pub fn piece(self) -> PieceType {
        ((self.0 >> 12) & 0x7) as u8
    }
    #[inline(always)]
    pub fn captured(self) -> PieceType {
        ((self.0 >> 15) & 0x7) as u8
    }
    #[inline(always)]
    pub fn is_capture(self) -> bool {
        self.captured() != NO_PIECE
    }
    #[inline(always)]
    pub fn is_promotion(self) -> bool {
        (self.0 >> 20) & 1 != 0
    }
    #[inline(always)]
    pub fn promo_piece(self) -> PieceType {
        ((self.0 >> 18) & 0x3) as u8 + 1 // 1=N,2=B,3=R,4=Q
    }
    #[inline(always)]
    pub fn is_ep(self) -> bool {
        (self.0 >> 21) & 1 != 0
    }
    #[inline(always)]
    pub fn is_castle(self) -> bool {
        (self.0 >> 22) & 1 != 0
    }
    #[inline(always)]
    pub fn is_double_push(self) -> bool {
        (self.0 >> 23) & 1 != 0
    }
    #[inline(always)]
    pub fn is_none(self) -> bool {
        self.0 == 0
    }

    pub fn to_uci(self) -> String {
        let from = self.from_sq();
        let to = self.to_sq();
        let ff = (b'a' + (from % 8)) as char;
        let fr = (b'1' + (from / 8)) as char;
        let tf = (b'a' + (to % 8)) as char;
        let tr = (b'1' + (to / 8)) as char;
        let mut s = format!("{}{}{}{}", ff, fr, tf, tr);
        if self.is_promotion() {
            let p = match self.promo_piece() {
                KNIGHT => 'n',
                BISHOP => 'b',
                ROOK => 'r',
                QUEEN => 'q',
                _ => 'q',
            };
            s.push(p);
        }
        s
    }
}

impl std::fmt::Debug for Move {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.to_uci())
    }
}

// Castle rights bits
pub const WK_CASTLE: u8 = 1;
pub const WQ_CASTLE: u8 = 2;
pub const BK_CASTLE: u8 = 4;
pub const BQ_CASTLE: u8 = 8;
pub const ALL_CASTLES: u8 = 15;

// Square helpers
#[inline(always)]
pub fn sq(rank: u8, file: u8) -> Square {
    rank * 8 + file
}

#[inline(always)]
pub fn rank_of(s: Square) -> u8 {
    s / 8
}

#[inline(always)]
pub fn file_of(s: Square) -> u8 {
    s % 8
}

pub fn sq_from_str(s: &str) -> Option<Square> {
    let bytes = s.as_bytes();
    if bytes.len() < 2 {
        return None;
    }
    let file = bytes[0].wrapping_sub(b'a');
    let rank = bytes[1].wrapping_sub(b'1');
    if file < 8 && rank < 8 {
        Some(sq(rank, file))
    } else {
        None
    }
}
