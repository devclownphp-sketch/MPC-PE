#![forbid(unsafe_code)]

use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path, PathBuf};

use pe_types::ReferenceTime;
use pe_types::time::TICKS_PER_SECOND;
use serde::{Deserialize, Serialize};

pub const MAX_CLIP_DURATION_SECS: i64 = 24 * 60 * 60;
pub const MAX_CLIP_DURATION_TICKS: i64 = MAX_CLIP_DURATION_SECS * TICKS_PER_SECOND;

const ALLOWED_CLIP_EXTENSIONS: &[&str] = &["mkv", "mp4", "mov", "webm", "ts", "mp3", "flac"];
const ALLOWED_SNAPSHOT_EXTENSIONS: &[&str] = &["png", "jpg", "webp", "gif"];

mod ref_time_serde {
    use pe_types::ReferenceTime;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(value: &ReferenceTime, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_i64(value.ticks())
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<ReferenceTime, D::Error>
    where
        D: Deserializer<'de>,
    {
        let ticks = i64::deserialize(deserializer)?;
        Ok(ReferenceTime::from_ticks(ticks))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipRequest {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    #[serde(with = "ref_time_serde")]
    pub start: ReferenceTime,
    #[serde(with = "ref_time_serde")]
    pub end: ReferenceTime,
    pub copy_streams: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipPlan {
    #[serde(with = "ref_time_serde")]
    pub aligned_start: ReferenceTime,
    #[serde(with = "ref_time_serde")]
    pub duration: ReferenceTime,
    pub ffmpeg_args: Vec<String>,
}

pub fn align_start_to_keyframe(
    requested: ReferenceTime,
    keyframes: &[ReferenceTime],
) -> ReferenceTime {
    let target = requested.max(ReferenceTime::ZERO);
    if keyframes.is_empty() {
        return target;
    }
    let idx = keyframes.partition_point(|&kf| kf <= target);
    if idx == 0 {
        target
    } else {
        keyframes[idx - 1].max(ReferenceTime::ZERO)
    }
}

pub fn build_lossless_clip_plan(
    req: &ClipRequest,
    keyframes: &[ReferenceTime],
) -> Result<ClipPlan, String> {
    let input_str = validate_path(&req.input_path, "input path")?;
    let output_str = validate_path(&req.output_path, "output path")?;
    validate_extension(&req.output_path, ALLOWED_CLIP_EXTENSIONS, "output media")?;
    reject_symlink_output(&req.output_path)?;
    if req.input_path == req.output_path {
        return Err("output path must differ from input path".to_string());
    }
    if req.start < ReferenceTime::ZERO {
        return Err("clip start time must not be negative".to_string());
    }
    if req.end <= req.start {
        return Err("clip end time must be greater than start time".to_string());
    }
    let requested_ticks = req
        .end
        .ticks()
        .checked_sub(req.start.ticks())
        .ok_or_else(|| "clip duration overflow".to_string())?;
    if requested_ticks > MAX_CLIP_DURATION_TICKS {
        return Err("clip duration exceeds 24 hour limit".to_string());
    }

    let aligned_start = align_start_to_keyframe(req.start, keyframes);
    let aligned_ticks = req
        .end
        .ticks()
        .checked_sub(aligned_start.ticks())
        .ok_or_else(|| "aligned clip duration overflow".to_string())?;
    if aligned_ticks <= 0 {
        return Err("aligned clip duration must be positive".to_string());
    }
    if aligned_ticks > MAX_CLIP_DURATION_TICKS {
        return Err("aligned clip duration exceeds 24 hour limit".to_string());
    }
    let duration = ReferenceTime::from_ticks(aligned_ticks);

    let mut ffmpeg_args = vec![
        "-hide_banner".to_string(),
        "-nostdin".to_string(),
        "-ss".to_string(),
        format_ffmpeg_time(aligned_start),
        "-i".to_string(),
        input_str,
        "-t".to_string(),
        format_ffmpeg_time(duration),
        "-map".to_string(),
        "0".to_string(),
    ];
    if req.copy_streams {
        ffmpeg_args.push("-c".to_string());
        ffmpeg_args.push("copy".to_string());
    }
    ffmpeg_args.push("-avoid_negative_ts".to_string());
    ffmpeg_args.push("make_zero".to_string());
    ffmpeg_args.push(output_str);

    Ok(ClipPlan {
        aligned_start,
        duration,
        ffmpeg_args,
    })
}

pub fn build_snapshot_args(
    input_path: &Path,
    output_path: &Path,
    at: ReferenceTime,
) -> Result<Vec<String>, String> {
    let input_str = validate_path(input_path, "input path")?;
    let output_str = validate_path(output_path, "output path")?;
    validate_extension(output_path, ALLOWED_SNAPSHOT_EXTENSIONS, "snapshot")?;
    reject_symlink_output(output_path)?;
    if input_path == output_path {
        return Err("output path must differ from input path".to_string());
    }
    if at < ReferenceTime::ZERO {
        return Err("snapshot timestamp must not be negative".to_string());
    }

    Ok(vec![
        "-hide_banner".to_string(),
        "-nostdin".to_string(),
        "-ss".to_string(),
        format_ffmpeg_time(at),
        "-i".to_string(),
        input_str,
        "-frames:v".to_string(),
        "1".to_string(),
        output_str,
    ])
}

fn format_ffmpeg_time(time: ReferenceTime) -> String {
    time.max(ReferenceTime::ZERO).format_hms_ms()
}

fn validate_path(path: &Path, label: &str) -> Result<String, String> {
    if path.as_os_str().is_empty() {
        return Err(format!("{label} must not be empty"));
    }
    let raw = path
        .to_str()
        .ok_or_else(|| format!("{label} must be valid UTF-8"))?;
    if raw.trim().is_empty() {
        return Err(format!("{label} must not be blank"));
    }
    if raw.contains('\0') {
        return Err(format!("{label} must not contain null bytes"));
    }
    if raw.starts_with('-') {
        return Err(format!("{label} must not start with '-'"));
    }
    if path.components().any(|c| matches!(c, Component::ParentDir))
        || raw.split(['/', '\\']).any(|seg| seg == "..")
    {
        return Err(format!("{label} must not contain parent traversal"));
    }
    Ok(raw.to_string())
}

fn validate_extension(path: &Path, allowed: &[&str], kind: &str) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(OsStr::to_str)
        .ok_or_else(|| format!("{kind} path must include a supported file extension"))?;
    if allowed.iter().any(|item| ext.eq_ignore_ascii_case(item)) {
        Ok(())
    } else {
        Err(format!("unsupported {kind} extension '.{ext}'"))
    }
}

fn reject_symlink_output(path: &Path) -> Result<(), String> {
    if fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return Err("output path must not be a symlink".to_string());
    }
    Ok(())
}
