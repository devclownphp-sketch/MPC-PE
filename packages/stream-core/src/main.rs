#![forbid(unsafe_code)]

use std::io::{BufRead, Write};

use serde::{Deserialize, Serialize};
use stream_core::bridge::LocalBridge;
use stream_core::logger::{init_logger, log_action};
use stream_core::probe::ResourceMetadata;
use stream_core::session::{SessionConfig, StreamSession};
use stream_core::transport::CustomHeader;
use stream_core::url_policy::{UrlPolicy, redact_url, validate_url};

#[derive(Deserialize)]
struct LaunchRequest {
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
}

#[derive(Deserialize)]
struct HeaderInput {
    name: String,
    value: String,
}

#[derive(Serialize)]
struct LaunchResponse {
    ok: bool,
    bridge_url: Option<String>,
    control_url: Option<String>,
    control_token: Option<String>,
    metadata: Option<ResourceMetadata>,
    error: Option<String>,
}

#[tokio::main]
async fn main() {
    init_logger();
    log_action("main", "stream-core started");

    let mut line = String::new();
    let stdin = std::io::stdin();
    let mut locked = stdin.lock();
    if locked.read_line(&mut line).is_err() || line.trim().is_empty() {
        log_action("main", "error: expected single-line JSON request on stdin");
        emit_error("expected single-line JSON launch request on stdin");
        std::process::exit(1);
    }
    drop(locked);

    let req: LaunchRequest = match serde_json::from_str(line.trim()) {
        Ok(r) => r,
        Err(e) => {
            log_action("main", &format!("error: invalid launch JSON: {e}"));
            emit_error(&format!("invalid launch JSON: {e}"));
            std::process::exit(1);
        }
    };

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
            req.headers.len()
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
    cfg.custom_headers = req
        .headers
        .into_iter()
        .map(|h| CustomHeader {
            name: h.name,
            value: h.value,
        })
        .collect();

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
        let meta = match StreamSession::probe_metadata(cfg, Some(&hint_owned)).await {
            Ok(m) => m,
            Err(e) => {
                log_action("main", &format!("probe_only failed: {e}"));
                emit_error(&e.to_string());
                std::process::exit(2);
            }
        };
        let resp = LaunchResponse {
            ok: true,
            bridge_url: None,
            control_url: None,
            control_token: None,
            metadata: Some(meta),
            error: None,
        };
        if let Ok(json_out) = serde_json::to_string(&resp) {
            let mut stdout = std::io::stdout().lock();
            let _ = writeln!(stdout, "{json_out}");
            let _ = stdout.flush();
        }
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
            session
                .metadata()
                .movie_title
                .clone()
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

    let resp = LaunchResponse {
        ok: true,
        bridge_url: Some(bridge.bridge_url()),
        control_url: Some(bridge.control_url()),
        control_token: Some(bridge.control_token().to_string()),
        metadata: Some(bridge.session().metadata().clone()),
        error: None,
    };

    if let Ok(json_out) = serde_json::to_string(&resp) {
        let mut stdout = std::io::stdout().lock();
        let _ = writeln!(stdout, "{json_out}");
        let _ = stdout.flush();
    }
    log_action("main", "bridge active and waiting for MPC-BE requests");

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

    bridge.shutdown().await;
    log_action("main", "stream-core exited cleanly");
}

fn emit_error(msg: &str) {
    let resp = LaunchResponse {
        ok: false,
        bridge_url: None,
        control_url: None,
        control_token: None,
        metadata: None,
        error: Some(msg.to_string()),
    };
    if let Ok(json_out) = serde_json::to_string(&resp) {
        let mut stdout = std::io::stdout().lock();
        let _ = writeln!(stdout, "{json_out}");
        let _ = stdout.flush();
    }
}
