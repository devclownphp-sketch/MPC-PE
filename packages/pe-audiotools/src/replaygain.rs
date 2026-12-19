#![forbid(unsafe_code)]

pub const MAX_REPLAYGAIN_DB: f32 = 18.0;
pub const MIN_REPLAYGAIN_DB: f32 = -24.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ReplayGainMetadata {
    pub track_gain_db: Option<f32>,
    pub track_peak: Option<f32>,
    pub album_gain_db: Option<f32>,
    pub album_peak: Option<f32>,
    pub r128_track_gain_q78: Option<i16>,
    pub r128_album_gain_q78: Option<i16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayGainMode {
    Off,
    Track,
    Album,
}

fn parse_db_string(raw: &str) -> Option<f32> {
    let cleaned = raw
        .trim()
        .trim_end_matches(|c: char| c.is_ascii_alphabetic() || c.is_whitespace());
    let val: f32 = cleaned.parse().ok()?;
    if val.is_finite() {
        Some(val.clamp(MIN_REPLAYGAIN_DB, MAX_REPLAYGAIN_DB))
    } else {
        None
    }
}

fn parse_peak_string(raw: &str) -> Option<f32> {
    let val: f32 = raw.trim().parse().ok()?;
    if val.is_finite() && val > 0.0 && val <= 8.0 {
        Some(val)
    } else {
        None
    }
}

pub fn parse_replaygain_tags<'a, I>(tags: I) -> ReplayGainMetadata
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    let mut meta = ReplayGainMetadata::default();
    for (k, v) in tags {
        let key = k.trim().to_ascii_uppercase();
        match key.as_str() {
            "REPLAYGAIN_TRACK_GAIN" => meta.track_gain_db = parse_db_string(v),
            "REPLAYGAIN_TRACK_PEAK" => meta.track_peak = parse_peak_string(v),
            "REPLAYGAIN_ALBUM_GAIN" => meta.album_gain_db = parse_db_string(v),
            "REPLAYGAIN_ALBUM_PEAK" => meta.album_peak = parse_peak_string(v),
            "R128_TRACK_GAIN" => {
                if let Ok(q) = v.trim().parse::<i16>() {
                    meta.r128_track_gain_q78 = Some(q);
                }
            }
            "R128_ALBUM_GAIN" => {
                if let Ok(q) = v.trim().parse::<i16>() {
                    meta.r128_album_gain_q78 = Some(q);
                }
            }
            _ => {}
        }
    }
    meta
}

pub fn compute_linear_gain(
    meta: &ReplayGainMetadata,
    mode: ReplayGainMode,
    preamp_db: f32,
    prevent_clipping: bool,
) -> f32 {
    if mode == ReplayGainMode::Off {
        return 1.0;
    }
    let safe_preamp = if preamp_db.is_finite() {
        preamp_db.clamp(-12.0, 12.0)
    } else {
        0.0
    };
    let (gain_db, peak) = match mode {
        ReplayGainMode::Off => return 1.0,
        ReplayGainMode::Track => {
            let db = meta
                .track_gain_db
                .or_else(|| meta.r128_track_gain_q78.map(|q| (q as f32) / 256.0 + 5.0))
                .or(meta.album_gain_db);
            let pk = meta.track_peak.or(meta.album_peak);
            (db, pk)
        }
        ReplayGainMode::Album => {
            let db = meta
                .album_gain_db
                .or_else(|| meta.r128_album_gain_q78.map(|q| (q as f32) / 256.0 + 5.0))
                .or(meta.track_gain_db);
            let pk = meta.album_peak.or(meta.track_peak);
            (db, pk)
        }
    };
    let Some(db) = gain_db else {
        return 1.0;
    };
    let total_db = (db + safe_preamp).clamp(MIN_REPLAYGAIN_DB, MAX_REPLAYGAIN_DB);
    let mut linear = 10.0f32.powf(total_db / 20.0);
    if prevent_clipping
        && let Some(p) = peak
        && p > 0.0
        && linear * p > 0.99
    {
        linear = 0.99 / p;
    }
    if linear.is_finite() && linear > 0.0 {
        linear
    } else {
        1.0
    }
}

pub fn apply_linear_gain_f32(samples: &mut [f32], linear_gain: f32) {
    if !linear_gain.is_finite() || (linear_gain - 1.0).abs() < 1e-4 {
        return;
    }
    let g = linear_gain.clamp(0.0, 8.0);
    for s in samples.iter_mut() {
        let v = if s.is_finite() { *s * g } else { 0.0 };
        *s = v.clamp(-1.0, 1.0);
    }
}
