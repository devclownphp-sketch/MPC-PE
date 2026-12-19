#![forbid(unsafe_code)]

use pe_types::{FourCc, MediaContainer, ReferenceTime, TrackKind};

const MAX_BOX_DEPTH: usize = 16;
const MAX_TRACKS: usize = 256;
const MAX_CHUNK_OFFSETS: usize = 250_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoxHeader {
    pub fourcc: FourCc,
    pub header_len: usize,
    pub total_size: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mp4Track {
    pub track_id: u32,
    pub kind: TrackKind,
    pub codec: String,
    pub language: String,
    pub duration: Option<ReferenceTime>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub channels: Option<u16>,
    pub sample_rate_hz: Option<u32>,
    pub chunk_offsets: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mp4Header {
    pub container: MediaContainer,
    pub major_brand: Option<String>,
    pub timescale: u32,
    pub duration: Option<ReferenceTime>,
    pub moov_offset: Option<u64>,
    pub mdat_offset: Option<u64>,
    pub tracks: Vec<Mp4Track>,
}

impl Mp4Header {
    pub fn is_fast_start(&self) -> bool {
        match (self.moov_offset, self.mdat_offset) {
            (Some(moov), Some(mdat)) => moov < mdat,
            _ => false,
        }
    }
}

pub fn parse_box_header(data: &[u8], offset: usize) -> Option<BoxHeader> {
    if offset.checked_add(8)? > data.len() {
        return None;
    }
    let size32 = u32::from_be_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ]);
    let fourcc = FourCc([
        data[offset + 4],
        data[offset + 5],
        data[offset + 6],
        data[offset + 7],
    ]);
    if size32 == 1 {
        if offset.checked_add(16)? > data.len() {
            return None;
        }
        let size64 = u64::from_be_bytes([
            data[offset + 8],
            data[offset + 9],
            data[offset + 10],
            data[offset + 11],
            data[offset + 12],
            data[offset + 13],
            data[offset + 14],
            data[offset + 15],
        ]);
        if size64 < 16 {
            return None;
        }
        Some(BoxHeader {
            fourcc,
            header_len: 16,
            total_size: size64,
        })
    } else if size32 == 0 {
        Some(BoxHeader {
            fourcc,
            header_len: 8,
            total_size: (data.len() - offset) as u64,
        })
    } else if size32 < 8 {
        None
    } else {
        Some(BoxHeader {
            fourcc,
            header_len: 8,
            total_size: u64::from(size32),
        })
    }
}

pub fn find_top_level_box(data: &[u8], target: [u8; 4]) -> Option<(usize, BoxHeader)> {
    let mut pos = 0usize;
    while pos < data.len() {
        let hdr = parse_box_header(data, pos)?;
        if hdr.fourcc.0 == target {
            return Some((pos, hdr));
        }
        let step = usize::try_from(hdr.total_size).ok()?;
        let next = pos.checked_add(step)?;
        if next <= pos || next > data.len() {
            break;
        }
        pos = next;
    }
    None
}

pub fn parse_mp4_slice(data: &[u8]) -> Option<Mp4Header> {
    let mut out = Mp4Header {
        container: MediaContainer::Mp4,
        major_brand: None,
        timescale: 0,
        duration: None,
        moov_offset: None,
        mdat_offset: None,
        tracks: Vec::new(),
    };
    let mut found_any = false;
    let mut pos = 0usize;
    while pos < data.len() {
        let Some(hdr) = parse_box_header(data, pos) else {
            break;
        };
        let payload_start = pos.saturating_add(hdr.header_len);
        let box_end = usize::try_from(hdr.total_size)
            .ok()
            .and_then(|s| pos.checked_add(s))
            .map(|e| e.min(data.len()))
            .unwrap_or(data.len());
        if payload_start > box_end {
            break;
        }
        let payload = &data[payload_start..box_end];
        match &hdr.fourcc.0 {
            b"ftyp" if payload.len() >= 4 => {
                found_any = true;
                let brand = FourCc([payload[0], payload[1], payload[2], payload[3]]);
                let s = brand.as_ascii_lossy();
                if s.trim() == "qt" {
                    out.container = MediaContainer::Mov;
                }
                out.major_brand = Some(s);
            }
            b"moov" => {
                found_any = true;
                out.moov_offset = Some(pos as u64);
                parse_moov(payload, &mut out, 0);
            }
            b"mdat" => {
                found_any = true;
                if out.mdat_offset.is_none() {
                    out.mdat_offset = Some(pos as u64);
                }
            }
            _ => {}
        }
        if box_end <= pos {
            break;
        }
        pos = box_end;
    }
    found_any.then_some(out)
}

fn parse_moov(buf: &[u8], out: &mut Mp4Header, depth: usize) {
    if depth >= MAX_BOX_DEPTH {
        return;
    }
    let mut pos = 0usize;
    while pos < buf.len() {
        let Some(hdr) = parse_box_header(buf, pos) else {
            break;
        };
        let start = pos.saturating_add(hdr.header_len);
        let end = usize::try_from(hdr.total_size)
            .ok()
            .and_then(|s| pos.checked_add(s))
            .map(|e| e.min(buf.len()))
            .unwrap_or(buf.len());
        if start > end {
            break;
        }
        let payload = &buf[start..end];
        match &hdr.fourcc.0 {
            b"mvhd" => {
                if let Some((ts, dur)) = parse_mvhd(payload) {
                    out.timescale = ts;
                    out.duration = dur;
                }
            }
            b"trak" if out.tracks.len() < MAX_TRACKS => {
                let mut tr = Mp4Track {
                    track_id: 0,
                    kind: TrackKind::Attachment,
                    codec: String::new(),
                    language: String::from("und"),
                    duration: None,
                    width: None,
                    height: None,
                    channels: None,
                    sample_rate_hz: None,
                    chunk_offsets: Vec::new(),
                };
                parse_trak(payload, &mut tr, depth + 1);
                if tr.track_id != 0 {
                    out.tracks.push(tr);
                }
            }
            _ => {}
        }
        if end <= pos {
            break;
        }
        pos = end;
    }
}

fn parse_trak(buf: &[u8], tr: &mut Mp4Track, depth: usize) {
    if depth >= MAX_BOX_DEPTH {
        return;
    }
    let mut pos = 0usize;
    while pos < buf.len() {
        let Some(hdr) = parse_box_header(buf, pos) else {
            break;
        };
        let start = pos.saturating_add(hdr.header_len);
        let end = usize::try_from(hdr.total_size)
            .ok()
            .and_then(|s| pos.checked_add(s))
            .map(|e| e.min(buf.len()))
            .unwrap_or(buf.len());
        if start > end {
            break;
        }
        let payload = &buf[start..end];
        match &hdr.fourcc.0 {
            b"tkhd" => parse_tkhd(payload, tr),
            b"mdia" | b"minf" | b"stbl" => parse_trak(payload, tr, depth + 1),
            b"mdhd" => parse_mdhd(payload, tr),
            b"hdlr" if payload.len() >= 12 => {
                tr.kind = match &payload[8..12] {
                    b"vide" => TrackKind::Video,
                    b"soun" => TrackKind::Audio,
                    b"sbtl" | b"text" | b"subp" => TrackKind::Subtitle,
                    _ => TrackKind::Attachment,
                };
            }
            b"stsd" => parse_stsd(payload, tr),
            b"stco" => parse_stco(payload, tr),
            b"co64" => parse_co64(payload, tr),
            _ => {}
        }
        if end <= pos {
            break;
        }
        pos = end;
    }
}

fn read_u16_be(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off + 2)?;
    Some(u16::from_be_bytes([s[0], s[1]]))
}

fn read_u32_be(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off + 4)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_u64_be(b: &[u8], off: usize) -> Option<u64> {
    let s = b.get(off..off + 8)?;
    Some(u64::from_be_bytes([
        s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
    ]))
}

fn parse_mvhd(p: &[u8]) -> Option<(u32, Option<ReferenceTime>)> {
    let ver = *p.first()?;
    let (ts, dur) = if ver == 1 {
        (read_u32_be(p, 20)?, read_u64_be(p, 24)?)
    } else if ver == 0 {
        (read_u32_be(p, 12)?, u64::from(read_u32_be(p, 16)?))
    } else {
        return None;
    };
    let rt = if ts > 0 && dur > 0 {
        ReferenceTime::from_secs_f64(dur as f64 / ts as f64)
    } else {
        None
    };
    Some((ts, rt))
}

fn parse_tkhd(p: &[u8], tr: &mut Mp4Track) {
    let Some(&ver) = p.first() else {
        return;
    };
    let (id_off, wh_off) = if ver == 1 {
        (20usize, 88usize)
    } else if ver == 0 {
        (12usize, 76usize)
    } else {
        return;
    };
    if let Some(id) = read_u32_be(p, id_off) {
        tr.track_id = id;
    }
    if let (Some(w_fp), Some(h_fp)) = (read_u32_be(p, wh_off), read_u32_be(p, wh_off + 4)) {
        let w = w_fp >> 16;
        let h = h_fp >> 16;
        if w > 0 && h > 0 {
            tr.width = Some(w);
            tr.height = Some(h);
        }
    }
}

fn parse_mdhd(p: &[u8], tr: &mut Mp4Track) {
    let Some(&ver) = p.first() else {
        return;
    };
    let (ts, dur, lang_off) = if ver == 1 {
        let (Some(ts), Some(dur)) = (read_u32_be(p, 20), read_u64_be(p, 24)) else {
            return;
        };
        (ts, dur, 32usize)
    } else if ver == 0 {
        let (Some(ts), Some(dur)) = (read_u32_be(p, 12), read_u32_be(p, 16)) else {
            return;
        };
        (ts, u64::from(dur), 20usize)
    } else {
        return;
    };
    if ts > 0 && dur > 0 {
        tr.duration = ReferenceTime::from_secs_f64(dur as f64 / ts as f64);
    }
    if let Some(packed) = read_u16_be(p, lang_off) {
        let c1 = (((packed >> 10) & 0x1F) as u8) + 0x60;
        let c2 = (((packed >> 5) & 0x1F) as u8) + 0x60;
        let c3 = ((packed & 0x1F) as u8) + 0x60;
        if c1.is_ascii_lowercase() && c2.is_ascii_lowercase() && c3.is_ascii_lowercase() {
            tr.language = String::from_utf8_lossy(&[c1, c2, c3]).into_owned();
        }
    }
}

fn parse_stsd(p: &[u8], tr: &mut Mp4Track) {
    if p.len() < 16 {
        return;
    }
    if read_u32_be(p, 4).unwrap_or(0) == 0 {
        return;
    }
    let Some(hdr) = parse_box_header(p, 8) else {
        return;
    };
    tr.codec = hdr.fourcc.as_ascii_lossy();
    let entry_start = 16usize;
    if tr.kind == TrackKind::Video && p.len() >= entry_start + 28 {
        if let (Some(w), Some(h)) = (
            read_u16_be(p, entry_start + 24),
            read_u16_be(p, entry_start + 26),
        ) {
            if w > 0 && h > 0 {
                tr.width = Some(u32::from(w));
                tr.height = Some(u32::from(h));
            }
        }
    } else if tr.kind == TrackKind::Audio && p.len() >= entry_start + 28 {
        tr.channels = read_u16_be(p, entry_start + 16);
        if let Some(sr_fp) = read_u32_be(p, entry_start + 24) {
            let sr = sr_fp >> 16;
            if sr > 0 {
                tr.sample_rate_hz = Some(sr);
            }
        }
    }
}

fn parse_stco(p: &[u8], tr: &mut Mp4Track) {
    let Some(count) = read_u32_be(p, 4) else {
        return;
    };
    let max_n = (count as usize)
        .min(MAX_CHUNK_OFFSETS)
        .min((p.len().saturating_sub(8)) / 4);
    tr.chunk_offsets.reserve(max_n);
    for i in 0..max_n {
        if let Some(off) = read_u32_be(p, 8 + i * 4) {
            tr.chunk_offsets.push(u64::from(off));
        }
    }
}

fn parse_co64(p: &[u8], tr: &mut Mp4Track) {
    let Some(count) = read_u32_be(p, 4) else {
        return;
    };
    let max_n = (count as usize)
        .min(MAX_CHUNK_OFFSETS)
        .min((p.len().saturating_sub(8)) / 8);
    tr.chunk_offsets.reserve(max_n);
    for i in 0..max_n {
        if let Some(off) = read_u64_be(p, 8 + i * 8) {
            tr.chunk_offsets.push(off);
        }
    }
}
