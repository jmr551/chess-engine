use crate::types::*;

pub const TT_FLAG_EXACT: u8 = 0;
pub const TT_FLAG_ALPHA: u8 = 1; // upper bound (failed low)
pub const TT_FLAG_BETA: u8 = 2;  // lower bound (failed high)

#[derive(Clone, Copy)]
pub struct TTEntry {
    pub key: u64,
    pub depth: i8,
    pub score: i16,
    pub best_move: Move,
    pub flag: u8,
    pub generation: u8,
}

impl Default for TTEntry {
    fn default() -> Self {
        TTEntry {
            key: 0,
            depth: -1,
            score: 0,
            best_move: Move::NONE,
            flag: 0,
            generation: 0,
        }
    }
}

pub struct TT {
    table: Vec<TTEntry>,
    mask: usize,
    pub generation: u8,
}

impl TT {
    pub fn new(size_mb: usize) -> Self {
        let entry_size = std::mem::size_of::<TTEntry>();
        let num_entries = (size_mb * 1024 * 1024) / entry_size;
        let num_entries = num_entries.next_power_of_two() / 2;
        TT {
            table: vec![TTEntry::default(); num_entries],
            mask: num_entries - 1,
            generation: 0,
        }
    }

    /// Increment generation counter (call at start of each new search)
    pub fn new_search(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    #[inline(always)]
    fn index(&self, key: u64) -> usize {
        (key as usize) & self.mask
    }

    /// Returns (can_cutoff, score, best_move) if position found in TT.
    pub fn probe(&self, key: u64, depth: i32, alpha: i32, beta: i32) -> Option<(bool, i16, Move)> {
        let idx = self.index(key);
        let entry = &self.table[idx];
        if entry.key == key {
            let best_move = entry.best_move;
            if entry.depth as i32 >= depth {
                let score = entry.score;
                let can_cut = match entry.flag {
                    TT_FLAG_EXACT => true,
                    TT_FLAG_ALPHA => (score as i32) <= alpha,
                    TT_FLAG_BETA => (score as i32) >= beta,
                    _ => false,
                };
                return Some((can_cut, score, best_move));
            }
            return Some((false, 0, best_move));
        }
        None
    }

    /// Full probe returning (can_cutoff, score, best_move, depth, flag)
    pub fn probe_full(&self, key: u64, depth: i32, alpha: i32, beta: i32) -> Option<(bool, i16, Move, i32, u8)> {
        let idx = self.index(key);
        let entry = &self.table[idx];
        if entry.key == key {
            let best_move = entry.best_move;
            let entry_depth = entry.depth as i32;
            let flag = entry.flag;
            if entry_depth >= depth {
                let score = entry.score;
                let can_cut = match flag {
                    TT_FLAG_EXACT => true,
                    TT_FLAG_ALPHA => (score as i32) <= alpha,
                    TT_FLAG_BETA => (score as i32) >= beta,
                    _ => false,
                };
                return Some((can_cut, score, best_move, entry_depth, flag));
            }
            return Some((false, entry.score, best_move, entry_depth, flag));
        }
        None
    }

    pub fn store(&mut self, key: u64, depth: i32, score: i16, best_move: Move, flag: u8) {
        let idx = self.index(key);
        let entry = &mut self.table[idx];

        // Replace if:
        // 1. Different position (collision)
        // 2. Same position with deeper/equal search
        // 3. Old generation entry (stale from previous search)
        // 4. Exact score replacing non-exact at comparable depth
        let replace = entry.key != key
            || entry.generation != self.generation
            || depth as i8 >= entry.depth
            || (flag == TT_FLAG_EXACT && entry.flag != TT_FLAG_EXACT
                && depth as i8 >= entry.depth - 3);

        if replace {
            entry.key = key;
            entry.depth = depth as i8;
            entry.score = score;
            entry.best_move = best_move;
            entry.flag = flag;
            entry.generation = self.generation;
        }
    }

    /// Returns hashfull in permill (0-1000)
    pub fn hashfull(&self) -> u32 {
        let sample = 1000.min(self.table.len());
        let mut used = 0u32;
        for i in 0..sample {
            if self.table[i].depth >= 0 && self.table[i].generation == self.generation {
                used += 1;
            }
        }
        used * 1000 / sample as u32
    }

    pub fn clear(&mut self) {
        for entry in self.table.iter_mut() {
            *entry = TTEntry::default();
        }
        self.generation = 0;
    }
}
