use crate::board::{Board, init_zobrist};
use crate::bitboard::init_tables;
use crate::movegen::*;
use crate::nnue;
use crate::threads::smp_search;
use crate::time_mgmt::TimeControl;
use crate::tt::TT;
use crate::types::*;
use std::io::{self, BufRead};

pub fn uci_loop() {
    crate::magic::init_magics();
    init_tables();
    init_zobrist();
    crate::search::init_lmr();
    nnue::init_nnue();

    let mut board = Board::startpos();
    let mut tt = TT::new(64); // 64 MB
    let mut num_threads: usize = 1;

    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let line = line.trim().to_string();
        if line.is_empty() {
            continue;
        }

        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }

        match tokens[0] {
            "uci" => {
                println!("id name VibeChess 1.1");
                println!("id author JoseR");
                println!("option name Hash type spin default 64 min 1 max 1024");
                println!("option name Threads type spin default 1 min 1 max 64");
                println!("option name UseNNUE type check default false");
                println!("option name NNUEBlend type spin default 20 min 0 max 100");
                println!("option name EvalFile type string default <empty>");
                println!("uciok");
            }
            "isready" => {
                println!("readyok");
            }
            "setoption" => {
                // setoption name Hash value 128
                if tokens.len() >= 5 && tokens[1] == "name" && tokens[3] == "value" {
                    match tokens[2].to_lowercase().as_str() {
                        "hash" => {
                            if let Ok(mb) = tokens[4].parse::<usize>() {
                                let mb = mb.max(1).min(4096);
                                tt = TT::new(mb);
                            }
                        }
                        "threads" => {
                            if let Ok(t) = tokens[4].parse::<usize>() {
                                num_threads = t.max(1).min(64);
                            }
                        }
                        "usennue" => {
                            let v = tokens[4].to_ascii_lowercase();
                            let enabled = v == "true" || v == "1" || v == "on" || v == "yes";
                            nnue::set_enabled(enabled);
                            println!(
                                "info string UseNNUE {}",
                                if enabled { "enabled" } else { "disabled" }
                            );
                        }
                        "nnueblend" => {
                            if let Ok(v) = tokens[4].parse::<usize>() {
                                let clamped = v.min(100);
                                nnue::set_blend_percent(clamped);
                                println!("info string NNUEBlend {}", clamped);
                            }
                        }
                        "evalfile" => {
                            match nnue::load_eval_file(tokens[4]) {
                                Ok(()) => {
                                    println!("info string EvalFile loaded {}", tokens[4]);
                                }
                                Err(e) => {
                                    println!("info string EvalFile load failed: {}", e);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            "ucinewgame" => {
                tt.clear();
                board = Board::startpos();
            }
            "position" => {
                parse_position(&tokens, &mut board);
            }
            "go" => {
                let tc = parse_go(&tokens, board.side);
                tt.bump_generation();
                let result = smp_search(&board, tc, &tt, num_threads);
                println!("bestmove {}", result.best_move.to_uci());
            }
            "perft" => {
                if tokens.len() > 1 {
                    let depth: u32 = tokens[1].parse().unwrap_or(1);
                    let start = std::time::Instant::now();
                    let nodes = perft_divide(&mut board, depth);
                    let elapsed = start.elapsed().as_millis().max(1);
                    println!("Nodes: {} in {}ms ({} nps)", nodes, elapsed, nodes * 1000 / elapsed as u64);
                }
            }
            "quit" => {
                break;
            }
            "d" | "display" => {
                display_board(&board);
            }
            _ => {}
        }
    }
}

fn parse_position(tokens: &[&str], board: &mut Board) {
    let mut idx = 1;

    if idx >= tokens.len() {
        return;
    }

    if tokens[idx] == "startpos" {
        *board = Board::startpos();
        idx += 1;
    } else if tokens[idx] == "fen" {
        idx += 1;
        let mut fen_parts = Vec::new();
        while idx < tokens.len() && tokens[idx] != "moves" {
            fen_parts.push(tokens[idx]);
            idx += 1;
        }
        let fen = fen_parts.join(" ");
        *board = Board::from_fen(&fen);
    }

    // Parse moves
    if idx < tokens.len() && tokens[idx] == "moves" {
        idx += 1;
        while idx < tokens.len() {
            if let Some(mv) = parse_uci_move(board, tokens[idx]) {
                board.make_move(mv);
            }
            idx += 1;
        }
    }
}

fn parse_uci_move(board: &Board, s: &str) -> Option<Move> {
    let bytes = s.as_bytes();
    if bytes.len() < 4 {
        return None;
    }
    let from_file = bytes[0] - b'a';
    let from_rank = bytes[1] - b'1';
    let to_file = bytes[2] - b'a';
    let to_rank = bytes[3] - b'1';

    if from_file >= 8 || from_rank >= 8 || to_file >= 8 || to_rank >= 8 {
        return None;
    }

    let from = sq(from_rank, from_file);
    let to = sq(to_rank, to_file);

    let promo = if bytes.len() > 4 {
        match bytes[4] {
            b'n' => Some(KNIGHT),
            b'b' => Some(BISHOP),
            b'r' => Some(ROOK),
            b'q' => Some(QUEEN),
            _ => None,
        }
    } else {
        None
    };

    // Generate legal moves and find match
    let mut board_clone = board.clone();
    let moves = generate_legal_moves(&mut board_clone);
    for mv in moves {
        if mv.from_sq() == from && mv.to_sq() == to {
            if let Some(p) = promo {
                if mv.is_promotion() && mv.promo_piece() == p {
                    return Some(mv);
                }
            } else if !mv.is_promotion() || mv.promo_piece() == QUEEN {
                return Some(mv);
            }
        }
    }
    None
}

fn parse_go(tokens: &[&str], side: Color) -> TimeControl {
    let mut depth = None;
    let mut movetime = None;
    let mut wtime = None;
    let mut btime = None;
    let mut winc = None;
    let mut binc = None;
    let mut movestogo = None;
    let mut infinite = false;

    let mut i = 1;
    while i < tokens.len() {
        match tokens[i] {
            "depth" => {
                if i + 1 < tokens.len() {
                    depth = tokens[i + 1].parse().ok();
                    i += 1;
                }
            }
            "movetime" => {
                if i + 1 < tokens.len() {
                    movetime = tokens[i + 1].parse().ok();
                    i += 1;
                }
            }
            "wtime" => {
                if i + 1 < tokens.len() {
                    wtime = tokens[i + 1].parse().ok();
                    i += 1;
                }
            }
            "btime" => {
                if i + 1 < tokens.len() {
                    btime = tokens[i + 1].parse().ok();
                    i += 1;
                }
            }
            "winc" => {
                if i + 1 < tokens.len() {
                    winc = tokens[i + 1].parse().ok();
                    i += 1;
                }
            }
            "binc" => {
                if i + 1 < tokens.len() {
                    binc = tokens[i + 1].parse().ok();
                    i += 1;
                }
            }
            "movestogo" => {
                if i + 1 < tokens.len() {
                    movestogo = tokens[i + 1].parse().ok();
                    i += 1;
                }
            }
            "infinite" => {
                infinite = true;
            }
            "perft" => {
                // Handled separately
            }
            _ => {}
        }
        i += 1;
    }

    TimeControl::from_go(depth, movetime, wtime, btime, winc, binc, movestogo, infinite, side)
}

fn display_board(board: &Board) {
    let piece_chars = [
        ['P', 'N', 'B', 'R', 'Q', 'K'],
        ['p', 'n', 'b', 'r', 'q', 'k'],
    ];
    for rank in (0..8).rev() {
        print!("  {} ", rank + 1);
        for file in 0..8 {
            let sq = sq(rank as u8, file as u8);
            let piece = board.mailbox[sq as usize];
            if piece == NO_PIECE {
                print!(". ");
            } else {
                let color = board.colors[sq as usize];
                print!("{} ", piece_chars[color as usize][piece as usize]);
            }
        }
        println!();
    }
    println!("    a b c d e f g h");
    println!(
        "  Side: {} Castle: {:04b} EP: {} Hash: {:016x}",
        if board.side == WHITE { "white" } else { "black" },
        board.castle_rights,
        if board.ep_square < 64 {
            format!(
                "{}{}",
                (b'a' + file_of(board.ep_square)) as char,
                (b'1' + rank_of(board.ep_square)) as char
            )
        } else {
            "-".to_string()
        },
        board.hash
    );
}
