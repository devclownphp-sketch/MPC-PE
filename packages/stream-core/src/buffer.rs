use std::collections::{HashMap, HashSet, VecDeque};

use bytes::Bytes;

pub struct BoundedChunkCache {
    chunk_size: u64,
    max_bytes: u64,
    current_bytes: u64,
    chunks: HashMap<u64, Bytes>,
    lru_order: VecDeque<u64>,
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
            chunks: HashMap::new(),
            lru_order: VecDeque::new(),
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

    pub fn get_chunk(&mut self, index: u64) -> Option<Bytes> {
        let data = self.chunks.get(&index)?.clone();
        self.touch(index);
        Some(data)
    }

    pub fn contains_chunk(&self, index: u64) -> bool {
        self.chunks.contains_key(&index)
    }

    pub fn ahead_bytes_from(&self, playhead_byte: u64) -> u64 {
        let csz = self.chunk_size.max(1);
        let playhead_chunk = playhead_byte / csz;

        let mut ahead_bytes = 0u64;
        for (&idx, chunk) in &self.chunks {
            let len = chunk.len() as u64;
            if idx > playhead_chunk {
                if self.pinned_chunks.contains(&idx) && idx > playhead_chunk.saturating_add(16) {
                    continue;
                }
                ahead_bytes = ahead_bytes.saturating_add(len);
            }
        }
        ahead_bytes
    }

    pub fn evict_past_window(&mut self, min_keep_chunk: u64) {
        if min_keep_chunk == 0 {
            return;
        }
        let stale: Vec<u64> = self
            .chunks
            .keys()
            .copied()
            .filter(|&idx| idx < min_keep_chunk && !self.pinned_chunks.contains(&idx))
            .collect();
        for idx in stale {
            if let Some(removed) = self.chunks.remove(&idx) {
                self.current_bytes = self.current_bytes.saturating_sub(removed.len() as u64);
            }
            self.lru_order.retain(|&x| x != idx);
        }
    }

    pub fn insert_chunk(&mut self, index: u64, data: Bytes) {
        let len = data.len() as u64;
        if len > self.max_bytes {
            return;
        }
        if let Some(prev) = self.chunks.remove(&index) {
            self.current_bytes = self.current_bytes.saturating_sub(prev.len() as u64);
        }
        let mut scanned = 0usize;
        while self.current_bytes.saturating_add(len) > self.max_bytes {
            let Some(evict_idx) = self.lru_order.pop_front() else {
                break;
            };
            if self.pinned_chunks.contains(&evict_idx) && scanned < self.lru_order.len() + 4 {
                self.lru_order.push_back(evict_idx);
                scanned += 1;
                continue;
            }
            if let Some(removed) = self.chunks.remove(&evict_idx) {
                self.current_bytes = self.current_bytes.saturating_sub(removed.len() as u64);
            }
        }
        self.chunks.insert(index, data);
        self.current_bytes = self.current_bytes.saturating_add(len);
        self.touch(index);
    }

    pub fn clear(&mut self) {
        self.chunks.clear();
        self.lru_order.clear();
        self.current_bytes = 0;
    }

    pub fn reconfigure(&mut self, chunk_size: u64, max_bytes: u64) {
        self.chunk_size = chunk_size.max(1024);
        self.max_bytes = max_bytes.max(self.chunk_size);
        self.shrink_to(self.max_bytes);
    }

    pub fn shrink_to(&mut self, target_bytes: u64) {
        let mut scanned = 0usize;
        while self.current_bytes > target_bytes {
            let Some(evict_idx) = self.lru_order.pop_front() else {
                break;
            };
            if self.pinned_chunks.contains(&evict_idx) && scanned < self.lru_order.len() + 4 {
                self.lru_order.push_back(evict_idx);
                scanned += 1;
                continue;
            }
            if let Some(removed) = self.chunks.remove(&evict_idx) {
                self.current_bytes = self.current_bytes.saturating_sub(removed.len() as u64);
            }
        }
    }

    fn touch(&mut self, index: u64) {
        self.lru_order.retain(|&x| x != index);
        self.lru_order.push_back(index);
    }
}
