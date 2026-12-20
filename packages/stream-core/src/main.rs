#![forbid(unsafe_code)]

use std::io::{BufRead, Write};
use std::path::Path;

use pe_archive::{ArchiveIndex, inspect_archive};
use pe_hls::dash::parse_dash_mpd;
use pe_hls::{HlsPlaylist, parse_hls};
use pe_ipc::{
    IpcAuthToken, IpcCommand, IpcPlayerStatus, IpcResponse, MAX_IPC_LINE_BYTES,
    parse_and_auth_request,
};
use pe_network::{NetworkEntry, ParsedNetworkUrl, classify_network_url};
use pe_shm_bridge::{ShmBenchmarkResult, run_synthetic_shm_benchmark};
use serde::{Deserialize, Serialize};
use stream_core::archive_bridge::LocalArchiveBridge;
use stream_core::bridge::LocalBridge;
use stream_core::hls_session::{AdaptiveBridge, AdaptiveBridgeConfig, is_adaptive_url};
use stream_core::link_scanner::{
    ScanInputItem, ScanReport, extract_urls_from_text, find_ytdlp_binary, is_ytdlp_page_url,
    read_validated_link_file, resolve_with_ytdlp, scan_links,
};
use stream_core::logger::{init_logger, log_action};
use stream_core::net_ops::browse_network_target;
use stream_core::probe::ResourceMetadata;
use stream_core::session::{SessionConfig, StreamSession};
use stream_core::settings_store::PeSettings;
use stream_core::transport::CustomHeader;
use stream_core::updater::{
    CURRENT_VERSION, UpdateCheckResult, UpdateDownloadResult, check_update,
    download_verified_update,
};
use stream_core::url_policy::{UrlPolicy, redact_url, validate_url};

#[derive(Deserialize)]
struct LaunchRequest {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    headers: Vec<HeaderInput>,
    #[serde(default)]
    allow_local_targets: bool,
    #[serde(default)]
    probe_only: bool,
    #[serde(default)]
    max_buffer_bytes: Option<u64>,
    #[serde(default)]
    max_rx_bytes_per_sec: Option<u64>,
    #[serde(default)]
    hot_start_min_secs: Option<u64>,
    #[serde(default)]
    hot_start_max_secs: Option<u64>,
    #[serde(default)]
    filename_hint: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    file_path: Option<String>,
    #[serde(default)]
    prev_entries: Vec<ScanInputItem>,
    #[serde(default)]
    yt_dlp_enabled: bool,
    #[serde(default)]
    yt_dlp_path: Option<String>,
    #[serde(default)]
    current_version: Option<String>,
    #[serde(default)]
    api_url_override: Option<String>,
    #[serde(default)]
    pinned_pubkey_hex: Option<String>,
    #[serde(default)]
    dest_path: Option<String>,
    #[serde(default)]
    expected_sha256: Option<String>,
    #[serde(default)]
    expected_size: Option<u64>,
    #[serde(default)]
    asset_url: Option<String>,
    #[serde(default)]
    settings_path: Option<String>,
    #[serde(default)]
    settings: Option<PeSettings>,
    #[serde(default)]
    hls_text: Option<String>,
    #[serde(default)]
    dash_text: Option<String>,
    #[serde(default)]
    archive_entry_index: Option<usize>,
    #[serde(default)]
    benchmark_iterations: Option<usize>,
}

#[derive(Deserialize)]
struct HeaderInput {
    name: String,
    value: String,
}

#[derive(Serialize)]
struct HlsVariantOut {
    url: String,
    bandwidth: u64,
    width: Option<u32>,
    height: Option<u32>,
    frame_rate: Option<f64>,
    codecs: Option<String>,
    video_range: String,
}

#[derive(Serialize)]
struct HlsSegmentOut {
    sequence: u64,
    url: String,
    duration_secs: f64,
    discontinuity: bool,
}

#[derive(Serialize)]
struct HlsSummaryOut {
    kind: String,
    variants: Vec<HlsVariantOut>,
    rendition_count: usize,
    segment_count: usize,
    init_map_url: Option<String>,
    is_vod_or_ended: bool,
    total_duration_secs: f64,
    segments: Vec<HlsSegmentOut>,
}

#[derive(Serialize)]
struct DashRepOut {
    id: String,
    kind: String,
    bandwidth: u64,
    width: Option<u32>,
    height: Option<u32>,
    codecs: Option<String>,
    language: Option<String>,
    video_range: String,
}

#[derive(Serialize)]
struct DashSummaryOut {
    is_live: bool,
    duration_secs: Option<f64>,
    min_buffer_time_secs: Option<f64>,
    representations: Vec<DashRepOut>,
}

#[derive(Default, Serialize)]
struct LaunchResponse {
    ok: bool,
    bridge_url: Option<String>,
    control_url: Option<String>,
    control_token: Option<String>,
    metadata: Option<ResourceMetadata>,
    report: Option<ScanReport>,
    update_check: Option<UpdateCheckResult>,
    update_download: Option<UpdateDownloadResult>,
    settings: Option<PeSettings>,
    hls_summary: Option<HlsSummaryOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dash_summary: Option<DashSummaryOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    network_entries: Option<Vec<NetworkEntry>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shm_mapping: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shm_benchmark: Option<ShmBenchmarkResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    network_info: Option<ParsedNetworkUrl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    archive_index: Option<ArchiveIndex>,
    error: Option<String>,
}

#[tokio::main]
async fn main() {
    init_logger();
    log_action("main", "mpc-pe core started");

    let mut line = String::new();
    let stdin = std::io::stdin();
    let mut locked = stdin.lock();
    if locked.read_line(&mut line).is_err() || line.trim().is_empty() {
        log_action("main", "error: expected single-line JSON request on stdin");
        emit_error("expected single-line JSON launch request on stdin");
        std::process::exit(1);
    }
    drop(locked);

    let mut req: LaunchRequest = match serde_json::from_str(line.trim()) {
        Ok(r) => r,
        Err(e) => {
            log_action("main", &format!("error: invalid launch JSON: {e}"));
            emit_error(&format!("invalid launch JSON: {e}"));
            std::process::exit(1);
        }
    };

    if req.mode.as_deref() == Some("inspect_network") {
        let info = classify_network_url(&req.url);
        emit_response(&LaunchResponse {
            ok: true,
            network_info: Some(info),
            ..LaunchResponse::default()
        });
        return;
    }

    if req.mode.as_deref() == Some("shm_benchmark") {
        let iters = req.benchmark_iterations.unwrap_or(512);
        let res = run_synthetic_shm_benchmark(iters, 64 * 1024);
        emit_response(&LaunchResponse {
            ok: true,
            shm_benchmark: Some(res),
            ..LaunchResponse::default()
        });
        return;
    }

    if req.mode.as_deref() == Some("inspect_archive") {
        let Some(path_str) = req.file_path.as_deref().filter(|s| !s.trim().is_empty()) else {
            emit_error("inspect_archive requires file_path");
            std::process::exit(1);
        };
        match std::fs::File::open(Path::new(path_str)) {
            Ok(mut f) => match inspect_archive(&mut f) {
                Ok(idx) => {
                    emit_response(&LaunchResponse {
                        ok: true,
                        archive_index: Some(idx),
                        ..LaunchResponse::default()
                    });
                }
                Err(e) => {
                    emit_error(&format!("archive inspect failed: {e:?}"));
                    std::process::exit(2);
                }
            },
            Err(e) => {
                emit_error(&format!("cannot open archive: {e}"));
                std::process::exit(2);
            }
        }
        return;
    }

    if req.mode.as_deref() == Some("stream_archive") {
        let Some(path_str) = req.file_path.as_deref().filter(|s| !s.trim().is_empty()) else {
            emit_error("stream_archive requires file_path");
            std::process::exit(1);
        };
        let (mut abridge, entry) =
            match LocalArchiveBridge::start(Path::new(path_str), req.archive_entry_index).await {
                Ok(v) => v,
                Err(e) => {
                    emit_error(&e.to_string());
                    std::process::exit(2);
                }
            };
        let meta = ResourceMetadata {
            final_url_redacted: format!("archive://{}", entry.name),
            content_length: Some(entry.byte_len),
            content_type: Some("application/octet-stream".to_string()),
            accept_ranges_bytes: true,
            range_verified: true,
            is_seekable: true,
            etag: None,
            last_modified: None,
            container_format: None,
            duration_seconds: None,
            video_codec: None,
            audio_codec: None,
            video_width: None,
            video_height: None,
            movie_title: Some(entry.name.clone()),
            display_filename: Some(entry.name.clone()),
            audio_tracks: Vec::new(),
            subtitle_tracks: Vec::new(),
            final_url: url::Url::parse(&abridge.bridge_url())
                .unwrap_or_else(|_| url::Url::parse("http://127.0.0.1/").expect("loopback url")),
            allow_sensitive_headers: false,
        };
        emit_response(&LaunchResponse {
            ok: true,
            bridge_url: Some(abridge.bridge_url()),
            control_token: Some(abridge.control_token().to_string()),
            metadata: Some(meta),
            ..LaunchResponse::default()
        });
        let eof_rx = spawn_stdin_eof_watcher();
        tokio::select! {
            _ = abridge.wait_for_shutdown() => {}
            _ = eof_rx => {}
            _ = tokio::signal::ctrl_c() => {}
        }
        abridge.shutdown().await;
        return;
    }

    if req.mode.as_deref() == Some("ipc_server") {
        let token = match IpcAuthToken::generate() {
            Ok(t) => t,
            Err(e) => {
                emit_error(&e);
                std::process::exit(2);
            }
        };
        let listener = match tokio::net::TcpListener::bind("127.0.0.1:0").await {
            Ok(l) => l,
            Err(e) => {
                emit_error(&format!("failed binding loopback IPC server: {e}"));
                std::process::exit(2);
            }
        };
        let Ok(addr) = listener.local_addr() else {
            emit_error("failed reading IPC local address");
            std::process::exit(2);
        };
        emit_response(&LaunchResponse {
            ok: true,
            control_url: Some(format!("tcp://{addr}")),
            control_token: Some(token.as_str().to_string()),
            ..LaunchResponse::default()
        });

        let live_status = std::sync::Arc::new(std::sync::Mutex::new(IpcPlayerStatus {
            version: CURRENT_VERSION.to_string(),
            playing: false,
            paused: false,
            position_ms: 0,
            duration_ms: 0,
            volume: 100,
            title: "MPC-PE (Pink Edition)".to_string(),
        }));
        let status_for_stdin = std::sync::Arc::clone(&live_status);
        let stdout_lock = std::sync::Arc::new(std::sync::Mutex::new(()));

        let (shutdown_tx, mut shutdown_rx) = tokio::sync::watch::channel(false);
        std::thread::spawn(move || {
            let mut s = String::new();
            let stdin_inner = std::io::stdin();
            let mut guard = stdin_inner.lock();
            loop {
                s.clear();
                match guard.read_line(&mut s) {
                    Ok(0) | Err(_) => {
                        let _ = shutdown_tx.send(true);
                        break;
                    }
                    Ok(_) => {
                        let trimmed = s.trim();
                        if trimmed.eq_ignore_ascii_case("stop") {
                            let _ = shutdown_tx.send(true);
                            break;
                        }
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed)
                            && let Some(st_val) = val.get("status_update")
                            && let Ok(mut parsed) =
                                serde_json::from_value::<IpcPlayerStatus>(st_val.clone())
                        {
                            parsed.version = CURRENT_VERSION.to_string();
                            if let Ok(mut cur) = status_for_stdin.lock() {
                                *cur = parsed;
                            }
                        }
                    }
                }
            }
        });

        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                accept_res = listener.accept() => {
                    let Ok((stream, peer)) = accept_res else {
                        continue;
                    };
                    if !peer.ip().is_loopback() {
                        continue;
                    }
                    let tok_clone = token.clone();
                    let status_clone = std::sync::Arc::clone(&live_status);
                    let out_lock_clone = std::sync::Arc::clone(&stdout_lock);
                    tokio::spawn(async move {
                        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
                        let (r, mut w) = stream.into_split();
                        let mut reader = BufReader::new(r);
                        let mut buf = Vec::with_capacity(512);
                        loop {
                            buf.clear();
                            let Ok(n) = reader.read_until(b'\n', &mut buf).await else {
                                break;
                            };
                            if n == 0 {
                                break;
                            }
                            if buf.len() > MAX_IPC_LINE_BYTES {
                                let resp = IpcResponse {
                                    id: 0,
                                    ok: false,
                                    status: None,
                                    error: Some("IPC request exceeds maximum line length".to_string()),
                                };
                                if let Ok(line) = serde_json::to_string(&resp) {
                                    let _ = w.write_all(format!("{line}\n").as_bytes()).await;
                                }
                                break;
                            }
                            let Ok(raw_str) = std::str::from_utf8(&buf) else {
                                break;
                            };
                            let resp = match parse_and_auth_request(raw_str, &tok_clone) {
                                Ok(ipc_req) => {
                                    let status = match ipc_req.command {
                                        IpcCommand::Ping | IpcCommand::GetStatus => {
                                            status_clone.lock().ok().map(|s| s.clone())
                                        }
                                        _ => {
                                            if let Ok(cmd_val) = serde_json::to_value(&ipc_req.command) {
                                                let evt = serde_json::json!({ "ipc_event": cmd_val });
                                                if let Ok(_g) = out_lock_clone.lock() {
                                                    let mut out = std::io::stdout().lock();
                                                    let _ = writeln!(out, "{evt}");
                                                    let _ = out.flush();
                                                }
                                            }
                                            status_clone.lock().ok().map(|s| s.clone())
                                        }
                                    };
                                    IpcResponse {
                                        id: ipc_req.id,
                                        ok: true,
                                        status,
                                        error: None,
                                    }
                                }
                                Err(err_resp) => err_resp,
                            };
                            if let Ok(line) = serde_json::to_string(&resp) {
                                if w.write_all(format!("{line}\n").as_bytes()).await.is_err() {
                                    break;
                                }
                                let _ = w.flush().await;
                            }
                        }
                    });
                }
            }
        }
        return;
    }

    if req.mode.as_deref() == Some("parse_hls") {
        let raw_hls = req.hls_text.unwrap_or_default();
        let base = if req.url.trim().is_empty() {
            None
        } else {
            match validate_url(&req.url) {
                Ok(u) => Some(u),
                Err(e) => {
                    emit_error(&format!("invalid HLS base URL: {e}"));
                    std::process::exit(2);
                }
            }
        };
        match parse_hls(&raw_hls, base.as_ref()) {
            Ok(HlsPlaylist::Master(master)) => {
                let variants = master
                    .variants
                    .into_iter()
                    .map(|v| HlsVariantOut {
                        url: v.url,
                        bandwidth: v.bandwidth,
                        width: v.resolution.map(|r| r.width),
                        height: v.resolution.map(|r| r.height),
                        frame_rate: v.frame_rate,
                        codecs: v.codecs,
                        video_range: format!("{:?}", v.video_range),
                    })
                    .collect();
                emit_response(&LaunchResponse {
                    ok: true,
                    hls_summary: Some(HlsSummaryOut {
                        kind: "master".to_string(),
                        variants,
                        rendition_count: master.renditions.len(),
                        segment_count: 0,
                        init_map_url: None,
                        is_vod_or_ended: false,
                        total_duration_secs: 0.0,
                        segments: Vec::new(),
                    }),
                    ..LaunchResponse::default()
                });
            }
            Ok(HlsPlaylist::Media(media)) => {
                let seg_count = media.segments.len();
                let segments = media
                    .segments
                    .into_iter()
                    .take(200)
                    .map(|s| HlsSegmentOut {
                        sequence: s.sequence,
                        url: s.url,
                        duration_secs: s.duration_secs,
                        discontinuity: s.discontinuity,
                    })
                    .collect();
                emit_response(&LaunchResponse {
                    ok: true,
                    hls_summary: Some(HlsSummaryOut {
                        kind: "media".to_string(),
                        variants: Vec::new(),
                        rendition_count: 0,
                        segment_count: seg_count,
                        init_map_url: media.init_map_url,
                        is_vod_or_ended: media.is_vod_or_ended,
                        total_duration_secs: media.total_duration_secs,
                        segments,
                    }),
                    ..LaunchResponse::default()
                });
            }
            Err(err) => {
                emit_error(&err);
                std::process::exit(2);
            }
        }
        return;
    }

    if req.mode.as_deref() == Some("parse_dash") {
        let raw_dash = req.dash_text.unwrap_or_default();
        let base = if req.url.trim().is_empty() {
            None
        } else {
            match validate_url(&req.url) {
                Ok(u) => Some(u),
                Err(e) => {
                    emit_error(&format!("invalid DASH base URL: {e}"));
                    std::process::exit(2);
                }
            }
        };
        match parse_dash_mpd(&raw_dash, base.as_ref()) {
            Ok(manifest) => {
                let reps = manifest
                    .representations
                    .into_iter()
                    .map(|r| DashRepOut {
                        id: r.id,
                        kind: format!("{:?}", r.kind),
                        bandwidth: r.bandwidth,
                        width: r.resolution.map(|res| res.width),
                        height: r.resolution.map(|res| res.height),
                        codecs: r.codecs,
                        language: r.language,
                        video_range: format!("{:?}", r.video_range),
                    })
                    .collect();
                emit_response(&LaunchResponse {
                    ok: true,
                    dash_summary: Some(DashSummaryOut {
                        is_live: manifest.is_live,
                        duration_secs: manifest.media_presentation_duration_secs,
                        min_buffer_time_secs: manifest.min_buffer_time_secs,
                        representations: reps,
                    }),
                    ..LaunchResponse::default()
                });
            }
            Err(err) => {
                emit_error(&err);
                std::process::exit(2);
            }
        }
        return;
    }

    if req.mode.as_deref() == Some("net_browse") {
        match browse_network_target(&req.url, req.allow_local_targets).await {
            Ok(entries) => emit_response(&LaunchResponse {
                ok: true,
                network_entries: Some(entries),
                ..LaunchResponse::default()
            }),
            Err(err) => {
                emit_error(&err);
                std::process::exit(2);
            }
        }
        return;
    }

    if req.mode.as_deref() == Some("settings_load") {
        let Some(path_raw) = req
            .settings_path
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        else {
            emit_error("missing settings_path for settings_load");
            std::process::exit(2);
        };
        let loaded = PeSettings::load_or_default(Path::new(path_raw));
        emit_response(&LaunchResponse {
            ok: true,
            settings: Some(loaded),
            ..LaunchResponse::default()
        });
        return;
    }

    if req.mode.as_deref() == Some("settings_save") {
        let Some(path_raw) = req
            .settings_path
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        else {
            emit_error("missing settings_path for settings_save");
            std::process::exit(2);
        };
        let cfg_in = req.settings.unwrap_or_default();
        match cfg_in.save_atomic(Path::new(path_raw)) {
            Ok(saved) => {
                emit_response(&LaunchResponse {
                    ok: true,
                    settings: Some(saved),
                    ..LaunchResponse::default()
                });
            }
            Err(err) => {
                emit_error(&err);
                std::process::exit(2);
            }
        }
        return;
    }

    if req.mode.as_deref() == Some("check_update") {
        let cur_ver = req
            .current_version
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(CURRENT_VERSION);
        log_action("updater", &format!("checking updates current={cur_ver}"));
        match check_update(
            cur_ver,
            req.api_url_override.as_deref(),
            req.pinned_pubkey_hex.as_deref(),
            req.allow_local_targets,
        )
        .await
        {
            Ok(res) => {
                log_action(
                    "updater",
                    &format!(
                        "check complete available={} signed={} latest={:?}",
                        res.update_available, res.signed_verified, res.latest_version
                    ),
                );
                emit_response(&LaunchResponse {
                    ok: true,
                    update_check: Some(res),
                    ..LaunchResponse::default()
                });
            }
            Err(err) => {
                log_action("updater", &format!("check failed: {err}"));
                emit_error(&err);
                std::process::exit(2);
            }
        }
        return;
    }

    if req.mode.as_deref() == Some("download_update") {
        let Some(asset_url) = req.asset_url.as_deref().filter(|s| !s.trim().is_empty()) else {
            emit_error("missing asset_url for download_update");
            std::process::exit(2);
        };
        let Some(dest_raw) = req.dest_path.as_deref().filter(|s| !s.trim().is_empty()) else {
            emit_error("missing dest_path for download_update");
            std::process::exit(2);
        };
        log_action("updater", &format!("downloading update to {dest_raw}"));
        match download_verified_update(
            asset_url,
            Path::new(dest_raw),
            req.expected_size,
            req.expected_sha256.as_deref(),
            req.allow_local_targets,
        )
        .await
        {
            Ok(res) => {
                log_action(
                    "updater",
                    &format!(
                        "download verified bytes={} sha256={}",
                        res.size_bytes, res.sha256
                    ),
                );
                emit_response(&LaunchResponse {
                    ok: true,
                    update_download: Some(res),
                    ..LaunchResponse::default()
                });
            }
            Err(err) => {
                log_action("updater", &format!("download failed: {err}"));
                emit_error(&err);
                std::process::exit(2);
            }
        }
        return;
    }

    if req.mode.as_deref() == Some("scan_links") {
        let mut truncated = 0usize;
        let items: Vec<ScanInputItem> = if !req.prev_entries.is_empty() {
            req.prev_entries
        } else {
            let source_text = if let Some(fp) = req.file_path.as_deref().filter(|s| !s.is_empty()) {
                match read_validated_link_file(Path::new(fp)) {
                    Ok(t) => t,
                    Err(err) => {
                        log_action("scanner", &format!("link file rejected: {err}"));
                        emit_error(&err);
                        std::process::exit(2);
                    }
                }
            } else {
                req.text.unwrap_or_default()
            };
            let extracted = extract_urls_from_text(&source_text);
            truncated = extracted.truncated_count;
            extracted
                .urls
                .into_iter()
                .map(|url| ScanInputItem {
                    url,
                    was_playable: false,
                    expired_at_ms: None,
                })
                .collect()
        };

        log_action(
            "scanner",
            &format!(
                "scanning count={} truncated={} ytdlp={}",
                items.len(),
                truncated,
                req.yt_dlp_enabled
            ),
        );
        let report = scan_links(
            items,
            truncated,
            req.yt_dlp_enabled,
            req.yt_dlp_path.as_deref(),
            req.allow_local_targets,
        )
        .await;
        log_action(
            "scanner",
            &format!(
                "scan done playable={} not_playable={}",
                report.playable.len(),
                report.not_playable.len()
            ),
        );
        emit_response(&LaunchResponse {
            ok: true,
            report: Some(report),
            ..LaunchResponse::default()
        });
        return;
    }

    let mut ytdlp_title_override: Option<String> = None;
    if let Ok(parsed_in) = validate_url(&req.url)
        && is_ytdlp_page_url(&parsed_in)
    {
        if !req.yt_dlp_enabled {
            emit_error("yt-dlp is disabled (turn on 'Use yt-dlp' to stream YouTube/Twitch/etc.)");
            std::process::exit(2);
        }
        let Some(bin) = find_ytdlp_binary(req.yt_dlp_path.as_deref()) else {
            emit_error("yt-dlp.exe not found next to player or in PATH");
            std::process::exit(2);
        };
        match resolve_with_ytdlp(&bin, parsed_in.as_str(), req.allow_local_targets).await {
            Ok(resolved) => {
                req.url = resolved.media_url;
                ytdlp_title_override = Some(resolved.title);
                if req.filename_hint.is_none() {
                    let ext = resolved.ext.as_deref().unwrap_or("mp4");
                    req.filename_hint = Some(format!("stream.{ext}"));
                }
            }
            Err(e) => {
                log_action("main", &format!("yt-dlp resolve failed: {e}"));
                emit_error(&e);
                std::process::exit(2);
            }
        }
    }

    let custom_headers: Vec<CustomHeader> = req
        .headers
        .into_iter()
        .map(|h| CustomHeader {
            name: h.name,
            value: h.value,
        })
        .collect();

    if !req.probe_only && is_adaptive_url(&req.url) {
        let mut adaptive = match AdaptiveBridge::start(AdaptiveBridgeConfig {
            url: req.url.clone(),
            headers: custom_headers,
            policy: UrlPolicy {
                allow_local_targets: req.allow_local_targets,
                ..UrlPolicy::default()
            },
            max_rx_bytes_per_sec: req.max_rx_bytes_per_sec.unwrap_or(0),
        })
        .await
        {
            Ok(b) => b,
            Err(e) => {
                log_action("main", &format!("adaptive bridge start failed: {e}"));
                emit_error(&e.to_string());
                std::process::exit(2);
            }
        };

        let mut meta_out = adaptive.metadata().clone();
        if meta_out.movie_title.is_none() {
            meta_out.movie_title = ytdlp_title_override;
        }
        emit_response(&LaunchResponse {
            ok: true,
            bridge_url: Some(adaptive.bridge_url()),
            control_url: Some(adaptive.control_url()),
            control_token: Some(adaptive.control_token().to_string()),
            metadata: Some(meta_out),
            ..LaunchResponse::default()
        });
        log_action("main", "adaptive HLS/DASH bridge active");
        let eof_rx = spawn_stdin_eof_watcher();
        tokio::select! {
            _ = adaptive.wait_for_shutdown() => {
                log_action("main", "adaptive shutdown trigger: control/stop");
            }
            _ = eof_rx => {
                log_action("main", "adaptive shutdown trigger: stdin EOF");
            }
            _ = tokio::signal::ctrl_c() => {
                log_action("main", "adaptive shutdown trigger: ctrl_c");
            }
        }
        adaptive.shutdown().await;
        log_action("main", "mpc-pe adaptive exited cleanly");
        return;
    }

    let redacted_url = validate_url(&req.url)
        .map(|u| redact_url(&u))
        .unwrap_or_else(|_| "<invalid-url>".to_string());
    log_action(
        "main",
        &format!(
            "request probe_only={} allow_local={} url={} header_count={}",
            req.probe_only,
            req.allow_local_targets,
            redacted_url,
            custom_headers.len()
        ),
    );

    let mut cfg = SessionConfig::new(req.url);
    cfg.hot_start = !req.probe_only;
    cfg.auto_tune_bitrate = true;
    cfg.policy = UrlPolicy {
        allow_local_targets: req.allow_local_targets,
        ..UrlPolicy::default()
    };
    if let Some(max_buf) = req.max_buffer_bytes {
        cfg.max_buffer_bytes = max_buf.clamp(1024 * 1024, 3200 * 1024 * 1024);
    }
    if let Some(max_bps) = req.max_rx_bytes_per_sec {
        cfg.max_rx_bytes_per_sec = max_bps;
    }
    if let Some(min_s) = req.hot_start_min_secs {
        cfg.hot_start_min_secs = min_s.clamp(5, 600);
    }
    if let Some(max_s) = req.hot_start_max_secs {
        cfg.hot_start_max_secs = max_s.clamp(cfg.hot_start_min_secs, 600);
    }
    cfg.custom_headers = custom_headers;

    let filename_hint = req
        .filename_hint
        .as_deref()
        .unwrap_or_else(|| cfg.raw_url.rsplit('/').next().unwrap_or("stream.mkv"));
    let hint_owned = filename_hint
        .split('?')
        .next()
        .unwrap_or("stream.mkv")
        .to_string();

    if req.probe_only {
        let mut meta = match StreamSession::probe_metadata(cfg, Some(&hint_owned)).await {
            Ok(m) => m,
            Err(e) => {
                log_action("main", &format!("probe_only failed: {e}"));
                emit_error(&e.to_string());
                std::process::exit(2);
            }
        };
        if meta.movie_title.is_none() {
            meta.movie_title = ytdlp_title_override;
        }
        emit_response(&LaunchResponse {
            ok: true,
            metadata: Some(meta),
            ..LaunchResponse::default()
        });
        log_action("main", "probe_only completed cleanly");
        return;
    }

    let session = match StreamSession::open_with_hint(cfg, Some(&hint_owned)).await {
        Ok(s) => s,
        Err(e) => {
            log_action("main", &format!("session open failed: {e}"));
            emit_error(&e.to_string());
            std::process::exit(2);
        }
    };

    let bridge_name = session
        .metadata()
        .display_filename
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            ytdlp_title_override
                .clone()
                .or_else(|| session.metadata().movie_title.clone())
                .filter(|s| !s.trim().is_empty())
                .map(|t| format!("{t}.mkv"))
        })
        .unwrap_or_else(|| hint_owned.clone());

    let mut bridge = match LocalBridge::start(session, &bridge_name).await {
        Ok(b) => b,
        Err(e) => {
            log_action("main", &format!("bridge start failed: {e}"));
            emit_error(&e.to_string());
            std::process::exit(3);
        }
    };

    let mut meta_out = bridge.session().metadata().clone();
    if meta_out.movie_title.is_none() {
        meta_out.movie_title = ytdlp_title_override;
    }

    emit_response(&LaunchResponse {
        ok: true,
        bridge_url: Some(bridge.bridge_url()),
        control_url: Some(bridge.control_url()),
        control_token: Some(bridge.control_token().to_string()),
        shm_mapping: bridge.shm_mapping_name().map(str::to_string),
        metadata: Some(meta_out),
        ..LaunchResponse::default()
    });
    log_action("main", "bridge active and waiting for MPC-PE requests");

    let eof_rx = spawn_stdin_eof_watcher();
    tokio::select! {
        _ = bridge.wait_for_shutdown() => {
            log_action("main", "shutdown trigger: control/stop");
        }
        _ = eof_rx => {
            log_action("main", "shutdown trigger: stdin EOF");
        }
        _ = tokio::signal::ctrl_c() => {
            log_action("main", "shutdown trigger: ctrl_c");
        }
    }

    let _ = tokio::time::timeout(std::time::Duration::from_millis(400), bridge.shutdown()).await;
    log_action("main", "mpc-pe core exited cleanly");
    std::process::exit(0);
}

fn spawn_stdin_eof_watcher() -> tokio::sync::oneshot::Receiver<()> {
    let (eof_tx, eof_rx) = tokio::sync::oneshot::channel::<()>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 64];
        let mut stdin = std::io::stdin().lock();
        loop {
            match std::io::Read::read(&mut stdin, &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
        let _ = eof_tx.send(());
    });
    eof_rx
}

fn emit_response(resp: &LaunchResponse) {
    if let Ok(json_out) = serde_json::to_string(resp) {
        let mut stdout = std::io::stdout().lock();
        let _ = writeln!(stdout, "{json_out}");
        let _ = stdout.flush();
    }
}

fn emit_error(msg: &str) {
    emit_response(&LaunchResponse {
        ok: false,
        error: Some(msg.to_string()),
        ..LaunchResponse::default()
    });
}
