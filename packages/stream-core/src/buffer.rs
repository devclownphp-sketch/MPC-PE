use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use bytes::Bytes;

use crate::container_probe::{PINNED_HEAD_BYTES, PINNED_TAIL_BYTES};

pub const MAX_BACK_CUSHION_BYTES: u64 = 64 * 1024 * 1024;

pub fn compute_pinned_chunks(
    total: u64,
    chunk_size: u64,
    max_buffer_bytes: u64,
) -> (Vec<u64>, Vec<u64>) {
    if total == 0 {
        return (Vec::new(), Vec::new());
    }
    let csz = chunk_size.max(1);
    let max_idx = (total - 1) / csz;
    let total_chunks = max_idx.saturating_add(1);
    let max_cache_chunks = (max_buffer_bytes / csz).max(1);

    let head_budget = PINNED_HEAD_BYTES.min(max_buffer_bytes / 4).max(csz);
    let tail_budget = PINNED_TAIL_BYTES.min(max_buffer_bytes / 8).max(csz);

    let head_count = head_budget
        .div_ceil(csz)
        .min(total_chunks)
        .min(max_cache_chunks);
    let head: Vec<u64> = (0..head_count).collect();

    if head_count >= total_chunks || max_cache_chunks <= 1 {
        return (head, Vec::new());
    }

    let remaining_slots = max_cache_chunks.saturating_sub(head_count);
    if remaining_slots == 0 {
        return (head, Vec::new());
    }

    let tail_byte_start = total.saturating_sub(tail_budget);
    let mut tail_first = tail_byte_start / csz;
    if tail_first < head_count {
        tail_first = head_count;
    }
    let tail_max_count = max_idx.saturating_sub(tail_first).saturating_add(1);
    if tail_max_count > remaining_slots {
        tail_first = max_idx.saturating_sub(remaining_slots.saturating_sub(1));
    }
    let tail: Vec<u64> = (tail_first..=max_idx).collect();
    (head, tail)
}

struct CacheEntry {
    data: Bytes,
    last_access_seq: u64,
}

pub struct BoundedChunkCache {
    chunk_size: u64,
    max_bytes: u64,
    current_bytes: u64,
    next_seq: u64,
    chunks: HashMap<u64, CacheEntry>,
    sorted_indices: BTreeSet<u64>,
    lru_order: BTreeMap<u64, u64>,
    pinned_chunks: HashSet<u64>,
}

impl BoundedChunkCache {
    pub fn new(chunk_size: u64, max_bytes: u64) -> Self {
        let safe_chunk = chunk_size.max(64 * 1024);
        let safe_max = max_bytes.max(safe_chunk);
        Self {
            chunk_size: safe_chunk,
            max_bytes: safe_max,
            current_bytes: 0,
            next_seq: 0,
            chunks: HashMap::new(),
            sorted_indices: BTreeSet::new(),
            lru_order: BTreeMap::new(),
            pinned_chunks: HashSet::new(),
        }
    }

    pub fn chunk_size(&self) -> u64 {
        self.chunk_size
    }

    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    pub fn current_bytes(&self) -> u64 {
        self.current_bytes
    }

    pub fn pin_chunk(&mut self, index: u64) {
        self.pinned_chunks.insert(index);
    }

    pub fn is_pinned(&self, index: u64) -> bool {
        self.pinned_chunks.contains(&index)
    }

    pub fn is_range_pinned(&self, first_chunk: u64, last_chunk: u64) -> bool {
        if first_chunk > last_chunk {
            return true;
        }
        (first_chunk..=last_chunk).all(|idx| self.pinned_chunks.contains(&idx))
    }

    pub fn back_cushion_chunks(&self) -> u64 {
        let cushion_bytes = MAX_BACK_CUSHION_BYTES.min(self.max_bytes / 16);
        let csz = self.chunk_size.max(1);
        (cushion_bytes / csz).max(1)
    }

    pub fn get_chunk(&mut self, index: u64) -> Option<Bytes> {
        let new_seq = self.alloc_seq();
        let entry = self.chunks.get_mut(&index)?;
        let old_seq = entry.last_access_seq;
        entry.last_access_seq = new_seq;
        let data = entry.data.clone();
        self.lru_order.remove(&old_seq);
        self.lru_order.insert(new_seq, index);
        Some(data)
    }

    pub fn contains_chunk(&self, index: u64) -> bool {
        self.chunks.contains_key(&index)
    }

    pub fn is_range_cached(&self, first_chunk: u64, last_chunk: u64) -> bool {
        if first_chunk > last_chunk {
            return true;
        }
        for idx in first_chunk..=last_chunk {
            if !self.chunks.contains_key(&idx) {
                return false;
            }
        }
        true
    }

    pub fn next_uncached_skipping(
        &self,
        start_chunk: u64,
        max_chunk: u64,
        inflight: &HashSet<u64>,
    ) -> Option<u64> {
        if start_chunk > max_chunk {
            return None;
        }
        let mut expected = start_chunk;
        for &idx in self.sorted_indices.range(start_chunk..=max_chunk) {
            while expected < idx {
                if !inflight.contains(&expected) {
                    return Some(expected);
                }
                expected = expected.saturating_add(1);
            }
            if expected == idx {
                expected = expected.saturating_add(1);
            }
        }
        while expected <= max_chunk {
            if !inflight.contains(&expected) {
                return Some(expected);
            }
            if expected == u64::MAX {
                break;
            }
            expected = expected.saturating_add(1);
        }
        None
    }

    pub fn ahead_bytes_from(&self, playhead_byte: u64) -> u64 {
        let csz = self.chunk_size.max(1);
        let playhead_chunk = playhead_byte / csz;
        let first_ahead = playhead_chunk.saturating_add(1);
        let pin_skip_after = playhead_chunk.saturating_add(16);

        let mut ahead_bytes = 0u64;
        for &idx in self.sorted_indices.range(first_ahead..) {
            if self.pinned_chunks.contains(&idx) && idx > pin_skip_after {
                continue;
            }
            if let Some(entry) = self.chunks.get(&idx) {
                ahead_bytes = ahead_bytes.saturating_add(entry.data.len() as u64);
            }
        }
        ahead_bytes
    }

    pub fn evict_past_window(&mut self, min_keep_chunk: u64) {
        if min_keep_chunk == 0 {
            return;
        }
        let stale: Vec<u64> = self
            .sorted_indices
            .range(..min_keep_chunk)
            .copied()
            .filter(|idx| !self.pinned_chunks.contains(idx))
            .collect();
        for idx in stale {
            self.remove_entry(idx);
        }
    }

    pub fn insert_chunk(&mut self, index: u64, data: Bytes) {
        let len = data.len() as u64;
        if len > self.max_bytes {
            return;
        }
        self.remove_entry(index);
        while self.current_bytes.saturating_add(len) > self.max_bytes {
            if !self.evict_one_lru() {
                break;
            }
        }
        let seq = self.alloc_seq();
        self.chunks.insert(
            index,
            CacheEntry {
                data,
                last_access_seq: seq,
            },
        );
        self.sorted_indices.insert(index);
        self.lru_order.insert(seq, index);
        self.current_bytes = self.current_bytes.saturating_add(len);
    }

    pub fn clear(&mut self) {
        self.chunks.clear();
        self.sorted_indices.clear();
        self.lru_order.clear();
        self.current_bytes = 0;
    }

    pub fn reconfigure(&mut self, chunk_size: u64, max_bytes: u64) {
        self.chunk_size = chunk_size.max(1024);
        self.max_bytes = max_bytes.max(self.chunk_size);
        self.shrink_to(self.max_bytes);
    }

    pub fn shrink_to(&mut self, target_bytes: u64) {
        while self.current_bytes > target_bytes {
            if !self.evict_one_lru() {
                break;
            }
        }
    }

    fn alloc_seq(&mut self) -> u64 {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        seq
    }

    fn remove_entry(&mut self, index: u64) {
        if let Some(removed) = self.chunks.remove(&index) {
            self.current_bytes = self.current_bytes.saturating_sub(removed.data.len() as u64);
            self.lru_order.remove(&removed.last_access_seq);
            self.sorted_indices.remove(&index);
        }
    }

    fn evict_one_lru(&mut self) -> bool {
        let target_idx = self
            .lru_order
            .values()
            .copied()
            .find(|idx| !self.pinned_chunks.contains(idx))
            .or_else(|| self.lru_order.values().next().copied());
        let Some(idx) = target_idx else {
            return false;
        };
        self.remove_entry(idx);
        true
    }
}
