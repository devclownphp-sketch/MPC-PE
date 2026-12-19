#![forbid(unsafe_code)]

use pe_types::{MediaContainer, TrackKind};

pub const TS_PACKET_LEN: usize = 188;
pub const M2TS_PACKET_LEN: usize = 192;
pub const TS_SYNC_BYTE: u8 = 0x47;
const MAX_STREAMS: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsElementaryStream {
    pub pid: u16,
    pub stream_type: u8,
    pub kind: TrackKind,
    pub codec_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsSummary {
    pub container: MediaContainer,
    pub packet_size: usize,
    pub sync_offset: usize,
    pub pmt_pid: Option<u16>,
    pub streams: Vec<TsElementaryStream>,
}

pub fn detect_packet_layout(data: &[u8]) -> Option<(usize, usize)> {
    for pkt_len in [TS_PACKET_LEN, M2TS_PACKET_LEN] {
        let sync_bias = if pkt_len == M2TS_PACKET_LEN { 4 } else { 0 };
        let limit = data.len().min(pkt_len * 4);
        for off in 0..limit {
            if off + sync_bias >= data.len() || data[off + sync_bias] != TS_SYNC_BYTE {
                continue;
            }
            let mut matched = 0usize;
            let mut k = 1usize;
            while k < 4 {
                let pos = off + k * pkt_len + sync_bias;
                if pos >= data.len() {
                    break;
                }
                if data[pos] == TS_SYNC_BYTE {
                    matched += 1;
                } else {
                    matched = 0;
                    break;
                }
                k += 1;
            }
            if matched >= 2 {
                return Some((off, pkt_len));
            }
        }
    }
    None
}

pub fn parse_mpeg_ts_slice(data: &[u8]) -> Option<TsSummary> {
    let (sync_offset, packet_size) = detect_packet_layout(data)?;
    let sync_bias = if packet_size == M2TS_PACKET_LEN { 4 } else { 0 };
    let container = MediaContainer::MpegTs;

    let mut pmt_pid: Option<u16> = None;
    let mut streams: Vec<TsElementaryStream> = Vec::new();
    let mut pos = sync_offset;

    while pos + packet_size <= data.len() {
        let pkt = &data[pos + sync_bias..pos + sync_bias + TS_PACKET_LEN];
        if pkt[0] != TS_SYNC_BYTE {
            break;
        }
        let pusi = (pkt[1] & 0x40) != 0;
        let pid = (((pkt[1] & 0x1F) as u16) << 8) | (pkt[2] as u16);
        let afc = (pkt[3] >> 4) & 0x03;
        let mut payload_off = 4usize;
        if afc == 2 || afc == 0 {
            pos += packet_size;
            continue;
        }
        if afc == 3 {
            let af_len = pkt[4] as usize;
            payload_off = 5usize.saturating_add(af_len);
        }
        if payload_off >= TS_PACKET_LEN || !pusi {
            pos += packet_size;
            continue;
        }
        let ptr_field = pkt[payload_off] as usize;
        let sec_start = payload_off.saturating_add(1).saturating_add(ptr_field);
        if sec_start >= TS_PACKET_LEN {
            pos += packet_size;
            continue;
        }
        let sec = &pkt[sec_start..];
        if pid == 0x0000 && pmt_pid.is_none() {
            pmt_pid = parse_pat_pmt_pid(sec);
        } else if Some(pid) == pmt_pid && streams.is_empty() {
            streams = parse_pmt_streams(sec);
        }
        if pmt_pid.is_some() && !streams.is_empty() {
            break;
        }
        pos += packet_size;
    }

    Some(TsSummary {
        container,
        packet_size,
        sync_offset,
        pmt_pid,
        streams,
    })
}

fn parse_pat_pmt_pid(sec: &[u8]) -> Option<u16> {
    if sec.len() < 12 || sec[0] != 0x00 {
        return None;
    }
    let section_len =
        ((((sec[1] & 0x0F) as usize) << 8) | (sec[2] as usize)).min(sec.len().saturating_sub(3));
    let body_end = 3usize.saturating_add(section_len).saturating_sub(4);
    let mut off = 8usize;
    while off + 4 <= body_end && off + 4 <= sec.len() {
        let prog_num = ((sec[off] as u16) << 8) | (sec[off + 1] as u16);
        let pid = (((sec[off + 2] & 0x1F) as u16) << 8) | (sec[off + 3] as u16);
        if prog_num != 0 {
            return Some(pid);
        }
        off += 4;
    }
    None
}

fn parse_pmt_streams(sec: &[u8]) -> Vec<TsElementaryStream> {
    let mut out = Vec::new();
    if sec.len() < 16 || sec[0] != 0x02 {
        return out;
    }
    let section_len =
        ((((sec[1] & 0x0F) as usize) << 8) | (sec[2] as usize)).min(sec.len().saturating_sub(3));
    let body_end = 3usize.saturating_add(section_len).saturating_sub(4);
    let prog_info_len = (((sec[10] & 0x0F) as usize) << 8) | (sec[11] as usize);
    let mut off = 12usize.saturating_add(prog_info_len);

    while off + 5 <= body_end && off + 5 <= sec.len() && out.len() < MAX_STREAMS {
        let stype = sec[off];
        let ep_pid = (((sec[off + 1] & 0x1F) as u16) << 8) | (sec[off + 2] as u16);
        let es_info_len = (((sec[off + 3] & 0x0F) as usize) << 8) | (sec[off + 4] as usize);
        let (kind, codec_name) = classify_stream_type(stype);
        out.push(TsElementaryStream {
            pid: ep_pid,
            stream_type: stype,
            kind,
            codec_name: codec_name.to_string(),
        });
        off = off.saturating_add(5).saturating_add(es_info_len);
    }
    out
}

fn classify_stream_type(stype: u8) -> (TrackKind, &'static str) {
    match stype {
        0x01 | 0x02 => (TrackKind::Video, "MPEG-2"),
        0x1B => (TrackKind::Video, "H.264/AVC"),
        0x24 => (TrackKind::Video, "H.265/HEVC"),
        0x33 => (TrackKind::Video, "VVC/H.266"),
        0x03 | 0x04 => (TrackKind::Audio, "MPEG-Audio"),
        0x0F => (TrackKind::Audio, "AAC"),
        0x11 => (TrackKind::Audio, "AAC-LATM"),
        0x81 => (TrackKind::Audio, "AC-3"),
        0x82 => (TrackKind::Audio, "DTS"),
        0x83 => (TrackKind::Audio, "TrueHD"),
        0x87 => (TrackKind::Audio, "E-AC-3"),
        0x90 => (TrackKind::Subtitle, "PGS"),
        _ => (TrackKind::Attachment, "Unknown"),
    }
}
