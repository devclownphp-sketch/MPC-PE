#![forbid(unsafe_code)]

use pe_types::{FourCc, MediaContainer, ReferenceTime};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AviSummary {
    pub container: MediaContainer,
    pub width: u32,
    pub height: u32,
    pub streams: u32,
    pub duration: Option<ReferenceTime>,
    pub microsec_per_frame: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WavSummary {
    pub container: MediaContainer,
    pub audio_format: u16,
    pub channels: u16,
    pub sample_rate_hz: u32,
    pub bits_per_sample: u16,
    pub duration: Option<ReferenceTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlacSummary {
    pub container: MediaContainer,
    pub sample_rate_hz: u32,
    pub channels: u8,
    pub bits_per_sample: u8,
    pub total_samples: u64,
    pub duration: Option<ReferenceTime>,
}

fn read_u16_le(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off + 2)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32_le(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

pub fn detect_container(data: &[u8]) -> MediaContainer {
    if data.len() >= 12 && &data[0..4] == b"RIFF" {
        if &data[8..12] == b"AVI " {
            return MediaContainer::Avi;
        }
        if &data[8..12] == b"WAVE" {
            return MediaContainer::Wav;
        }
    }
    if data.starts_with(b"fLaC") {
        return MediaContainer::Flac;
    }
    if data.starts_with(b"OggS") {
        return MediaContainer::Ogg;
    }
    if data.starts_with(b"FLV") {
        return MediaContainer::Flv;
    }
    MediaContainer::Unknown
}

pub fn parse_avi_slice(data: &[u8]) -> Option<AviSummary> {
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"AVI " {
        return None;
    }
    let mut pos = 12usize;
    let end_limit = data.len();
    while pos + 8 <= end_limit {
        let id = FourCc([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
        let sz = read_u32_le(data, pos + 4)? as usize;
        let payload_start = pos + 8;
        let payload_end = payload_start.saturating_add(sz).min(end_limit);
        if &id.0 == b"LIST"
            && payload_start + 4 <= payload_end
            && &data[payload_start..payload_start + 4] == b"hdrl"
        {
            let mut sub = payload_start + 4;
            while sub + 8 <= payload_end {
                let sid = &data[sub..sub + 4];
                let ssz = read_u32_le(data, sub + 4)? as usize;
                let sstart = sub + 8;
                if sid == b"avih" && sstart + 40 <= payload_end {
                    let usec = read_u32_le(data, sstart)?;
                    let total_frames = read_u32_le(data, sstart + 16)?;
                    let streams = read_u32_le(data, sstart + 24)?;
                    let width = read_u32_le(data, sstart + 32)?;
                    let height = read_u32_le(data, sstart + 36)?;
                    let duration = if usec > 0 && total_frames > 0 {
                        let secs = (usec as f64 * total_frames as f64) / 1_000_000.0;
                        ReferenceTime::from_secs_f64(secs)
                    } else {
                        None
                    };
                    return Some(AviSummary {
                        container: MediaContainer::Avi,
                        width,
                        height,
                        streams,
                        duration,
                        microsec_per_frame: usec,
                    });
                }
                let step = ssz.saturating_add(ssz & 1);
                let next = sstart.checked_add(step)?;
                if next <= sub {
                    break;
                }
                sub = next;
            }
        }
        let step = sz.saturating_add(sz & 1);
        let next = payload_start.checked_add(step)?;
        if next <= pos {
            break;
        }
        pos = next;
    }
    None
}

pub fn parse_wav_slice(data: &[u8]) -> Option<WavSummary> {
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return None;
    }
    let mut audio_format = 0u16;
    let mut channels = 0u16;
    let mut sample_rate_hz = 0u32;
    let mut byte_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut data_bytes = 0u32;
    let mut got_fmt = false;

    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let sz = read_u32_le(data, pos + 4)? as usize;
        let pstart = pos + 8;
        if id == b"fmt " && pstart + 16 <= data.len() {
            audio_format = read_u16_le(data, pstart)?;
            channels = read_u16_le(data, pstart + 2)?;
            sample_rate_hz = read_u32_le(data, pstart + 4)?;
            byte_rate = read_u32_le(data, pstart + 8)?;
            bits_per_sample = read_u16_le(data, pstart + 14)?;
            got_fmt = true;
        } else if id == b"data" {
            data_bytes = sz as u32;
        }
        let step = sz.saturating_add(sz & 1);
        let next = pstart.checked_add(step)?;
        if next <= pos {
            break;
        }
        pos = next;
    }
    if !got_fmt {
        return None;
    }
    let duration = if byte_rate > 0 && data_bytes > 0 {
        ReferenceTime::from_secs_f64(data_bytes as f64 / byte_rate as f64)
    } else {
        None
    };
    Some(WavSummary {
        container: MediaContainer::Wav,
        audio_format,
        channels,
        sample_rate_hz,
        bits_per_sample,
        duration,
    })
}

pub fn parse_flac_slice(data: &[u8]) -> Option<FlacSummary> {
    if data.len() < 42 || &data[0..4] != b"fLaC" {
        return None;
    }
    let block_type = data[4] & 0x7F;
    let block_len = ((data[5] as usize) << 16) | ((data[6] as usize) << 8) | (data[7] as usize);
    if block_type != 0 || block_len < 34 || 8 + 34 > data.len() {
        return None;
    }
    let p = &data[8..8 + 34];
    let sr_hi = u32::from(p[10]) << 12;
    let sr_mid = u32::from(p[11]) << 4;
    let sr_lo = u32::from(p[12] >> 4);
    let sample_rate_hz = sr_hi | sr_mid | sr_lo;
    let channels = ((p[12] >> 1) & 0x07) + 1;
    let bits_per_sample = (((p[12] & 0x01) << 4) | (p[13] >> 4)) + 1;
    let total_samples = ((u64::from(p[13] & 0x0F)) << 32)
        | (u64::from(p[14]) << 24)
        | (u64::from(p[15]) << 16)
        | (u64::from(p[16]) << 8)
        | u64::from(p[17]);
    let duration = if sample_rate_hz > 0 && total_samples > 0 {
        ReferenceTime::from_secs_f64(total_samples as f64 / sample_rate_hz as f64)
    } else {
        None
    };
    Some(FlacSummary {
        container: MediaContainer::Flac,
        sample_rate_hz,
        channels,
        bits_per_sample,
        total_samples,
        duration,
    })
}
