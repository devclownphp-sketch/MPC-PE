use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::watch;

use crate::error::StreamError;

#[derive(Debug, Clone, Serialize)]
pub struct MetricsSnapshot {
    pub rx_bytes_total: u64,
    pub tx_bytes_total: u64,
    pub rx_bytes_per_sec: f64,
    pub tx_bytes_per_sec: f64,
    pub buffered_bytes: u64,
    pub buffer_capacity_bytes: u64,
    pub ahead_bytes: u64,
    pub active_connections: u64,
    pub retry_count: u64,
    pub ping_ms: u64,
}

pub struct StreamMetrics {
    rx_bytes_total: AtomicU64,
    tx_bytes_total: AtomicU64,
    buffered_bytes: AtomicU64,
    buffer_capacity_bytes: AtomicU64,
    ahead_bytes: AtomicU64,
    active_connections: AtomicU64,
    retry_count: AtomicU64,
    ping_ms: AtomicU64,
    max_rx_bytes_per_sec: AtomicU64,
    rate_state: Mutex<RateState>,
    throttle_state: Mutex<ThrottleState>,
}

struct ThrottleState {
    window_start: Instant,
    window_bytes: u64,
}

struct RateState {
    last_sample: Instant,
    last_rx: u64,
    last_tx: u64,
    last_rx_rate: f64,
    last_tx_rate: f64,
}

impl StreamMetrics {
    pub fn new(buffer_capacity_bytes: u64) -> Self {
        Self {
            rx_bytes_total: AtomicU64::new(0),
            tx_bytes_total: AtomicU64::new(0),
            buffered_bytes: AtomicU64::new(0),
            buffer_capacity_bytes: AtomicU64::new(buffer_capacity_bytes),
            ahead_bytes: AtomicU64::new(0),
            active_connections: AtomicU64::new(0),
            retry_count: AtomicU64::new(0),
            ping_ms: AtomicU64::new(0),
            max_rx_bytes_per_sec: AtomicU64::new(0),
            rate_state: Mutex::new(RateState {
                last_sample: Instant::now(),
                last_rx: 0,
                last_tx: 0,
                last_rx_rate: 0.0,
                last_tx_rate: 0.0,
            }),
            throttle_state: Mutex::new(ThrottleState {
                window_start: Instant::now(),
                window_bytes: 0,
            }),
        }
    }

    pub fn set_max_rx_bytes_per_sec(&self, bytes_per_sec: u64) {
        self.max_rx_bytes_per_sec
            .store(bytes_per_sec, Ordering::Relaxed);
        if let Ok(mut guard) = self.throttle_state.lock() {
            guard.window_start = Instant::now();
            guard.window_bytes = 0;
        }
    }

    pub fn max_rx_bytes_per_sec(&self) -> u64 {
        self.max_rx_bytes_per_sec.load(Ordering::Relaxed)
    }

    pub async fn throttle_rx(
        &self,
        bytes: u64,
        cancel_rx: &watch::Receiver<bool>,
    ) -> Result<(), StreamError> {
        let limit = self.max_rx_bytes_per_sec.load(Ordering::Relaxed);
        if limit == 0 || bytes == 0 {
            return Ok(());
        }
        if *cancel_rx.borrow() {
            return Err(StreamError::Cancelled);
        }
        let wait = {
            let mut guard = self
                .throttle_state
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            let elapsed = now.duration_since(guard.window_start);
            if elapsed >= Duration::from_secs(1) {
                guard.window_start = now;
                guard.window_bytes = bytes;
                Duration::ZERO
            } else {
                guard.window_bytes = guard.window_bytes.saturating_add(bytes);
                let expected_secs = guard.window_bytes as f64 / limit as f64;
                let elapsed_secs = elapsed.as_secs_f64();
                if expected_secs > elapsed_secs {
                    Duration::from_secs_f64((expected_secs - elapsed_secs).min(1.5))
                } else {
                    Duration::ZERO
                }
            }
        };
        if !wait.is_zero() {
            let mut rx = cancel_rx.clone();
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                res = rx.changed() => {
                    if res.is_ok() && *rx.borrow() {
                        return Err(StreamError::Cancelled);
                    }
                }
            }
        }
        if *cancel_rx.borrow() {
            return Err(StreamError::Cancelled);
        }
        Ok(())
    }

    pub fn add_rx(&self, bytes: u64) {
        self.rx_bytes_total.fetch_add(bytes, Ordering::Relaxed);
    }

    pub fn add_tx(&self, bytes: u64) {
        self.tx_bytes_total.fetch_add(bytes, Ordering::Relaxed);
    }

    pub fn set_buffered_bytes(&self, bytes: u64) {
        self.buffered_bytes.store(bytes, Ordering::Relaxed);
    }

    pub fn set_buffer_capacity(&self, bytes: u64) {
        self.buffer_capacity_bytes.store(bytes, Ordering::Relaxed);
    }

    pub fn set_ahead_bytes(&self, ahead: u64) {
        self.ahead_bytes.store(ahead, Ordering::Relaxed);
    }

    pub fn inc_connections(&self) {
        self.active_connections.fetch_add(1, Ordering::Relaxed);
    }

    pub fn dec_connections(&self) {
        self.active_connections.fetch_sub(1, Ordering::Relaxed);
    }

    pub fn inc_retry(&self) {
        self.retry_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn set_ping_ms(&self, ms: u64) {
        self.ping_ms.store(ms, Ordering::Relaxed);
    }

    pub fn ping_ms(&self) -> u64 {
        self.ping_ms.load(Ordering::Relaxed)
    }

    pub fn snapshot(&self) -> MetricsSnapshot {
        let rx = self.rx_bytes_total.load(Ordering::Relaxed);
        let tx = self.tx_bytes_total.load(Ordering::Relaxed);
        let now = Instant::now();

        let (rx_rate, tx_rate) = match self.rate_state.lock() {
            Ok(mut guard) => {
                let elapsed = now.duration_since(guard.last_sample).as_secs_f64();
                if elapsed >= 0.25 {
                    let drx = rx.saturating_sub(guard.last_rx) as f64;
                    let dtx = tx.saturating_sub(guard.last_tx) as f64;
                    guard.last_rx_rate = drx / elapsed;
                    guard.last_tx_rate = dtx / elapsed;
                    guard.last_rx = rx;
                    guard.last_tx = tx;
                    guard.last_sample = now;
                }
                (guard.last_rx_rate, guard.last_tx_rate)
            }
            Err(_) => (0.0, 0.0),
        };

        MetricsSnapshot {
            rx_bytes_total: rx,
            tx_bytes_total: tx,
            rx_bytes_per_sec: rx_rate,
            tx_bytes_per_sec: tx_rate,
            buffered_bytes: self.buffered_bytes.load(Ordering::Relaxed),
            buffer_capacity_bytes: self.buffer_capacity_bytes.load(Ordering::Relaxed),
            ahead_bytes: self.ahead_bytes.load(Ordering::Relaxed),
            active_connections: self.active_connections.load(Ordering::Relaxed),
            retry_count: self.retry_count.load(Ordering::Relaxed),
            ping_ms: self.ping_ms.load(Ordering::Relaxed),
        }
    }
}

pub fn avg_bitrate_mbps(size_bytes: u64, duration_seconds: u64) -> Option<f64> {
    if duration_seconds == 0 {
        return None;
    }
    Some((size_bytes as f64 * 8.0) / (duration_seconds as f64) / 1_000_000.0)
}

pub fn avg_throughput_mb_s(size_bytes: u64, duration_seconds: u64) -> Option<f64> {
    if duration_seconds == 0 {
        return None;
    }
    Some((size_bytes as f64) / (duration_seconds as f64) / 1_000_000.0)
}
