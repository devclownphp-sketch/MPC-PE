#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

pub const SHM_MAGIC: [u8; 8] = *b"MPCPESHM";
pub const SHM_VERSION: u32 = 1;
pub const SHM_HEADER_BYTES: usize = 4096;
pub const MIN_SHM_SLAB_BYTES: usize = 64 * 1024;
pub const DEFAULT_SHM_SLAB_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_SHM_SLAB_BYTES: usize = 16 * 1024 * 1024;

pub const SHM_FLAG_READY: u32 = 1 << 0;
pub const SHM_FLAG_CLOSED: u32 = 1 << 1;
pub const SHM_FLAG_SEEKABLE: u32 = 1 << 2;

pub const SHM_STATUS_OK: u32 = 0;
pub const SHM_STATUS_EOF: u32 = 1;
pub const SHM_STATUS_ERR_RANGE: u32 = 2;
pub const SHM_STATUS_ERR_IO: u32 = 3;
pub const SHM_STATUS_CLOSED: u32 = 4;

pub const OFF_MAGIC: usize = 0;
pub const OFF_VERSION: usize = 8;
pub const OFF_FLAGS: usize = 12;
pub const OFF_TOTAL_SIZE: usize = 16;
pub const OFF_SLAB_CAPACITY: usize = 24;
pub const OFF_REQ_SEQ: usize = 28;
pub const OFF_RESP_SEQ: usize = 32;
pub const OFF_RESP_STATUS: usize = 36;
pub const OFF_REQ_OFFSET: usize = 40;
pub const OFF_REQ_LEN: usize = 48;
pub const OFF_RESP_LEN: usize = 52;
pub const OFF_WINDOW_OFFSET: usize = 56;
pub const OFF_WINDOW_LEN: usize = 64;
pub const OFF_SERVED_REQUESTS: usize = 68;
pub const OFF_SERVED_BYTES: usize = 72;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShmHeader {
    pub version: u32,
    pub flags: u32,
    pub total_size: u64,
    pub slab_capacity: u32,
    pub req_seq: u32,
    pub resp_seq: u32,
    pub resp_status: u32,
    pub req_offset: u64,
    pub req_len: u32,
    pub resp_len: u32,
    pub window_offset: u64,
    pub window_len: u32,
    pub served_requests: u32,
    pub served_bytes: u64,
}

impl ShmHeader {
    pub fn new(total_size: u64, slab_capacity: usize, seekable: bool) -> Self {
        let cap = clamp_slab_capacity(slab_capacity) as u32;
        let mut flags = SHM_FLAG_READY;
        if seekable {
            flags |= SHM_FLAG_SEEKABLE;
        }
        Self {
            version: SHM_VERSION,
            flags,
            total_size,
            slab_capacity: cap,
            req_seq: 0,
            resp_seq: 0,
            resp_status: SHM_STATUS_OK,
            req_offset: 0,
            req_len: 0,
            resp_len: 0,
            window_offset: 0,
            window_len: 0,
            served_requests: 0,
            served_bytes: 0,
        }
    }

    pub fn encode_into(&self, dst: &mut [u8]) -> Result<(), ShmError> {
        if dst.len() < SHM_HEADER_BYTES {
            return Err(ShmError::BufferTooSmall);
        }
        dst[OFF_MAGIC..OFF_MAGIC + 8].copy_from_slice(&SHM_MAGIC);
        put_u32(dst, OFF_VERSION, self.version);
        put_u32(dst, OFF_FLAGS, self.flags);
        put_u64(dst, OFF_TOTAL_SIZE, self.total_size);
        put_u32(dst, OFF_SLAB_CAPACITY, self.slab_capacity);
        put_u32(dst, OFF_REQ_SEQ, self.req_seq);
        put_u32(dst, OFF_RESP_SEQ, self.resp_seq);
        put_u32(dst, OFF_RESP_STATUS, self.resp_status);
        put_u64(dst, OFF_REQ_OFFSET, self.req_offset);
        put_u32(dst, OFF_REQ_LEN, self.req_len);
        put_u32(dst, OFF_RESP_LEN, self.resp_len);
        put_u64(dst, OFF_WINDOW_OFFSET, self.window_offset);
        put_u32(dst, OFF_WINDOW_LEN, self.window_len);
        put_u32(dst, OFF_SERVED_REQUESTS, self.served_requests);
        put_u64(dst, OFF_SERVED_BYTES, self.served_bytes);
        Ok(())
    }

    pub fn decode_from(src: &[u8]) -> Result<Self, ShmError> {
        if src.len() < SHM_HEADER_BYTES {
            return Err(ShmError::BufferTooSmall);
        }
        if src[OFF_MAGIC..OFF_MAGIC + 8] != SHM_MAGIC {
            return Err(ShmError::InvalidMagic);
        }
        let version = get_u32(src, OFF_VERSION);
        if version != SHM_VERSION {
            return Err(ShmError::UnsupportedVersion(version));
        }
        let slab_capacity = get_u32(src, OFF_SLAB_CAPACITY);
        if (slab_capacity as usize) < MIN_SHM_SLAB_BYTES
            || (slab_capacity as usize) > MAX_SHM_SLAB_BYTES
        {
            return Err(ShmError::InvalidSlabCapacity(slab_capacity));
        }
        Ok(Self {
            version,
            flags: get_u32(src, OFF_FLAGS),
            total_size: get_u64(src, OFF_TOTAL_SIZE),
            slab_capacity,
            req_seq: get_u32(src, OFF_REQ_SEQ),
            resp_seq: get_u32(src, OFF_RESP_SEQ),
            resp_status: get_u32(src, OFF_RESP_STATUS),
            req_offset: get_u64(src, OFF_REQ_OFFSET),
            req_len: get_u32(src, OFF_REQ_LEN),
            resp_len: get_u32(src, OFF_RESP_LEN),
            window_offset: get_u64(src, OFF_WINDOW_OFFSET),
            window_len: get_u32(src, OFF_WINDOW_LEN),
            served_requests: get_u32(src, OFF_SERVED_REQUESTS),
            served_bytes: get_u64(src, OFF_SERVED_BYTES),
        })
    }

    pub fn window_hit_slice(&self, offset: u64, len: usize) -> Option<(usize, usize)> {
        if len == 0 || (self.flags & SHM_FLAG_CLOSED) != 0 || (self.flags & SHM_FLAG_READY) == 0 {
            return None;
        }
        if self.window_len == 0 || self.window_len > self.slab_capacity {
            return None;
        }
        let win_end = self.window_offset.checked_add(self.window_len as u64)?;
        let req_end = offset.checked_add(len as u64)?;
        if offset >= self.window_offset && req_end <= win_end {
            let rel = (offset - self.window_offset) as usize;
            Some((rel, rel + len))
        } else {
            None
        }
    }

    pub fn compute_fill_len(&self, req_offset: u64, req_len: u32) -> Result<usize, ShmError> {
        if req_offset > self.total_size {
            return Err(ShmError::OutOfBounds);
        }
        let remaining = self.total_size.saturating_sub(req_offset);
        if remaining == 0 {
            return Ok(0);
        }
        let cap = (self.slab_capacity as usize).min(MAX_SHM_SLAB_BYTES);
        let desired = (req_len as usize).max(cap).min(cap);
        Ok((remaining.min(desired as u64)) as usize)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShmChannelNames {
    pub mapping: String,
    pub req_event: String,
    pub ack_event: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShmError {
    BufferTooSmall,
    InvalidMagic,
    UnsupportedVersion(u32),
    InvalidSlabCapacity(u32),
    InvalidToken,
    OutOfBounds,
    Closed,
}

pub fn clamp_slab_capacity(requested: usize) -> usize {
    requested.clamp(MIN_SHM_SLAB_BYTES, MAX_SHM_SLAB_BYTES)
}

pub fn total_mapping_bytes(slab_capacity: usize) -> usize {
    SHM_HEADER_BYTES + clamp_slab_capacity(slab_capacity)
}

pub fn validate_hex_token(token: &str) -> Result<&str, ShmError> {
    let trimmed = token.trim();
    if trimmed.len() < 32 || trimmed.len() > 64 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ShmError::InvalidToken);
    }
    Ok(trimmed)
}

pub fn shm_names_for_token(token: &str) -> Result<ShmChannelNames, ShmError> {
    let valid = validate_hex_token(token)?;
    let prefix = &valid[..32].to_ascii_lowercase();
    Ok(ShmChannelNames {
        mapping: format!("Local\\MPCPE_SHM_{prefix}"),
        req_event: format!("Local\\MPCPE_SHM_{prefix}_REQ"),
        ack_event: format!("Local\\MPCPE_SHM_{prefix}_ACK"),
    })
}

pub fn extract_stream_token_from_loopback_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://127.0.0.1:")?;
    let slash_idx = rest.find('/')?;
    let port_str = &rest[..slash_idx];
    if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let path = &rest[slash_idx..];
    let after_s = path.strip_prefix("/s/")?;
    let token_end = after_s.find('/').unwrap_or(after_s.len());
    let token = &after_s[..token_end];
    validate_hex_token(token).ok().map(str::to_string)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShmBenchmarkResult {
    pub iterations: usize,
    pub chunk_bytes: usize,
    pub total_bytes_copied: u64,
    pub elapsed_micros: u64,
    pub avg_read_micros: f64,
    pub throughput_mbps: f64,
    pub window_hits: usize,
    pub window_misses: usize,
}

pub struct InMemoryShmChannel {
    buf: Vec<u8>,
    slab_capacity: usize,
}

impl InMemoryShmChannel {
    pub fn new(total_size: u64, slab_capacity: usize, seekable: bool) -> Self {
        let cap = clamp_slab_capacity(slab_capacity);
        let mut buf = vec![0u8; SHM_HEADER_BYTES + cap];
        let hdr = ShmHeader::new(total_size, cap, seekable);
        let _ = hdr.encode_into(&mut buf[..SHM_HEADER_BYTES]);
        Self {
            buf,
            slab_capacity: cap,
        }
    }

    pub fn header(&self) -> Result<ShmHeader, ShmError> {
        ShmHeader::decode_from(&self.buf[..SHM_HEADER_BYTES])
    }

    pub fn read_with_provider<F>(
        &mut self,
        offset: u64,
        dst: &mut [u8],
        mut provider: F,
    ) -> Result<(usize, bool), ShmError>
    where
        F: FnMut(u64, &mut [u8]) -> Result<usize, ShmError>,
    {
        if dst.is_empty() {
            return Ok((0, true));
        }
        let mut hdr = self.header()?;
        if (hdr.flags & SHM_FLAG_CLOSED) != 0 {
            return Err(ShmError::Closed);
        }
        if offset >= hdr.total_size {
            return Ok((0, true));
        }
        let max_readable = ((hdr.total_size - offset).min(dst.len() as u64)) as usize;
        if let Some((start, end)) = hdr.window_hit_slice(offset, max_readable) {
            let slab = &self.buf[SHM_HEADER_BYTES..SHM_HEADER_BYTES + self.slab_capacity];
            dst[..max_readable].copy_from_slice(&slab[start..end]);
            hdr.served_bytes = hdr.served_bytes.saturating_add(max_readable as u64);
            hdr.encode_into(&mut self.buf[..SHM_HEADER_BYTES])?;
            return Ok((max_readable, true));
        }

        let fill_len = hdr.compute_fill_len(offset, max_readable.min(self.slab_capacity) as u32)?;
        if fill_len == 0 {
            return Ok((0, false));
        }
        hdr.req_seq = hdr.req_seq.wrapping_add(1);
        hdr.req_offset = offset;
        hdr.req_len = fill_len as u32;

        let slab = &mut self.buf[SHM_HEADER_BYTES..SHM_HEADER_BYTES + self.slab_capacity];
        let got = provider(offset, &mut slab[..fill_len])?;
        let copy_n = got.min(max_readable);
        dst[..copy_n].copy_from_slice(&slab[..copy_n]);

        hdr.window_offset = offset;
        hdr.window_len = got as u32;
        hdr.resp_seq = hdr.req_seq;
        hdr.resp_status = if got == 0 {
            SHM_STATUS_EOF
        } else {
            SHM_STATUS_OK
        };
        hdr.resp_len = got as u32;
        hdr.served_requests = hdr.served_requests.saturating_add(1);
        hdr.served_bytes = hdr.served_bytes.saturating_add(copy_n as u64);
        hdr.encode_into(&mut self.buf[..SHM_HEADER_BYTES])?;
        Ok((copy_n, false))
    }

    pub fn mark_closed(&mut self) {
        if let Ok(mut hdr) = self.header() {
            hdr.flags |= SHM_FLAG_CLOSED;
            hdr.resp_status = SHM_STATUS_CLOSED;
            let _ = hdr.encode_into(&mut self.buf[..SHM_HEADER_BYTES]);
        }
    }
}

pub fn run_synthetic_shm_benchmark(iterations: usize, chunk_bytes: usize) -> ShmBenchmarkResult {
    let iters = iterations.clamp(1, 200_000);
    let chunk = chunk_bytes.clamp(1024, 1024 * 1024);
    let logical_size: u64 = 120 * 1024 * 1024 * 1024;
    let mut chan = InMemoryShmChannel::new(logical_size, DEFAULT_SHM_SLAB_BYTES, true);
    let mut dst = vec![0u8; chunk];
    let mut hits = 0usize;
    let mut misses = 0usize;
    let mut total_copied = 0u64;

    let started = std::time::Instant::now();
    for i in 0..iters {
        let offset = ((i % 64) as u64) * (chunk as u64);
        let res = chan.read_with_provider(offset, &mut dst, |off, out| {
            let tag = ((off >> 12) & 0xFF) as u8;
            out.fill(tag);
            Ok(out.len())
        });
        if let Ok((n, was_hit)) = res {
            total_copied = total_copied.saturating_add(n as u64);
            if was_hit {
                hits += 1;
            } else {
                misses += 1;
            }
        }
    }
    let elapsed_us = started.elapsed().as_micros().max(1) as u64;
    let avg_us = (elapsed_us as f64) / (iters as f64);
    let mbps = ((total_copied as f64) * 8.0) / (elapsed_us as f64);
    ShmBenchmarkResult {
        iterations: iters,
        chunk_bytes: chunk,
        total_bytes_copied: total_copied,
        elapsed_micros: elapsed_us,
        avg_read_micros: avg_us,
        throughput_mbps: mbps,
        window_hits: hits,
        window_misses: misses,
    }
}

fn put_u32(dst: &mut [u8], off: usize, v: u32) {
    dst[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

fn put_u64(dst: &mut [u8], off: usize, v: u64) {
    dst[off..off + 8].copy_from_slice(&v.to_le_bytes());
}

fn get_u32(src: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([src[off], src[off + 1], src[off + 2], src[off + 3]])
}

fn get_u64(src: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        src[off],
        src[off + 1],
        src[off + 2],
        src[off + 3],
        src[off + 4],
        src[off + 5],
        src[off + 6],
        src[off + 7],
    ])
}
