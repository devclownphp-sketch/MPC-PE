use std::fmt;

pub const TICKS_PER_SECOND: i64 = 10_000_000;
pub const TICKS_PER_MILLI: i64 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ReferenceTime(pub i64);

impl ReferenceTime {
    pub const ZERO: Self = Self(0);

    pub const fn from_ticks(ticks: i64) -> Self {
        Self(ticks)
    }

    pub const fn ticks(self) -> i64 {
        self.0
    }

    pub fn from_millis(ms: i64) -> Self {
        Self(ms.saturating_mul(TICKS_PER_MILLI))
    }

    pub fn from_secs_f64(secs: f64) -> Option<Self> {
        if !secs.is_finite() {
            return None;
        }
        let scaled = secs * TICKS_PER_SECOND as f64;
        if scaled >= i64::MAX as f64 {
            return Some(Self(i64::MAX));
        }
        if scaled <= i64::MIN as f64 {
            return Some(Self(i64::MIN));
        }
        Some(Self(scaled.round() as i64))
    }

    pub const fn to_millis(self) -> i64 {
        self.0 / TICKS_PER_MILLI
    }

    pub fn to_secs_f64(self) -> f64 {
        self.0 as f64 / TICKS_PER_SECOND as f64
    }

    pub fn format_hms_ms(self) -> String {
        let neg = self.0 < 0;
        let total_ms = (self.0.unsigned_abs()) / TICKS_PER_MILLI as u64;
        let ms = total_ms % 1000;
        let total_s = total_ms / 1000;
        let s = total_s % 60;
        let m = (total_s / 60) % 60;
        let h = total_s / 3600;
        if neg {
            format!("-{h:02}:{m:02}:{s:02}.{ms:03}")
        } else {
            format!("{h:02}:{m:02}:{s:02}.{ms:03}")
        }
    }

    pub fn parse_timestamp(input: &str) -> Option<Self> {
        let raw = input.trim();
        if raw.is_empty() {
            return None;
        }
        let (neg, body) = match raw.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, raw),
        };
        let (hms, ms_part) = match body.split_once('.').or_else(|| body.split_once(',')) {
            Some((a, b)) => (a, Some(b)),
            None => (body, None),
        };
        let segs: Vec<&str> = hms.split(':').collect();
        let (h, m, s) = match segs.as_slice() {
            [ss] => (0u64, 0u64, ss.parse::<u64>().ok()?),
            [mm, ss] => (0u64, mm.parse::<u64>().ok()?, ss.parse::<u64>().ok()?),
            [hh, mm, ss] => (
                hh.parse::<u64>().ok()?,
                mm.parse::<u64>().ok()?,
                ss.parse::<u64>().ok()?,
            ),
            _ => return None,
        };
        if (segs.len() >= 2 && s >= 60) || (segs.len() == 3 && m >= 60) {
            return None;
        }
        let ms: u64 = match ms_part {
            None => 0,
            Some(d) => {
                if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                let mut padded = [b'0'; 3];
                for (i, b) in d.bytes().take(3).enumerate() {
                    padded[i] = b;
                }
                std::str::from_utf8(&padded).ok()?.parse::<u64>().ok()?
            }
        };
        let total_ms = h
            .checked_mul(3600)?
            .checked_add(m.checked_mul(60)?)?
            .checked_add(s)?
            .checked_mul(1000)?
            .checked_add(ms)?;
        let ticks = i64::try_from(total_ms.checked_mul(TICKS_PER_MILLI as u64)?).ok()?;
        Some(Self(if neg { ticks.saturating_neg() } else { ticks }))
    }
}

impl fmt::Display for ReferenceTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.format_hms_ms())
    }
}
