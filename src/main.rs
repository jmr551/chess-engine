mod bitboard;
mod board;
mod magic;
mod eval;
mod movegen;
mod movesort;
mod search;
mod threads;
mod time_mgmt;
mod tt;
mod types;
mod uci;

fn main() {
    uci::uci_loop();
}
