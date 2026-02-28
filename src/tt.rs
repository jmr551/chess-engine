use crate::types::*;
use std::sync::atomic::{AtomicU64, Ordering};

pub const TT_FLAG_EXACT: u8 = 0;
pub const TT_FLAG_ALPHA: u8 = 1; // upper bound (failed low)
pub const TT_FLAG_BETA: u8 = 2;  // lower bound (failed high)

/// Atomic TT entry: two u64s for lock-free concurrent access.
/// key_xor = real_key ^ data (for integrity verification on read)
/// data packs: generation(6) | flag(2) | best_move(32) | score(16) | depth(8)
struct AtomicEntry {
    key_xor: AtomicU64,
    data: AtomicU64,
}

impl AtomicEntry {
    fn new() -> Self {
        AtomicEntry {
            key_xor: AtomicU64::new(0),
            data: AtomicU64::new(0),
        }
    }
}

/// Pack entry fields into a single u64.
/// Layout (LSB to MSB): depth(8) | score(16) | best_move(32) | flag(2) | generation(6)
#[inline(always)]
fn pack_data(depth: i8, score: i16, best_move: Move, flag: u8, generation: u8) -> u64 {
    let d = (depth as u8) as u64;
    let s = (score as u16) as u64;
    let m = best_move.0 as u64;
    let f = (flag & 0x3) as u64;
    let g = (generation & 0x3F) as u64;
    d | (s << 8) | (m << 24) | (f << 56) | (g << 58)
}

/// Unpack a data u64 into (depth, score, best_move, flag, generation).
#[inline(always)]
fn unpack_data(data: u64) -> (i8, i16, Move, u8, u8) {
    let depth = data as u8 as i8;
    let score = (data >> 8) as u16 as i16;
    let best_move = Move((data >> 24) as u32 & 0xFFFFFFFF);
    let flag = ((data >> 56) & 0x3) as u8;
    let generation = ((data >> 58) & 0x3F) as u8;
    (depth, score, best_move, flag, generation)
}

pub struct TT {
    table: Vec<AtomicEntry>,
    mask: usize,
    pub generation: u8,
}

// Safety: AtomicEntry uses AtomicU64 which is Send+Sync.
// We only access through atomic operations.
unsafe impl Send for TT {}
unsafe impl Sync for TT {}

impl TT {
    pub fn new(size_mb: usize) -> Self {
        // Each entry = 2 * 8 = 16 bytes
        let num_entries = (size_mb * 1024 * 1024) / 16;
        let num_entries = num_entries.next_power_of_two() / 2;
        let mut table = Vec::with_capacity(num_entries);
        for _ in 0..num_entries {
            table.push(AtomicEntry::new());
        }
        TT {
            table,
            mask: num_entries - 1,
            generation: 0,
        }
    }

    /// Increment generation counter (call at start of each new search)
    pub fn new_search(&self) {
        // Note: generation is only mutated by main thread before search starts,
        // so this is safe even though &self. We use interior mutability pattern
        // via a separate atomic for the generation.
    }

    /// Increment generation - called only from main thread
    pub fn bump_generation(&mut self) {
        self.generation = self.generation.wrapping_add(1) & 0x3F;
    }

    #[inline(always)]
    fn index(&self, key: u64) -> usize {
        (key as usize) & self.mask
    }

    /// Returns (can_cutoff, score, best_move) if position found in TT.
    pub fn probe(&self, key: u64, depth: i32, alpha: i32, beta: i32) -> Option<(bool, i16, Move)> {
        let idx = self.index(key);
        let entry = &self.table[idx];
        let data = entry.data.load(Ordering::Relaxed);
        let key_xor = entry.key_xor.load(Ordering::Relaxed);

        // Verify integrity: key_xor ^ data should equal the original key
        if key_xor ^ data != key {
            return None;
        }

        let (e_depth, score, best_move, flag, _gen) = unpack_data(data);

        if e_depth as i32 >= depth {
            let can_cut = match flag {
                TT_FLAG_EXACT => true,
                TT_FLAG_ALPHA => (score as i32) <= alpha,
                TT_FLAG_BETA => (score as i32) >= beta,
                _ => false,
            };
            return Some((can_cut, score, best_move));
        }
        Some((false, 0, best_move))
    }

    /// Full probe returning (can_cutoff, score, best_move, depth, flag)
    pub fn probe_full(&self, key: u64, depth: i32, alpha: i32, beta: i32) -> Option<(bool, i16, Move, i32, u8)> {
        let idx = self.index(key);
        let entry = &self.table[idx];
        let data = entry.data.load(Ordering::Relaxed);
        let key_xor = entry.key_xor.load(Ordering::Relaxed);

        if key_xor ^ data != key {
            return None;
        }

        let (e_depth, score, best_move, flag, _gen) = unpack_data(data);
        let entry_depth = e_depth as i32;

        if entry_depth >= depth {
            let can_cut = match flag {
                TT_FLAG_EXACT => true,
                TT_FLAG_ALPHA => (score as i32) <= alpha,
                TT_FLAG_BETA => (score as i32) >= beta,
                _ => false,
            };
            return Some((can_cut, score, best_move, entry_depth, flag));
        }
        Some((false, score, best_move, entry_depth, flag))
    }

    /// Store an entry. Now takes &self for shared concurrent access.
    pub fn store(&self, key: u64, depth: i32, score: i16, best_move: Move, flag: u8) {
        let idx = self.index(key);
        let entry = &self.table[idx];
        let old_data = entry.data.load(Ordering::Relaxed);
        let old_key_xor = entry.key_xor.load(Ordering::Relaxed);
        let old_key = old_key_xor ^ old_data;

        let (old_depth, _, _, old_flag, old_gen) = unpack_data(old_data);

        // Replace if:
        // 1. Different position (collision)
        // 2. Same position with deeper/equal search
        // 3. Old generation entry (stale from previous search)
        // 4. Exact score replacing non-exact at comparable depth
        let replace = old_key != key
            || old_gen != self.generation
            || depth as i8 >= old_depth
            || (flag == TT_FLAG_EXACT && old_flag != TT_FLAG_EXACT
                && depth as i8 >= old_depth - 3);

        if replace {
            let data = pack_data(depth as i8, score, best_move, flag, self.generation);
            entry.data.store(data, Ordering::Relaxed);
            entry.key_xor.store(key ^ data, Ordering::Relaxed);
        }
    }

    /// Returns hashfull in permill (0-1000)
    pub fn hashfull(&self) -> u32 {
        let sample = 1000.min(self.table.len());
        let mut used = 0u32;
        for i in 0..sample {
            let data = self.table[i].data.load(Ordering::Relaxed);
            let (depth, _, _, _, gen) = unpack_data(data);
            if depth as i8 >= 0 && gen == self.generation {
                used += 1;
            }
        }
        used * 1000 / sample as u32
    }

    pub fn clear(&self) {
        for entry in self.table.iter() {
            entry.key_xor.store(0, Ordering::Relaxed);
            entry.data.store(0, Ordering::Relaxed);
        }
    }
}
