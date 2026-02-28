use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::board::Board;
use crate::search::{iterative_deepening, SearchInfo};
use crate::time_mgmt::TimeControl;
use crate::tt::TT;
use crate::types::Move;

/// Shared stop flag for all threads.
pub static STOP: AtomicBool = AtomicBool::new(false);

/// Result from the main thread's search.
pub struct SearchResult {
    pub best_move: Move,
}

/// Run a Lazy SMP search with `num_threads` threads.
/// Thread 0 is the "main" thread that prints info and controls time.
/// Helper threads search with alternating depth offsets for diversification.
pub fn smp_search(
    board: &Board,
    tc: TimeControl,
    tt: &TT,
    num_threads: usize,
) -> SearchResult {
    STOP.store(false, Ordering::SeqCst);

    let num_threads = num_threads.max(1);

    if num_threads == 1 {
        // Single-threaded: just run directly (no spawning overhead)
        let mut b = board.clone();
        let mut info = SearchInfo::new();
        info.tc = tc;
        iterative_deepening(&mut b, &mut info, tt);
        return SearchResult {
            best_move: info.best_move,
        };
    }

    let result = Arc::new(std::sync::Mutex::new(Move::NONE));
    let result_clone = result.clone();

    std::thread::scope(|s| {
        // Spawn helper threads first (indices 1..num_threads)
        for tid in 1..num_threads {
            let mut b = board.clone();
            let mut tc_helper = tc.clone();
            // Helpers don't manage time themselves — they rely on the shared STOP flag
            tc_helper.infinite = true;
            tc_helper.max_depth = tc.max_depth;

            s.spawn(move || {
                let mut info = SearchInfo::new();
                info.tc = tc_helper;
                // Depth offset for diversification: helpers search at slightly varied depths
                // This is achieved by the SMP depth offset in iterative_deepening
                info.smp_thread_id = tid;
                iterative_deepening(&mut b, &mut info, tt);
            });
        }

        // Main thread (tid 0): runs search, prints info, controls time
        {
            let mut b = board.clone();
            let mut info = SearchInfo::new();
            info.tc = tc;
            info.smp_thread_id = 0;
            iterative_deepening(&mut b, &mut info, tt);

            // Signal all helpers to stop
            STOP.store(true, Ordering::SeqCst);

            *result_clone.lock().unwrap() = info.best_move;
        }
        // scope end: waits for all threads to join
    });

    let best_move = *result.lock().unwrap();
    SearchResult { best_move }
}
