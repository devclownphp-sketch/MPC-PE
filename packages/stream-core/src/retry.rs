use std::time::Duration;

#[derive(Debug, Clone)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub base_delay: Duration,
    pub max_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 4,
            base_delay: Duration::from_millis(200),
            max_delay: Duration::from_secs(5),
        }
    }
}

impl RetryPolicy {
    pub fn delay_for_attempt(&self, attempt: u32, retry_after_secs: Option<u64>) -> Duration {
        if let Some(secs) = retry_after_secs {
            return Duration::from_secs(secs).min(self.max_delay);
        }
        let exp = attempt.min(10);
        let factor = 1u32.checked_shl(exp).unwrap_or(1024);
        let base_ms = self.base_delay.as_millis() as u64;
        let raw_ms = base_ms.saturating_mul(factor as u64);
        let max_ms = self.max_delay.as_millis() as u64;
        let capped_ms = raw_ms.min(max_ms);
        let jitter_ms = random_jitter_ms(capped_ms / 4);
        Duration::from_millis(capped_ms.saturating_add(jitter_ms).min(max_ms))
    }
}

fn random_jitter_ms(max_jitter: u64) -> u64 {
    if max_jitter == 0 {
        return 0;
    }
    let mut buf = [0u8; 8];
    if getrandom::fill(&mut buf).is_err() {
        return 0;
    }
    u64::from_le_bytes(buf) % (max_jitter + 1)
}
