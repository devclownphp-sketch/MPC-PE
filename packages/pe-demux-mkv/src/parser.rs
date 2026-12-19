use pe_types::{MediaContainer, ReferenceTime, TrackKind};

use crate::ebml::{read_ebml_header, read_float, read_uint, read_utf8_trimmed};

const ID_EBML: u32 = 0x1A45_DFA3;
const ID_DOC_TYPE: u32 = 0x4282;
const ID_SEGMENT: u32 = 0x1853_8067;
const ID_INFO: u32 = 0x1549_A966;
const ID_TIMECODE_SCALE: u32 = 0x2A_D7B1;
const ID_DURATION: u32 = 0x4489;
const ID_TITLE: u32 = 0x7BA9;
const ID_TRACKS: u32 = 0x1654_AE6B;
const ID_TRACK_ENTRY: u32 = 0xAE;
const ID_TRACK_NUMBER: u32 = 0xD7;
const ID_TRACK_TYPE: u32 = 0x83;
const ID_CODEC_ID: u32 = 0x86;
const ID_LANGUAGE: u32 = 0x22_B59C;
const ID_TRACK_NAME: u32 = 0x536E;
const ID_VIDEO: u32 = 0xE0;
const ID_PIXEL_WIDTH: u32 = 0xB0;
const ID_PIXEL_HEIGHT: u32 = 0xBA;
const ID_AUDIO: u32 = 0xE1;
const ID_SAMPLING_FREQ: u32 = 0xB5;
const ID_CHANNELS: u32 = 0x9F;
const ID_CUES: u32 = 0x1C53_BB6B;
const ID_CUE_POINT: u32 = 0xBB;
const ID_CUE_TIME: u32 = 0xB3;
const ID_CUE_TRACK_POSITIONS: u32 = 0xB7;
const ID_CUE_TRACK: u32 = 0xF7;
const ID_CUE_CLUSTER_POSITION: u32 = 0xF1;
const MAX_MKV_TRACKS: usize = 256;
const MAX_MKV_CUES: usize = 200_000;

#[derive(Debug, Clone, PartialEq)]
pub struct MkvTrack {
    pub number: u64,
    pub kind: TrackKind,
    pub codec_id: String,
    pub language: String,
    pub name: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub channels: Option<u32>,
    pub sample_rate_hz: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MkvCuePoint {
    pub time: ReferenceTime,
    pub track: u64,
    pub cluster_offset_abs: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MkvHeader {
    pub container: MediaContainer,
    pub doc_type: String,
    pub segment_data_offset: u64,
    pub timecode_scale_ns: u64,
    pub duration: Option<ReferenceTime>,
    pub title: Option<String>,
    pub tracks: Vec<MkvTrack>,
    pub cues: Vec<MkvCuePoint>,
}

impl MkvHeader {
    pub fn find_cue_at(
        &self,
        target: ReferenceTime,
        track_filter: Option<u64>,
    ) -> Option<MkvCuePoint> {
        let mut best: Option<MkvCuePoint> = None;
        for cue in &self.cues {
            if let Some(tf) = track_filter {
                if cue.track != tf {
                    continue;
                }
            }
            if cue.time <= target {
                best = Some(*cue);
            } else {
                break;
            }
        }
        best
    }
}

pub fn parse_mkv_slice(data: &[u8]) -> Option<MkvHeader> {
    let mut pos = 0usize;
    let ebml_hdr = read_ebml_header(&data[pos..])?;
    if ebml_hdr.id != ID_EBML {
        return None;
    }
    let ebml_len = usize::try_from(ebml_hdr.size?).ok()?;
    pos = pos.checked_add(ebml_hdr.header_len)?;
    let ebml_end = pos.checked_add(ebml_len)?.min(data.len());
    let mut doc_type = String::from("matroska");
    parse_children(&data[pos..ebml_end], |id, payload| {
        if id == ID_DOC_TYPE {
            doc_type = read_utf8_trimmed(payload);
        }
    });
    pos = ebml_end;

    let seg_hdr = read_ebml_header(&data[pos..])?;
    if seg_hdr.id != ID_SEGMENT {
        return None;
    }
    let seg_data_off = pos.checked_add(seg_hdr.header_len)?;
    let seg_end = match seg_hdr.size {
        Some(sz) => seg_data_off
            .saturating_add(sz.min(data.len() as u64) as usize)
            .min(data.len()),
        None => data.len(),
    };

    let container = if doc_type.eq_ignore_ascii_case("webm") {
        MediaContainer::WebM
    } else {
        MediaContainer::Matroska
    };

    let mut out = MkvHeader {
        container,
        doc_type,
        segment_data_offset: seg_data_off as u64,
        timecode_scale_ns: 1_000_000,
        duration: None,
        title: None,
        tracks: Vec::new(),
        cues: Vec::new(),
    };
    let mut raw_duration: Option<f64> = None;

    parse_children(&data[seg_data_off..seg_end], |id, payload| match id {
        ID_INFO => parse_children(payload, |iid, ip| match iid {
            ID_TIMECODE_SCALE => {
                if let Some(v) = read_uint(ip) {
                    if v > 0 {
                        out.timecode_scale_ns = v;
                    }
                }
            }
            ID_DURATION => raw_duration = read_float(ip),
            ID_TITLE => out.title = Some(read_utf8_trimmed(ip)),
            _ => {}
        }),
        ID_TRACKS => parse_children(payload, |tid, tp| {
            if tid == ID_TRACK_ENTRY && out.tracks.len() < MAX_MKV_TRACKS {
                if let Some(track) = parse_track_entry(tp) {
                    out.tracks.push(track);
                }
            }
        }),
        ID_CUES => parse_children(payload, |cid, cp| {
            if cid == ID_CUE_POINT && out.cues.len() < MAX_MKV_CUES {
                parse_cue_point(
                    cp,
                    out.segment_data_offset,
                    out.timecode_scale_ns,
                    &mut out.cues,
                );
            }
        }),
        _ => {}
    });

    if let Some(raw_d) = raw_duration {
        let secs = (raw_d * out.timecode_scale_ns as f64) / 1_000_000_000.0;
        out.duration = ReferenceTime::from_secs_f64(secs);
    }
    out.cues.sort_by_key(|c| c.time);
    Some(out)
}

fn parse_children<F>(buf: &[u8], mut f: F)
where
    F: FnMut(u32, &[u8]),
{
    let mut pos = 0usize;
    while pos < buf.len() {
        let Some(hdr) = read_ebml_header(&buf[pos..]) else {
            break;
        };
        let Some(sz) = hdr.size else {
            break;
        };
        let start = pos.saturating_add(hdr.header_len);
        if start > buf.len() {
            break;
        }
        let end = start.saturating_add(sz.min((buf.len() - start) as u64) as usize);
        if end > buf.len() {
            break;
        }
        f(hdr.id, &buf[start..end]);
        pos = end;
        if sz > (buf.len() - start) as u64 {
            break;
        }
    }
}

fn parse_track_entry(buf: &[u8]) -> Option<MkvTrack> {
    let mut number = 0u64;
    let mut kind = TrackKind::Attachment;
    let mut codec_id = String::new();
    let mut language = String::from("und");
    let mut name = String::new();
    let mut width = None;
    let mut height = None;
    let mut channels = None;
    let mut sample_rate_hz = None;

    parse_children(buf, |id, p| match id {
        ID_TRACK_NUMBER => number = read_uint(p).unwrap_or(0),
        ID_TRACK_TYPE => {
            kind = match read_uint(p).unwrap_or(0) {
                1 => TrackKind::Video,
                2 => TrackKind::Audio,
                17 => TrackKind::Subtitle,
                _ => TrackKind::Attachment,
            };
        }
        ID_CODEC_ID => codec_id = read_utf8_trimmed(p),
        ID_LANGUAGE => language = read_utf8_trimmed(p),
        ID_TRACK_NAME => name = read_utf8_trimmed(p),
        ID_VIDEO => parse_children(p, |vid, vp| match vid {
            ID_PIXEL_WIDTH => width = read_uint(vp).and_then(|v| u32::try_from(v).ok()),
            ID_PIXEL_HEIGHT => height = read_uint(vp).and_then(|v| u32::try_from(v).ok()),
            _ => {}
        }),
        ID_AUDIO => parse_children(p, |aid, ap| match aid {
            ID_CHANNELS => channels = read_uint(ap).and_then(|v| u32::try_from(v).ok()),
            ID_SAMPLING_FREQ => sample_rate_hz = read_float(ap),
            _ => {}
        }),
        _ => {}
    });

    if number == 0 {
        return None;
    }
    Some(MkvTrack {
        number,
        kind,
        codec_id,
        language,
        name,
        width,
        height,
        channels,
        sample_rate_hz,
    })
}

fn parse_cue_point(
    buf: &[u8],
    seg_data_off: u64,
    timecode_scale_ns: u64,
    out: &mut Vec<MkvCuePoint>,
) {
    let mut raw_time: Option<u64> = None;
    let mut positions: Vec<(u64, u64)> = Vec::new();
    parse_children(buf, |id, p| match id {
        ID_CUE_TIME => raw_time = read_uint(p),
        ID_CUE_TRACK_POSITIONS => {
            let mut trk = 0u64;
            let mut rel = None;
            parse_children(p, |pid, pp| match pid {
                ID_CUE_TRACK => trk = read_uint(pp).unwrap_or(0),
                ID_CUE_CLUSTER_POSITION => rel = read_uint(pp),
                _ => {}
            });
            if let Some(r) = rel {
                positions.push((trk, r));
            }
        }
        _ => {}
    });
    let Some(rt) = raw_time else {
        return;
    };
    let nanos = (rt as u128).saturating_mul(timecode_scale_ns as u128);
    let Ok(ticks) = i64::try_from(nanos / 100) else {
        return;
    };
    let time = ReferenceTime::from_ticks(ticks);
    for (track, rel) in positions {
        if out.len() >= MAX_MKV_CUES {
            break;
        }
        out.push(MkvCuePoint {
            time,
            track,
            cluster_offset_abs: seg_data_off.saturating_add(rel),
        });
    }
}
