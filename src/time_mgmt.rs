use crate::types::*;
use std::time::Instant;

#[derive(Clone)]
pub struct TimeControl {
    pub start: Instant,
    pub allocated_ms: u64,
    pub max_ms: u64,
    pub infinite: bool,
    pub max_depth: i32,
}

impl TimeControl {
    pub fn new() -> Self {
        TimeControl {
            start: Instant::now(),
            allocated_ms: 5000,
            max_ms: 10000,
            infinite: false,
            max_depth: MAX_DEPTH,
        }
    }

    pub fn from_go(
        depth: Option<i32>,
        movetime: Option<u64>,
        wtime: Option<u64>,
        btime: Option<u64>,
        winc: Option<u64>,
        binc: Option<u64>,
        movestogo: Option<u64>,
        infinite: bool,
        side: Color,
    ) -> Self {
        let mut tc = TimeControl::new();
        tc.start = Instant::now();
        tc.infinite = infinite;

        if let Some(d) = depth {
            tc.max_depth = d;
            tc.infinite = true;
            return tc;
        }

        if infinite {
            tc.allocated_ms = u64::MAX / 2;
            tc.max_ms = u64::MAX / 2;
            return tc;
        }

        if let Some(mt) = movetime {
            tc.allocated_ms = mt.saturating_sub(50);
            tc.max_ms = mt.saturating_sub(10);
            return tc;
        }

        // Time control with wtime/btime
        let (time, inc) = if side == WHITE {
            (wtime.unwrap_or(60000), winc.unwrap_or(0))
        } else {
            (btime.unwrap_or(60000), binc.unwrap_or(0))
        };

        let moves_to_go = movestogo.unwrap_or_else(|| {
            // Estimate moves to go based on remaining time
            // More time = more conservative (assume more moves left)
            if time > 60000 { 30 } else if time > 20000 { 25 } else if time > 5000 { 20 } else { 15 }
        });

        // Base allocation: time / moves_to_go + most of the increment
        let base = time / moves_to_go.max(1);
        let inc_bonus = inc * 3 / 4;
        let target = base + inc_bonus;

        // Soft limit: don't use more than this on a "normal" move
        let soft = target.max(50);

        // Hard limit: absolute max (never use more than ~25% of remaining time)
        // but at least 2x the soft limit to allow deeper searches on important moves
        let hard_cap = (time / 4).max(50).min(time.saturating_sub(100));
        let hard = soft.min(hard_cap).max(50);

        // Allow up to 2.5x soft limit for hard stop, capped by remaining time
        let hard_max = (soft * 5 / 2).min(hard_cap);

        tc.allocated_ms = hard;
        tc.max_ms = hard_max;
        tc
    }

    #[inline(always)]
    pub fn elapsed_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    /// Soft stop with best move stability factor.
    /// `bm_stability` = number of consecutive iterations with same best move (0 = just changed)
    pub fn should_stop_with_stability(&self, bm_stability: u32) -> bool {
        if self.infinite {
            return false;
        }
        let elapsed = self.elapsed_ms();
        // Scale soft limit based on best move stability:
        // If best move is very stable (5+ iterations), stop at 60% of soft limit
        // If best move just changed, use 120% of soft limit
        let factor = match bm_stability {
            0 => 120,
            1 => 110,
            2 => 100,
            3 => 90,
            4 => 80,
            _ => 60,
        };
        elapsed * 100 >= self.allocated_ms * factor
    }

    /// Soft stop: called between iterations, determines if we start a new iteration
    #[inline(always)]
    pub fn should_stop(&self) -> bool {
        if self.infinite {
            return false;
        }
        self.elapsed_ms() >= self.allocated_ms
    }

    /// Hard stop: called during search, immediately abort if exceeded
    #[inline(always)]
    pub fn hard_stop(&self) -> bool {
        if self.infinite {
            return false;
        }
        self.elapsed_ms() >= self.max_ms
    }
}
