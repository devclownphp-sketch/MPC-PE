#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrackKind {
    Video,
    Audio,
    Subtitle,
    Attachment,
    Chapter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaContainer {
    Unknown,
    Matroska,
    WebM,
    Mp4,
    Mov,
    Avi,
    MpegTs,
    MpegPs,
    Flv,
    Ogg,
    Wav,
    Flac,
    Hls,
    Dash,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HdrMetadataKind {
    Sdr,
    Hdr10,
    Hdr10Plus,
    Hlg,
    DolbyVision,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorTransfer {
    Unknown,
    Bt709,
    PqSmpte2084,
    HlgStdB67,
    Bt2020_10,
    Bt2020_12,
    Srgb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorPrimaries {
    Unknown,
    Bt601,
    Bt709,
    Bt2020,
    DciP3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorRange {
    Unknown,
    Limited,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaybackState {
    Idle,
    Opening,
    Buffering,
    Playing,
    Paused,
    Stopped,
    Completed,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FourCc(pub [u8; 4]);

impl FourCc {
    pub const fn from_u32_le(v: u32) -> Self {
        Self(v.to_le_bytes())
    }

    pub const fn to_u32_le(self) -> u32 {
        u32::from_le_bytes(self.0)
    }

    pub fn as_ascii_lossy(&self) -> String {
        self.0
            .iter()
            .map(|&b| {
                if b.is_ascii_graphic() || b == b' ' {
                    b as char
                } else {
                    '?'
                }
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaResolution {
    pub width: u32,
    pub height: u32,
}

impl MediaResolution {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    pub const fn pixel_count(self) -> u64 {
        self.width as u64 * self.height as u64
    }

    pub fn aspect_ratio(self) -> Option<f64> {
        if self.height == 0 || self.width == 0 {
            return None;
        }
        Some(self.width as f64 / self.height as f64)
    }

    pub const fn is_4k_or_higher(self) -> bool {
        self.width >= 3840 || self.height >= 2160
    }
}

pub fn avg_bitrate_mbps(size_bytes: u64, duration_secs: f64) -> Option<f64> {
    if size_bytes == 0 || !duration_secs.is_finite() || duration_secs <= 0.0 {
        return None;
    }
    Some((size_bytes as f64 * 8.0) / duration_secs / 1_000_000.0)
}

pub fn suggested_throughput_mbps(
    size_bytes: u64,
    duration_secs: f64,
    headroom_factor: f64,
) -> Option<f64> {
    if !headroom_factor.is_finite() || headroom_factor < 1.0 {
        return None;
    }
    avg_bitrate_mbps(size_bytes, duration_secs).map(|mbps| mbps * headroom_factor)
}
