use std::path::{Path, PathBuf};

use pe_clipper::{
    ClipPlan, ClipRequest, MAX_CLIP_DURATION_SECS, align_start_to_keyframe,
    build_lossless_clip_plan, build_snapshot_args,
};
use pe_types::ReferenceTime;
use serde::Serialize;
use serde::de::DeserializeOwned;

fn ms(value: i64) -> ReferenceTime {
    ReferenceTime::from_millis(value)
}

fn assert_serde<T: Serialize + DeserializeOwned>() {}

#[test]
fn types_implement_serde() {
    assert_serde::<ClipRequest>();
    assert_serde::<ClipPlan>();
}

#[test]
fn align_start_snaps_to_nearest_preceding_keyframe() {
    let keyframes = vec![ms(0), ms(2_000), ms(4_000), ms(8_000), ms(12_000)];
    assert_eq!(align_start_to_keyframe(ms(0), &keyframes), ms(0));
    assert_eq!(align_start_to_keyframe(ms(1_999), &keyframes), ms(0));
    assert_eq!(align_start_to_keyframe(ms(4_000), &keyframes), ms(4_000));
    assert_eq!(align_start_to_keyframe(ms(7_500), &keyframes), ms(4_000));
    assert_eq!(align_start_to_keyframe(ms(25_000), &keyframes), ms(12_000));
}

#[test]
fn align_start_handles_empty_before_first_and_negative() {
    assert_eq!(align_start_to_keyframe(ms(3_500), &[]), ms(3_500));
    assert_eq!(align_start_to_keyframe(ms(-500), &[]), ReferenceTime::ZERO);
    let keyframes = vec![ms(5_000), ms(10_000)];
    assert_eq!(align_start_to_keyframe(ms(2_000), &keyframes), ms(2_000));
    assert_eq!(
        align_start_to_keyframe(ms(-1_000), &keyframes),
        ReferenceTime::ZERO
    );
}

#[test]
fn lossless_clip_plan_builds_safe_arg_vector() {
    let keyframes = vec![ms(0), ms(8_000), ms(16_000)];
    let req = ClipRequest {
        input_path: PathBuf::from("movie.mkv"),
        output_path: PathBuf::from("clip..v2.MP4"),
        start: ms(10_500),
        end: ms(20_000),
        copy_streams: true,
    };
    let plan = build_lossless_clip_plan(&req, &keyframes).expect("valid clip request");
    assert_eq!(plan.aligned_start, ms(8_000));
    assert_eq!(plan.duration, ms(12_000));
    assert_eq!(
        plan.ffmpeg_args,
        vec![
            "-hide_banner",
            "-nostdin",
            "-ss",
            "00:00:08.000",
            "-i",
            "movie.mkv",
            "-t",
            "00:00:12.000",
            "-map",
            "0",
            "-c",
            "copy",
            "-avoid_negative_ts",
            "make_zero",
            "clip..v2.MP4",
        ]
    );
}

#[test]
fn clip_plan_omits_copy_flag_when_copy_streams_is_false() {
    let req = ClipRequest {
        input_path: PathBuf::from("source.mp4"),
        output_path: PathBuf::from("out.webm"),
        start: ms(1_000),
        end: ms(5_000),
        copy_streams: false,
    };
    let plan = build_lossless_clip_plan(&req, &[]).expect("valid non-copy plan");
    assert!(!plan.ffmpeg_args.iter().any(|arg| arg == "-c"));
    assert!(
        plan.ffmpeg_args
            .iter()
            .any(|arg| arg == "-avoid_negative_ts")
    );
}

#[test]
fn clip_plan_allows_all_supported_media_extensions() {
    for ext in ["mkv", "mp4", "mov", "webm", "ts", "mp3", "flac"] {
        let req = ClipRequest {
            input_path: PathBuf::from("input.mkv"),
            output_path: PathBuf::from(format!("clip.{ext}")),
            start: ms(1_000),
            end: ms(3_000),
            copy_streams: true,
        };
        assert!(build_lossless_clip_plan(&req, &[]).is_ok(), "ext={ext}");
    }
}

#[test]
fn clip_plan_rejects_invalid_requests() {
    let base = ClipRequest {
        input_path: PathBuf::from("input.mkv"),
        output_path: PathBuf::from("output.mkv"),
        start: ms(1_000),
        end: ms(5_000),
        copy_streams: true,
    };

    let empty_in = ClipRequest {
        input_path: PathBuf::new(),
        ..base.clone()
    };
    assert!(build_lossless_clip_plan(&empty_in, &[]).is_err());

    let empty_out = ClipRequest {
        output_path: PathBuf::from("   "),
        ..base.clone()
    };
    assert!(build_lossless_clip_plan(&empty_out, &[]).is_err());

    let traversal_in = ClipRequest {
        input_path: PathBuf::from("../secret.mkv"),
        ..base.clone()
    };
    assert!(build_lossless_clip_plan(&traversal_in, &[]).is_err());

    let traversal_out = ClipRequest {
        output_path: PathBuf::from("dir\\..\\escape.mp4"),
        ..base.clone()
    };
    assert!(build_lossless_clip_plan(&traversal_out, &[]).is_err());

    let bad_ext = ClipRequest {
        output_path: PathBuf::from("clip.exe"),
        ..base.clone()
    };
    assert!(build_lossless_clip_plan(&bad_ext, &[]).is_err());

    let no_ext = ClipRequest {
        output_path: PathBuf::from("clip"),
        ..base.clone()
    };
    assert!(build_lossless_clip_plan(&no_ext, &[]).is_err());

    let dotfile_ext = ClipRequest {
        output_path: PathBuf::from(".mkv"),
        ..base.clone()
    };
    assert!(build_lossless_clip_plan(&dotfile_ext, &[]).is_err());

    let flag_name = ClipRequest {
        input_path: PathBuf::from("-flag.mkv"),
        ..base.clone()
    };
    assert!(build_lossless_clip_plan(&flag_name, &[]).is_err());

    let same_path = ClipRequest {
        output_path: PathBuf::from("input.mkv"),
        ..base.clone()
    };
    assert!(build_lossless_clip_plan(&same_path, &[]).is_err());

    let neg_start = ClipRequest {
        start: ms(-100),
        ..base.clone()
    };
    assert!(build_lossless_clip_plan(&neg_start, &[]).is_err());

    let reversed = ClipRequest {
        start: ms(5_000),
        end: ms(5_000),
        ..base.clone()
    };
    assert!(build_lossless_clip_plan(&reversed, &[]).is_err());

    let end_before_start = ClipRequest {
        start: ms(6_000),
        end: ms(5_000),
        ..base.clone()
    };
    assert!(build_lossless_clip_plan(&end_before_start, &[]).is_err());

    let over_24h = ClipRequest {
        start: ms(0),
        end: ms((MAX_CLIP_DURATION_SECS + 1) * 1_000),
        ..base.clone()
    };
    assert!(build_lossless_clip_plan(&over_24h, &[]).is_err());

    let aligned_over_24h = ClipRequest {
        start: ms(5_000),
        end: ms((MAX_CLIP_DURATION_SECS + 2) * 1_000),
        ..base
    };
    assert!(build_lossless_clip_plan(&aligned_over_24h, &[ms(0)]).is_err());
}

#[test]
fn clip_plan_allows_exact_24h_duration() {
    let req = ClipRequest {
        input_path: PathBuf::from("stream.ts"),
        output_path: PathBuf::from("archive.mkv"),
        start: ms(0),
        end: ms(MAX_CLIP_DURATION_SECS * 1_000),
        copy_streams: true,
    };
    let plan = build_lossless_clip_plan(&req, &[ms(0)]).expect("exact 24h allowed");
    assert_eq!(plan.duration, ms(MAX_CLIP_DURATION_SECS * 1_000));
}

#[test]
fn snapshot_args_allow_image_extensions_and_reject_invalid() {
    for ext in ["png", "jpg", "webp", "gif", "JPG"] {
        let out = format!("frame.{ext}");
        let args = build_snapshot_args(Path::new("video.mkv"), Path::new(&out), ms(12_345))
            .expect("valid snapshot");
        assert_eq!(
            args,
            vec![
                "-hide_banner",
                "-nostdin",
                "-ss",
                "00:00:12.345",
                "-i",
                "video.mkv",
                "-frames:v",
                "1",
                out.as_str(),
            ]
        );
    }

    assert!(build_snapshot_args(Path::new("video.mkv"), Path::new("frame.mkv"), ms(0)).is_err());
    assert!(build_snapshot_args(Path::new("video.mkv"), Path::new("frame.bmp"), ms(0)).is_err());
    assert!(build_snapshot_args(Path::new("../v.mkv"), Path::new("frame.png"), ms(0)).is_err());
    assert!(build_snapshot_args(Path::new("v.mkv"), Path::new("../f.png"), ms(0)).is_err());
    assert!(build_snapshot_args(Path::new(""), Path::new("frame.png"), ms(0)).is_err());
    assert!(build_snapshot_args(Path::new("v.mkv"), Path::new("frame.png"), ms(-1)).is_err());
}

#[test]
fn rejects_symlink_output_when_symlink_creation_is_supported() {
    let dir = std::env::temp_dir().join(format!("pe_clipper_symlink_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let target = dir.join("target.mkv");
    std::fs::write(&target, b"x").expect("write target");
    let link = dir.join("link.mkv");
    let snap_link = dir.join("link.png");

    #[cfg(unix)]
    let created = std::os::unix::fs::symlink(&target, &link).is_ok()
        && std::os::unix::fs::symlink(&target, &snap_link).is_ok();
    #[cfg(windows)]
    let created = std::os::windows::fs::symlink_file(&target, &link).is_ok()
        && std::os::windows::fs::symlink_file(&target, &snap_link).is_ok();
    #[cfg(not(any(unix, windows)))]
    let created = false;

    if created {
        let req = ClipRequest {
            input_path: PathBuf::from("source.mkv"),
            output_path: link.clone(),
            start: ms(0),
            end: ms(1_000),
            copy_streams: true,
        };
        assert!(build_lossless_clip_plan(&req, &[]).is_err());
        assert!(build_snapshot_args(Path::new("source.mkv"), &snap_link, ms(0)).is_err());
    }

    let _ = std::fs::remove_dir_all(&dir);
}
