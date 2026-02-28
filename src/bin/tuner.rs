use rayon::prelude::*;
use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader};

use vibechess::board::{init_zobrist, Board};
use vibechess::eval_params::{EvalParams, NUM_PARAMS};
use vibechess::tuner_eval::evaluate_with_trace;

#[derive(Clone)]
struct Sample {
    board: Board,
    result: f64,
}

#[derive(Debug, Clone)]
struct Config {
    input: String,
    epochs: usize,
    lr: f64,
    k_min: f64,
    k_max: f64,
    k_iters: usize,
    threads: Option<usize>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            input: String::new(),
            epochs: 2000,
            lr: 1.0,
            k_min: 0.5,
            k_max: 3.0,
            k_iters: 20,
            threads: None,
        }
    }
}

fn usage() {
    eprintln!(
        "Usage: tuner --input <epd_file> [--epochs N] [--lr X] [--k-min X] [--k-max X] [--k-iters N] [--threads N]"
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
            "--input" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value for --input".to_string());
                }
                cfg.input = args[i].clone();
            }
            "--epochs" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value for --epochs".to_string());
                }
                cfg.epochs = args[i]
                    .parse::<usize>()
                    .map_err(|_| "Invalid --epochs".to_string())?;
            }
            "--lr" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value for --lr".to_string());
                }
                cfg.lr = args[i]
                    .parse::<f64>()
                    .map_err(|_| "Invalid --lr".to_string())?;
            }
            "--k-min" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value for --k-min".to_string());
                }
                cfg.k_min = args[i]
                    .parse::<f64>()
                    .map_err(|_| "Invalid --k-min".to_string())?;
            }
            "--k-max" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value for --k-max".to_string());
                }
                cfg.k_max = args[i]
                    .parse::<f64>()
                    .map_err(|_| "Invalid --k-max".to_string())?;
            }
            "--k-iters" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value for --k-iters".to_string());
                }
                cfg.k_iters = args[i]
                    .parse::<usize>()
                    .map_err(|_| "Invalid --k-iters".to_string())?;
            }
            "--threads" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value for --threads".to_string());
                }
                cfg.threads = Some(
                    args[i]
                        .parse::<usize>()
                        .map_err(|_| "Invalid --threads".to_string())?,
                );
            }
            _ => {
                return Err(format!("Unknown argument: {}", args[i]));
            }
        }
        i += 1;
    }

    if cfg.input.is_empty() {
        return Err("--input is required".to_string());
    }

    if cfg.k_min <= 0.0 || cfg.k_max <= 0.0 || cfg.k_min >= cfg.k_max {
        return Err("Invalid K bounds; require 0 < k-min < k-max".to_string());
    }

    Ok(cfg)
}

fn parse_result(line: &str) -> Option<f64> {
    if line.contains("\"1-0\"") || line.contains(" 1-0") || line.contains("[1.0]") {
        return Some(1.0);
    }
    if line.contains("\"0-1\"") || line.contains(" 0-1") || line.contains("[0.0]") {
        return Some(0.0);
    }
    if line.contains("1/2-1/2") || line.contains("[0.5]") {
        return Some(0.5);
    }
    None
}

fn parse_epd_board(line: &str) -> Option<Board> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 4 {
        return None;
    }

    let fen4 = format!("{} {} {} {}", tokens[0], tokens[1], tokens[2], tokens[3]);
    let fen = format!("{} 0 1", fen4);
    Some(Board::from_fen(&fen))
}

fn load_dataset(path: &str) -> Result<Vec<Sample>, String> {
    let f = File::open(path).map_err(|e| format!("Failed to open {}: {}", path, e))?;
    let rdr = BufReader::new(f);

    let mut out = Vec::new();

    for (line_no, line_res) in rdr.lines().enumerate() {
        let line = line_res.map_err(|e| format!("I/O error on line {}: {}", line_no + 1, e))?;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let result = match parse_result(line) {
            Some(v) => v,
            None => continue,
        };

        let board = match parse_epd_board(line) {
            Some(b) => b,
            None => continue,
        };

        out.push(Sample { board, result });
    }

    if out.is_empty() {
        return Err("Dataset is empty or no valid labeled lines found".to_string());
    }

    Ok(out)
}

#[inline(always)]
fn sigmoid(eval_cp: f64, k: f64) -> f64 {
    1.0 / (1.0 + 10f64.powf(-k * eval_cp / 400.0))
}

fn mse_for_k(samples: &[Sample], params: &EvalParams, k: f64) -> f64 {
    let sum = samples
        .par_iter()
        .map(|s| {
            let (ev, _) = evaluate_with_trace(&s.board, params);
            let p = sigmoid(ev, k);
            let d = p - s.result;
            d * d
        })
        .sum::<f64>();

    sum / samples.len() as f64
}

fn tune_k(samples: &[Sample], params: &EvalParams, k_min: f64, k_max: f64, iters: usize) -> f64 {
    let gr = (5.0f64.sqrt() - 1.0) / 2.0;
    let mut a = k_min;
    let mut b = k_max;
    let mut c = b - gr * (b - a);
    let mut d = a + gr * (b - a);

    let mut fc = mse_for_k(samples, params, c);
    let mut fd = mse_for_k(samples, params, d);

    for _ in 0..iters {
        if fc < fd {
            b = d;
            d = c;
            fd = fc;
            c = b - gr * (b - a);
            fc = mse_for_k(samples, params, c);
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + gr * (b - a);
            fd = mse_for_k(samples, params, d);
        }
    }

    (a + b) * 0.5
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

    if let Some(t) = cfg.threads {
        let _ = rayon::ThreadPoolBuilder::new().num_threads(t).build_global();
    }

    vibechess::magic::init_magics();
    vibechess::bitboard::init_tables();
    init_zobrist();
    vibechess::search::init_lmr();

    let samples = match load_dataset(&cfg.input) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed loading dataset: {}", e);
            std::process::exit(1);
        }
    };

    println!("Loaded {} labeled positions", samples.len());

    let mut params_vec = EvalParams::default().to_vec();
    let default_vec = EvalParams::default().to_vec();
    let tunable_mask = EvalParams::default().tunable_mask();

    if params_vec.len() != NUM_PARAMS {
        eprintln!("Internal error: expected {} params, got {}", NUM_PARAMS, params_vec.len());
        std::process::exit(1);
    }

    let mut k = tune_k(
        &samples,
        &EvalParams::from_vec(&params_vec),
        cfg.k_min,
        cfg.k_max,
        cfg.k_iters,
    );
    println!("Initial K: {:.6}", k);

    let mut m = vec![0.0f64; NUM_PARAMS];
    let mut v = vec![0.0f64; NUM_PARAMS];

    let beta1 = 0.9;
    let beta2 = 0.999;
    let eps = 1e-8;

    let mut beta1_pow = 1.0f64;
    let mut beta2_pow = 1.0f64;

    for epoch in 1..=cfg.epochs {
        if epoch % 100 == 0 {
            k = tune_k(
                &samples,
                &EvalParams::from_vec(&params_vec),
                cfg.k_min,
                cfg.k_max,
                cfg.k_iters,
            );
        }

        let params = EvalParams::from_vec(&params_vec);

        let (mut grads, mse_sum) = samples
            .par_iter()
            .fold(
                || (vec![0.0f64; NUM_PARAMS], 0.0f64),
                |mut acc, sample| {
                    let (eval_cp, trace) = evaluate_with_trace(&sample.board, &params);
                    let sig = sigmoid(eval_cp, k);
                    let err = sig - sample.result;
                    let loss_grad = 2.0 * err * sig * (1.0 - sig) * k * std::f64::consts::LN_10 / 400.0;

                    for (idx, coeff) in &trace.coeffs {
                        acc.0[*idx] += loss_grad * *coeff;
                    }

                    acc.1 += err * err;
                    acc
                },
            )
            .reduce(
                || (vec![0.0f64; NUM_PARAMS], 0.0f64),
                |mut a, b| {
                    for i in 0..NUM_PARAMS {
                        a.0[i] += b.0[i];
                    }
                    a.1 += b.1;
                    a
                },
            );

        let n = samples.len() as f64;
        let mse = mse_sum / n;
        for g in &mut grads {
            *g /= n;
        }

        // Gradient clipping by global norm.
        let mut grad_norm_sq = 0.0;
        for g in &grads {
            grad_norm_sq += g * g;
        }
        let grad_norm = grad_norm_sq.sqrt();
        let max_norm = 10_000.0;
        if grad_norm > max_norm {
            let scale = max_norm / grad_norm;
            for g in &mut grads {
                *g *= scale;
            }
        }

        beta1_pow *= beta1;
        beta2_pow *= beta2;

        for i in 0..NUM_PARAMS {
            if !tunable_mask[i] {
                params_vec[i] = default_vec[i];
                continue;
            }

            let g = grads[i];
            m[i] = beta1 * m[i] + (1.0 - beta1) * g;
            v[i] = beta2 * v[i] + (1.0 - beta2) * g * g;

            let m_hat = m[i] / (1.0 - beta1_pow);
            let v_hat = v[i] / (1.0 - beta2_pow);

            let step = cfg.lr * m_hat / (v_hat.sqrt() + eps);
            params_vec[i] -= step;
        }

        // Hard restore pinned params.
        for i in 0..NUM_PARAMS {
            if !tunable_mask[i] {
                params_vec[i] = default_vec[i];
            }
        }

        if epoch % 50 == 0 || epoch == 1 {
            println!(
                "epoch {:4} | mse {:.8} | k {:.6} | grad_norm {:.3}",
                epoch, mse, k, grad_norm
            );
        }
    }

    let tuned = EvalParams::from_vec(&params_vec);

    println!("\n// ===== Tuned parameters =====");
    println!("{}", tuned.emit_rust_code());
}
