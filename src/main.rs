mod bitboard;
mod board;
mod eval;
mod movegen;
mod movesort;
mod search;
mod time_mgmt;
mod tt;
mod types;
mod uci;

fn main() {
    uci::uci_loop();
}
