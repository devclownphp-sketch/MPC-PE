use crate::error::StreamError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

impl ByteRange {
    pub fn new(start: u64, end: u64) -> Result<Self, StreamError> {
        if start > end {
            return Err(StreamError::InvalidRequest(
                "range start exceeds end".to_string(),
            ));
        }
        Ok(Self { start, end })
    }

    pub fn from_offset_len(start: u64, len: u64) -> Result<Self, StreamError> {
        if len == 0 {
            return Err(StreamError::InvalidRequest(
                "range length must be non-zero".to_string(),
            ));
        }
        let end = start
            .checked_add(len - 1)
            .ok_or(StreamError::IntegerOverflow)?;
        Ok(Self { start, end })
    }

    pub fn len(self) -> Result<u64, StreamError> {
        self.end
            .checked_sub(self.start)
            .and_then(|d| d.checked_add(1))
            .ok_or(StreamError::IntegerOverflow)
    }

    pub fn is_empty(self) -> bool {
        self.end < self.start
    }

    pub fn to_http_header(self) -> String {
        format!("bytes={}-{}", self.start, self.end)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentRange {
    Satisfied {
        start: u64,
        end: u64,
        total: Option<u64>,
    },
    Unsatisfied {
        total: u64,
    },
}

impl ContentRange {
    pub fn parse(raw: &str) -> Result<Self, StreamError> {
        let trimmed = raw.trim();
        let rest = trimmed
            .strip_prefix("bytes ")
            .or_else(|| trimmed.strip_prefix("BYTES "))
            .ok_or_else(|| StreamError::MalformedContentRange("missing 'bytes ' unit".to_string()))?
            .trim();

        let (range_part, total_part) = rest.split_once('/').ok_or_else(|| {
            StreamError::MalformedContentRange("missing '/' separator".to_string())
        })?;

        if range_part.trim() == "*" {
            let total = parse_strict_u64(total_part.trim()).ok_or_else(|| {
                StreamError::MalformedContentRange("invalid unsatisfied total".to_string())
            })?;
            return Ok(ContentRange::Unsatisfied { total });
        }

        let (start_s, end_s) = range_part.split_once('-').ok_or_else(|| {
            StreamError::MalformedContentRange("missing '-' in range".to_string())
        })?;

        let start = parse_strict_u64(start_s.trim())
            .ok_or_else(|| StreamError::MalformedContentRange("invalid start byte".to_string()))?;
        let end = parse_strict_u64(end_s.trim())
            .ok_or_else(|| StreamError::MalformedContentRange("invalid end byte".to_string()))?;

        if start > end {
            return Err(StreamError::MalformedContentRange(
                "start > end".to_string(),
            ));
        }

        let total_trimmed = total_part.trim();
        let total = if total_trimmed == "*" {
            None
        } else {
            let t = parse_strict_u64(total_trimmed).ok_or_else(|| {
                StreamError::MalformedContentRange("invalid total length".to_string())
            })?;
            if end >= t {
                return Err(StreamError::MalformedContentRange(
                    "end >= total".to_string(),
                ));
            }
            Some(t)
        };

        Ok(ContentRange::Satisfied { start, end, total })
    }
}

fn parse_strict_u64(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u64>().ok()
}

pub fn parse_http_range_header(
    raw: &str,
    total_len: Option<u64>,
) -> Result<Option<ByteRange>, StreamError> {
    let trimmed = raw.trim();
    let spec = trimmed
        .strip_prefix("bytes=")
        .or_else(|| trimmed.strip_prefix("BYTES="))
        .ok_or_else(|| StreamError::InvalidRequest("unsupported Range unit".to_string()))?;

    if spec.contains(',') {
        return Err(StreamError::InvalidRequest(
            "multipart ranges are not supported".to_string(),
        ));
    }

    let (start_s, end_s) = spec
        .split_once('-')
        .ok_or_else(|| StreamError::InvalidRequest("malformed Range header".to_string()))?;

    let start_s = start_s.trim();
    let end_s = end_s.trim();

    if start_s.is_empty() {
        let suffix_len = parse_strict_u64(end_s)
            .ok_or_else(|| StreamError::InvalidRequest("invalid suffix range".to_string()))?;
        if suffix_len == 0 {
            return Err(StreamError::RangeNotSatisfiable);
        }
        let total = total_len.ok_or(StreamError::RangeNotSatisfiable)?;
        if total == 0 {
            return Err(StreamError::RangeNotSatisfiable);
        }
        let start = total.saturating_sub(suffix_len);
        return Ok(Some(ByteRange::new(start, total - 1)?));
    }

    let start = parse_strict_u64(start_s)
        .ok_or_else(|| StreamError::InvalidRequest("invalid range start".to_string()))?;

    if let Some(total) = total_len {
        if start >= total {
            return Err(StreamError::RangeNotSatisfiable);
        }
    }

    let end = if end_s.is_empty() {
        let total = total_len.ok_or(StreamError::NonSeekableResource)?;
        if total == 0 {
            return Err(StreamError::RangeNotSatisfiable);
        }
        total - 1
    } else {
        let parsed_end = parse_strict_u64(end_s)
            .ok_or_else(|| StreamError::InvalidRequest("invalid range end".to_string()))?;
        if parsed_end < start {
            return Err(StreamError::InvalidRequest("range end < start".to_string()));
        }
        if let Some(total) = total_len {
            parsed_end.min(total - 1)
        } else {
            parsed_end
        }
    };

    Ok(Some(ByteRange::new(start, end)?))
}
