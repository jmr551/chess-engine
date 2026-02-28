use crate::bitboard::*;
use crate::board::Board;
use crate::types::*;

pub fn generate_pseudo_legal(board: &Board, moves: &mut Vec<Move>) {
    let us = board.side;
    let them = us ^ 1;
    let our = board.occupancy[us as usize];
    let their = board.occupancy[them as usize];

    generate_pawn_moves(board, us, our, their, moves);
    generate_knight_moves(board, us, our, moves);
    generate_bishop_moves(board, us, our, moves);
    generate_rook_moves(board, us, our, moves);
    generate_queen_moves(board, us, our, moves);
    generate_king_moves(board, us, our, moves);
    generate_castling(board, us, moves);
}

fn generate_pawn_moves(board: &Board, us: Color, our: u64, their: u64, moves: &mut Vec<Move>) {
    let pawns = board.pieces[us as usize][PAWN as usize];
    let empty = !board.all;

    if us == WHITE {
        // Single push
        let single = (pawns << 8) & empty;
        let promo = single & RANK_8;
        let non_promo = single & !RANK_8;

        let mut bb = non_promo;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to - 8;
            moves.push(Move::new(from, to, PAWN, NO_PIECE));
        }

        // Promotions from single push
        let mut bb = promo;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to - 8;
            moves.push(Move::new_promo(from, to, NO_PIECE, QUEEN));
            moves.push(Move::new_promo(from, to, NO_PIECE, ROOK));
            moves.push(Move::new_promo(from, to, NO_PIECE, BISHOP));
            moves.push(Move::new_promo(from, to, NO_PIECE, KNIGHT));
        }

        // Double push
        let double = ((single & RANK_3) << 8) & empty;
        let mut bb = double;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to - 16;
            moves.push(Move::new_double_push(from, to));
        }

        // Captures left (toward file A)
        let cap_left = ((pawns & NOT_FILE_A) << 7) & their;
        let promo_cl = cap_left & RANK_8;
        let non_promo_cl = cap_left & !RANK_8;

        let mut bb = non_promo_cl;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to - 7;
            let cap = board.mailbox[to as usize];
            moves.push(Move::new(from, to, PAWN, cap));
        }
        let mut bb = promo_cl;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to - 7;
            let cap = board.mailbox[to as usize];
            moves.push(Move::new_promo(from, to, cap, QUEEN));
            moves.push(Move::new_promo(from, to, cap, ROOK));
            moves.push(Move::new_promo(from, to, cap, BISHOP));
            moves.push(Move::new_promo(from, to, cap, KNIGHT));
        }

        // Captures right (toward file H)
        let cap_right = ((pawns & NOT_FILE_H) << 9) & their;
        let promo_cr = cap_right & RANK_8;
        let non_promo_cr = cap_right & !RANK_8;

        let mut bb = non_promo_cr;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to - 9;
            let cap = board.mailbox[to as usize];
            moves.push(Move::new(from, to, PAWN, cap));
        }
        let mut bb = promo_cr;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to - 9;
            let cap = board.mailbox[to as usize];
            moves.push(Move::new_promo(from, to, cap, QUEEN));
            moves.push(Move::new_promo(from, to, cap, ROOK));
            moves.push(Move::new_promo(from, to, cap, BISHOP));
            moves.push(Move::new_promo(from, to, cap, KNIGHT));
        }

        // En passant: find our pawns that attack the ep square
        if board.ep_square < 64 {
            let ep = board.ep_square;
            // pawn_attacks(BLACK, ep) gives squares from which WHITE pawns can capture ep
            let mut attackers = pawn_attacks(BLACK, ep) & pawns;
            while attackers != 0 {
                let from = pop_lsb(&mut attackers);
                moves.push(Move::new_ep(from, ep));
            }
        }
    } else {
        // BLACK pawns - mirror everything
        // Single push
        let single = (pawns >> 8) & empty;
        let promo = single & RANK_1;
        let non_promo = single & !RANK_1;

        let mut bb = non_promo;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to + 8;
            moves.push(Move::new(from, to, PAWN, NO_PIECE));
        }

        let mut bb = promo;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to + 8;
            moves.push(Move::new_promo(from, to, NO_PIECE, QUEEN));
            moves.push(Move::new_promo(from, to, NO_PIECE, ROOK));
            moves.push(Move::new_promo(from, to, NO_PIECE, BISHOP));
            moves.push(Move::new_promo(from, to, NO_PIECE, KNIGHT));
        }

        // Double push
        let double = ((single & RANK_6) >> 8) & empty;
        let mut bb = double;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to + 16;
            moves.push(Move::new_double_push(from, to));
        }

        // Captures right (for black, >> 7 is toward file H)
        let cap_right = ((pawns & NOT_FILE_H) >> 7) & their;
        let promo_cr = cap_right & RANK_1;
        let non_promo_cr = cap_right & !RANK_1;

        let mut bb = non_promo_cr;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to + 7;
            let cap = board.mailbox[to as usize];
            moves.push(Move::new(from, to, PAWN, cap));
        }
        let mut bb = promo_cr;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to + 7;
            let cap = board.mailbox[to as usize];
            moves.push(Move::new_promo(from, to, cap, QUEEN));
            moves.push(Move::new_promo(from, to, cap, ROOK));
            moves.push(Move::new_promo(from, to, cap, BISHOP));
            moves.push(Move::new_promo(from, to, cap, KNIGHT));
        }

        // Captures left (for black, >> 9 is toward file A)
        let cap_left = ((pawns & NOT_FILE_A) >> 9) & their;
        let promo_cl = cap_left & RANK_1;
        let non_promo_cl = cap_left & !RANK_1;

        let mut bb = non_promo_cl;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to + 9;
            let cap = board.mailbox[to as usize];
            moves.push(Move::new(from, to, PAWN, cap));
        }
        let mut bb = promo_cl;
        while bb != 0 {
            let to = pop_lsb(&mut bb);
            let from = to + 9;
            let cap = board.mailbox[to as usize];
            moves.push(Move::new_promo(from, to, cap, QUEEN));
            moves.push(Move::new_promo(from, to, cap, ROOK));
            moves.push(Move::new_promo(from, to, cap, BISHOP));
            moves.push(Move::new_promo(from, to, cap, KNIGHT));
        }

        // En passant: find our pawns that attack the ep square
        if board.ep_square < 64 {
            let ep = board.ep_square;
            // pawn_attacks(WHITE, ep) gives squares from which BLACK pawns can capture ep
            let mut attackers = pawn_attacks(WHITE, ep) & pawns;
            while attackers != 0 {
                let from = pop_lsb(&mut attackers);
                moves.push(Move::new_ep(from, ep));
            }
        }
    }
}

fn generate_piece_moves(
    board: &Board,
    piece_type: PieceType,
    attacks_fn: fn(Square, u64) -> u64,
    us: Color,
    our: u64,
    moves: &mut Vec<Move>,
) {
    let mut bb = board.pieces[us as usize][piece_type as usize];
    while bb != 0 {
        let from = pop_lsb(&mut bb);
        let mut atk = attacks_fn(from, board.all) & !our;
        while atk != 0 {
            let to = pop_lsb(&mut atk);
            let cap = board.mailbox[to as usize];
            moves.push(Move::new(from, to, piece_type, cap));
        }
    }
}

fn generate_knight_moves(board: &Board, us: Color, our: u64, moves: &mut Vec<Move>) {
    let mut bb = board.pieces[us as usize][KNIGHT as usize];
    while bb != 0 {
        let from = pop_lsb(&mut bb);
        let mut atk = knight_attacks(from) & !our;
        while atk != 0 {
            let to = pop_lsb(&mut atk);
            let cap = board.mailbox[to as usize];
            moves.push(Move::new(from, to, KNIGHT, cap));
        }
    }
}

fn generate_bishop_moves(board: &Board, us: Color, our: u64, moves: &mut Vec<Move>) {
    generate_piece_moves(board, BISHOP, bishop_attacks, us, our, moves);
}

fn generate_rook_moves(board: &Board, us: Color, our: u64, moves: &mut Vec<Move>) {
    generate_piece_moves(board, ROOK, rook_attacks, us, our, moves);
}

fn generate_queen_moves(board: &Board, us: Color, our: u64, moves: &mut Vec<Move>) {
    generate_piece_moves(board, QUEEN, queen_attacks, us, our, moves);
}

fn generate_king_moves(board: &Board, us: Color, our: u64, moves: &mut Vec<Move>) {
    let from = board.king_sq[us as usize];
    let mut atk = king_attacks(from) & !our;
    while atk != 0 {
        let to = pop_lsb(&mut atk);
        let cap = board.mailbox[to as usize];
        moves.push(Move::new(from, to, KING, cap));
    }
}

fn generate_castling(board: &Board, us: Color, moves: &mut Vec<Move>) {
    if board.in_check() {
        return;
    }

    if us == WHITE {
        // Kingside: e1-g1
        if board.castle_rights & WK_CASTLE != 0 {
            let between = (1u64 << 5) | (1u64 << 6); // f1, g1
            if board.all & between == 0
                && !board.is_square_attacked(5, BLACK)
                && !board.is_square_attacked(6, BLACK)
            {
                moves.push(Move::new_castle(4, 6));
            }
        }
        // Queenside: e1-c1
        if board.castle_rights & WQ_CASTLE != 0 {
            let between = (1u64 << 1) | (1u64 << 2) | (1u64 << 3); // b1, c1, d1
            if board.all & between == 0
                && !board.is_square_attacked(3, BLACK)
                && !board.is_square_attacked(2, BLACK)
            {
                moves.push(Move::new_castle(4, 2));
            }
        }
    } else {
        // Kingside: e8-g8
        if board.castle_rights & BK_CASTLE != 0 {
            let between = (1u64 << 61) | (1u64 << 62); // f8, g8
            if board.all & between == 0
                && !board.is_square_attacked(61, WHITE)
                && !board.is_square_attacked(62, WHITE)
            {
                moves.push(Move::new_castle(60, 62));
            }
        }
        // Queenside: e8-c8
        if board.castle_rights & BQ_CASTLE != 0 {
            let between = (1u64 << 57) | (1u64 << 58) | (1u64 << 59); // b8, c8, d8
            if board.all & between == 0
                && !board.is_square_attacked(59, WHITE)
                && !board.is_square_attacked(58, WHITE)
            {
                moves.push(Move::new_castle(60, 58));
            }
        }
    }
}

/// Generate all legal moves (pseudo-legal + filter by king safety)
pub fn generate_legal_moves(board: &mut Board) -> Vec<Move> {
    let mut pseudo = Vec::with_capacity(256);
    generate_pseudo_legal(board, &mut pseudo);

    let mut legal = Vec::with_capacity(256);
    let us = board.side;
    for mv in pseudo {
        board.make_move(mv);
        // After make_move, side has flipped, so check if OUR king (now "them") is in check
        if !board.is_square_attacked(board.king_sq[us as usize], board.side) {
            legal.push(mv);
        }
        board.unmake_move();
    }
    legal
}

/// Generate legal captures only (for quiescence) - legacy, used in perft-style code
pub fn generate_legal_captures(board: &mut Board) -> Vec<Move> {
    let mut pseudo = Vec::with_capacity(256);
    generate_pseudo_legal(board, &mut pseudo);

    let mut captures = Vec::with_capacity(64);
    let us = board.side;
    for mv in pseudo {
        if !mv.is_capture() && !mv.is_promotion() {
            continue;
        }
        board.make_move(mv);
        if !board.is_square_attacked(board.king_sq[us as usize], board.side) {
            captures.push(mv);
        }
        board.unmake_move();
    }
    captures
}

/// Generate pseudo-legal captures, promotions, and en passant only (no legality check)
pub fn generate_pseudo_captures(board: &Board, moves: &mut Vec<Move>) {
    let us = board.side;
    let them = us ^ 1;
    let their = board.occupancy[them as usize];
    let pawns = board.pieces[us as usize][PAWN as usize];

    // Pawn captures + promotions
    if us == WHITE {
        let cap_left = ((pawns & NOT_FILE_A) << 7) & their;
        let cap_right = ((pawns & NOT_FILE_H) << 9) & their;

        // Non-promo captures
        let mut bb = cap_left & !RANK_8;
        while bb != 0 { let to = pop_lsb(&mut bb); moves.push(Move::new(to - 7, to, PAWN, board.mailbox[to as usize])); }
        let mut bb = cap_right & !RANK_8;
        while bb != 0 { let to = pop_lsb(&mut bb); moves.push(Move::new(to - 9, to, PAWN, board.mailbox[to as usize])); }

        // Promotion captures
        let mut bb = cap_left & RANK_8;
        while bb != 0 { let to = pop_lsb(&mut bb); let c = board.mailbox[to as usize]; for &p in &[QUEEN, ROOK, BISHOP, KNIGHT] { moves.push(Move::new_promo(to - 7, to, c, p)); } }
        let mut bb = cap_right & RANK_8;
        while bb != 0 { let to = pop_lsb(&mut bb); let c = board.mailbox[to as usize]; for &p in &[QUEEN, ROOK, BISHOP, KNIGHT] { moves.push(Move::new_promo(to - 9, to, c, p)); } }

        // Push promotions (non-capture)
        let single = (pawns << 8) & !board.all;
        let mut bb = single & RANK_8;
        while bb != 0 { let to = pop_lsb(&mut bb); for &p in &[QUEEN, ROOK, BISHOP, KNIGHT] { moves.push(Move::new_promo(to - 8, to, NO_PIECE, p)); } }
    } else {
        let cap_right = ((pawns & NOT_FILE_H) >> 7) & their;
        let cap_left = ((pawns & NOT_FILE_A) >> 9) & their;

        let mut bb = cap_right & !RANK_1;
        while bb != 0 { let to = pop_lsb(&mut bb); moves.push(Move::new(to + 7, to, PAWN, board.mailbox[to as usize])); }
        let mut bb = cap_left & !RANK_1;
        while bb != 0 { let to = pop_lsb(&mut bb); moves.push(Move::new(to + 9, to, PAWN, board.mailbox[to as usize])); }

        let mut bb = cap_right & RANK_1;
        while bb != 0 { let to = pop_lsb(&mut bb); let c = board.mailbox[to as usize]; for &p in &[QUEEN, ROOK, BISHOP, KNIGHT] { moves.push(Move::new_promo(to + 7, to, c, p)); } }
        let mut bb = cap_left & RANK_1;
        while bb != 0 { let to = pop_lsb(&mut bb); let c = board.mailbox[to as usize]; for &p in &[QUEEN, ROOK, BISHOP, KNIGHT] { moves.push(Move::new_promo(to + 9, to, c, p)); } }

        let single = (pawns >> 8) & !board.all;
        let mut bb = single & RANK_1;
        while bb != 0 { let to = pop_lsb(&mut bb); for &p in &[QUEEN, ROOK, BISHOP, KNIGHT] { moves.push(Move::new_promo(to + 8, to, NO_PIECE, p)); } }
    }

    // En passant
    if board.ep_square < 64 {
        let ep = board.ep_square;
        let attacker_sq = if us == WHITE { pawn_attacks(BLACK, ep) } else { pawn_attacks(WHITE, ep) };
        let mut attackers = attacker_sq & pawns;
        while attackers != 0 { let from = pop_lsb(&mut attackers); moves.push(Move::new_ep(from, ep)); }
    }

    // Knight captures
    let mut bb = board.pieces[us as usize][KNIGHT as usize];
    while bb != 0 {
        let from = pop_lsb(&mut bb);
        let mut atk = knight_attacks(from) & their;
        while atk != 0 { let to = pop_lsb(&mut atk); moves.push(Move::new(from, to, KNIGHT, board.mailbox[to as usize])); }
    }
    // Sliding piece captures
    for &(pt, atk_fn) in &[(BISHOP, bishop_attacks as fn(Square, u64) -> u64), (ROOK, rook_attacks as fn(Square, u64) -> u64), (QUEEN, queen_attacks as fn(Square, u64) -> u64)] {
        let mut bb = board.pieces[us as usize][pt as usize];
        while bb != 0 {
            let from = pop_lsb(&mut bb);
            let mut atk = atk_fn(from, board.all) & their;
            while atk != 0 { let to = pop_lsb(&mut atk); moves.push(Move::new(from, to, pt, board.mailbox[to as usize])); }
        }
    }
    // King captures
    let from = board.king_sq[us as usize];
    let mut atk = king_attacks(from) & their;
    while atk != 0 { let to = pop_lsb(&mut atk); moves.push(Move::new(from, to, KING, board.mailbox[to as usize])); }
}

// Perft for testing
pub fn perft(board: &mut Board, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }

    let moves = generate_legal_moves(board);

    if depth == 1 {
        return moves.len() as u64;
    }

    let mut nodes = 0u64;
    for mv in moves {
        board.make_move(mv);
        nodes += perft(board, depth - 1);
        board.unmake_move();
    }
    nodes
}

pub fn perft_divide(board: &mut Board, depth: u32) -> u64 {
    let moves = generate_legal_moves(board);
    let mut total = 0u64;

    for mv in &moves {
        board.make_move(*mv);
        let nodes = perft(board, depth - 1);
        println!("{}: {}", mv.to_uci(), nodes);
        total += nodes;
        board.unmake_move();
    }
    println!("\nTotal: {}", total);
    total
}
