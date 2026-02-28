use std::env;
use std::fs::File;
use std::io::{BufWriter, Write};

use vibechess::board::{init_zobrist, Board};
use vibechess::movegen::generate_legal_moves;
use vibechess::search::{iterative_deepening, SearchInfo};
use vibechess::time_mgmt::TimeControl;
use vibechess::tt::TT;
use vibechess::types::*;

#[derive(Debug, Clone)]
struct Config {
    games: usize,
    depth: i32,
    output: String,
    seed: u64,
    max_plies: usize,
    sample_every: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            games: 100,
            depth: 7,
            output: "data.epd".to_string(),
            seed: 1,
            max_plies: 240,
            sample_every: 2,
        }
    }
}

fn usage() {
    eprintln!(
        "Usage: datagen [--games N] [--depth N] [--output FILE] [--seed N] [--max-plies N] [--sample-every N]"
    );
}

fn parse_args() -> Result<Config, String> {
    let mut cfg = Config::default();
    let args: Vec<String> = env::args().collect();

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                usage();
                std::process::exit(0);
            }
            "--games" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value for --games".to_string());
                }
                cfg.games = args[i]
                    .parse::<usize>()
                    .map_err(|_| "Invalid --games".to_string())?;
            }
            "--depth" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value for --depth".to_string());
                }
                cfg.depth = args[i]
                    .parse::<i32>()
                    .map_err(|_| "Invalid --depth".to_string())?;
            }
            "--output" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value for --output".to_string());
                }
                cfg.output = args[i].clone();
            }
            "--seed" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value for --seed".to_string());
                }
                cfg.seed = args[i]
                    .parse::<u64>()
                    .map_err(|_| "Invalid --seed".to_string())?;
            }
            "--max-plies" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value for --max-plies".to_string());
                }
                cfg.max_plies = args[i]
                    .parse::<usize>()
                    .map_err(|_| "Invalid --max-plies".to_string())?;
            }
            "--sample-every" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value for --sample-every".to_string());
                }
                cfg.sample_every = args[i]
                    .parse::<usize>()
                    .map_err(|_| "Invalid --sample-every".to_string())?;
            }
            _ => {
                return Err(format!("Unknown argument: {}", args[i]));
            }
        }
        i += 1;
    }

    if cfg.depth <= 0 {
        return Err("--depth must be > 0".to_string());
    }
    if cfg.sample_every == 0 {
        return Err("--sample-every must be > 0".to_string());
    }

    Ok(cfg)
}

fn xorshift64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

fn pick_move(board: &Board, depth: i32, tt: &TT) -> Move {
    let mut b = board.clone();
    let mut info = SearchInfo::new();
    info.smp_thread_id = 1; // avoid search info spam in datagen

    let mut tc = TimeControl::new();
    tc.infinite = true;
    tc.max_depth = depth;
    info.tc = tc;

    iterative_deepening(&mut b, &mut info, tt);
    info.best_move
}

fn game_result_if_terminal(board: &mut Board, ply: usize, max_plies: usize) -> Option<f64> {
    if ply >= max_plies {
        return Some(0.5);
    }

    if board.halfmove_clock >= 100 {
        return Some(0.5);
    }

    if board.is_repetition() || board.is_material_draw() {
        return Some(0.5);
    }

    let legal = generate_legal_moves(board);
    if legal.is_empty() {
        if board.in_check() {
            // Side to move is checkmated.
            return Some(if board.side == WHITE { 0.0 } else { 1.0 });
        }
        // Stalemate.
        return Some(0.5);
    }

    None
}

fn board_to_fen4(board: &Board) -> String {
    let mut piece_part = String::new();

    for rank in (0..8).rev() {
        let mut empty = 0u8;
        for file in 0..8 {
            let sq = sq(rank, file);
            let piece = board.mailbox[sq as usize];
            if piece == NO_PIECE {
                empty += 1;
            } else {
                if empty > 0 {
                    piece_part.push((b'0' + empty) as char);
                    empty = 0;
                }
                let color = board.colors[sq as usize];
                let c = match (color, piece) {
                    (WHITE, PAWN) => 'P',
                    (WHITE, KNIGHT) => 'N',
                    (WHITE, BISHOP) => 'B',
                    (WHITE, ROOK) => 'R',
                    (WHITE, QUEEN) => 'Q',
                    (WHITE, KING) => 'K',
                    (BLACK, PAWN) => 'p',
                    (BLACK, KNIGHT) => 'n',
                    (BLACK, BISHOP) => 'b',
                    (BLACK, ROOK) => 'r',
                    (BLACK, QUEEN) => 'q',
                    (BLACK, KING) => 'k',
                    _ => '?',
                };
                piece_part.push(c);
            }
        }

        if empty > 0 {
            piece_part.push((b'0' + empty) as char);
        }
        if rank > 0 {
            piece_part.push('/');
        }
    }

    let side = if board.side == WHITE { "w" } else { "b" };

    let mut castle = String::new();
    if board.castle_rights & WK_CASTLE != 0 {
        castle.push('K');
    }
    if board.castle_rights & WQ_CASTLE != 0 {
        castle.push('Q');
    }
    if board.castle_rights & BK_CASTLE != 0 {
        castle.push('k');
    }
    if board.castle_rights & BQ_CASTLE != 0 {
        castle.push('q');
    }
    if castle.is_empty() {
        castle.push('-');
    }

    let ep = if board.ep_square < 64 {
        let f = (b'a' + file_of(board.ep_square)) as char;
        let r = (b'1' + rank_of(board.ep_square)) as char;
        format!("{}{}", f, r)
    } else {
        "-".to_string()
    };

    format!("{} {} {} {}", piece_part, side, castle, ep)
}

fn result_tag(result: f64) -> &'static str {
    if result >= 0.999 {
        "1-0"
    } else if result <= 0.001 {
        "0-1"
    } else {
        "1/2-1/2"
    }
}

fn main() {
    let cfg = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            usage();
            eprintln!("Error: {}", e);
            std::process::exit(2);
        }
    };

    vibechess::magic::init_magics();
    vibechess::bitboard::init_tables();
    init_zobrist();
    vibechess::search::init_lmr();

    let out_file = match File::create(&cfg.output) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("Failed creating {}: {}", cfg.output, e);
            std::process::exit(1);
        }
    };
    let mut out = BufWriter::new(out_file);

    let mut rng_state = cfg.seed;
    let mut total_samples = 0usize;

    for g in 0..cfg.games {
        let mut board = Board::startpos();
        let mut tt = TT::new(16);
        let mut game_positions: Vec<String> = Vec::new();
        let mut ply = 0usize;

        let result = loop {
            if let Some(r) = game_result_if_terminal(&mut board, ply, cfg.max_plies) {
                break r;
            }

            tt.bump_generation();
            let mut mv = pick_move(&board, cfg.depth, &tt);

            // Small stochasticity for data diversity: sometimes pick a random legal move.
            if xorshift64(&mut rng_state) % 100 < 8 {
                let legal = generate_legal_moves(&mut board);
                if !legal.is_empty() {
                    let idx = (xorshift64(&mut rng_state) as usize) % legal.len();
                    mv = legal[idx];
                }
            }

            if mv.is_none() {
                break 0.5;
            }

            board.make_move(mv);
            ply += 1;

            // Keep only quiet positions (not in check, no capture/promo move).
            if ply % cfg.sample_every == 0 && !mv.is_capture() && !mv.is_promotion() && !board.in_check() {
                game_positions.push(board_to_fen4(&board));
            }
        };

        let tag = result_tag(result);
        for fen4 in &game_positions {
            let line = format!("{} c9 \"{}\";\n", fen4, tag);
            if let Err(e) = out.write_all(line.as_bytes()) {
                eprintln!("Write error: {}", e);
                std::process::exit(1);
            }
        }

        total_samples += game_positions.len();

        if (g + 1) % 10 == 0 || g + 1 == cfg.games {
            println!(
                "games {:6}/{:6} | samples {:10} | last_result {}",
                g + 1,
                cfg.games,
                total_samples,
                tag
            );
        }
    }

    if let Err(e) = out.flush() {
        eprintln!("Flush error: {}", e);
        std::process::exit(1);
    }

    println!("Done. Wrote {} samples to {}", total_samples, cfg.output);
}
