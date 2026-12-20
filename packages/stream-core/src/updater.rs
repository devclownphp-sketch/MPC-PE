use std::io::Write;
use std::path::Path;

use http::{Method, StatusCode};
use http_body_util::BodyExt;
use ring::digest::{Context, SHA256};
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use url::Url;

use crate::metrics::StreamMetrics;
use crate::transport::{CustomHeader, HttpTransport};
use crate::url_policy::{UrlPolicy, validate_url};

pub use pe_types::brand::{CURRENT_VERSION, INSTALLER_ASSET_NAME, LEGACY_INSTALLER_ASSET_NAME};
pub const DEFAULT_RELEASE_API_URL: &str =
    "https://api.github.com/repos/devclownphp-sketch/MPC-PE/releases/latest";
pub const MANIFEST_ASSET_NAME: &str = "update-manifest.json";
pub const MANIFEST_SIG_ASSET_NAME: &str = "update-manifest.json.sig";
pub const MAX_UPDATE_ASSET_BYTES: u64 = 128 * 1024 * 1024;
pub const EMBEDDED_UPDATE_PUBKEY_HEX: &str =
    "aef2369187ac4fec2981a39a995e6ce6191c2879155f284163be49dc6bb1480e";

const ALLOWED_UPDATE_HOSTS: &[&str] = &[
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub schema: u32,
    pub channel: String,
    pub version: String,
    pub asset_name: String,
    pub asset_url: String,
    pub size_bytes: u64,
    pub sha256: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub notes_markdown: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub signed_verified: bool,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub expected_size: Option<u64>,
    pub expected_sha256: Option<String>,
    pub notes: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateDownloadResult {
    pub saved_path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

pub fn parse_version_tuple(raw: &str) -> Option<[u64; 5]> {
    let trimmed = raw.trim();
    let no_prefix = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    if no_prefix.is_empty() || no_prefix.contains('-') || no_prefix.contains('+') {
        return None;
    }
    let mut parts = [0u64; 5];
    let mut count = 0usize;
    for seg in no_prefix.split('.') {
        if count >= 5 || seg.is_empty() {
            return None;
        }
        parts[count] = seg.parse::<u64>().ok()?;
        count += 1;
    }
    if count < 3 {
        return None;
    }
    Some(parts)
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_version_tuple(current), parse_version_tuple(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

pub fn is_allowed_update_url(url: &Url, allow_local: bool) -> bool {
    if allow_local
        && (url.scheme() == "http" || url.scheme() == "https")
        && let Some(host) = url.host_str()
        && (host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost"))
    {
        return true;
    }
    if url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    ALLOWED_UPDATE_HOSTS.iter().any(|h| lower == *h)
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn hex_decode(hex: &str) -> Result<Vec<u8>, String> {
    let clean: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    if !clean.len().is_multiple_of(2) {
        return Err("hex string length must be even".to_string());
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    let bytes = clean.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let pair = std::str::from_utf8(&bytes[i..i + 2]).map_err(|_| "invalid hex".to_string())?;
        let val = u8::from_str_radix(pair, 16).map_err(|_| "invalid hex digit".to_string())?;
        out.push(val);
        i += 2;
    }
    Ok(out)
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut ctx = Context::new(&SHA256);
    ctx.update(data);
    hex_encode(ctx.finish().as_ref())
}

pub fn verify_ed25519_hex(pubkey_hex: &str, message: &[u8], sig_hex: &str) -> Result<(), String> {
    let pub_bytes = hex_decode(pubkey_hex)?;
    if pub_bytes.len() != 32 {
        return Err("Ed25519 public key must be 32 bytes".to_string());
    }
    let sig_bytes = hex_decode(sig_hex)?;
    if sig_bytes.len() != 64 {
        return Err("Ed25519 signature must be 64 bytes".to_string());
    }
    let key = UnparsedPublicKey::new(&ED25519, &pub_bytes);
    key.verify(message, &sig_bytes)
        .map_err(|_| "Ed25519 update signature verification failed".to_string())
}

pub fn verify_signed_manifest(
    manifest_bytes: &[u8],
    sig_hex: &str,
    pubkey_hex: &str,
    allow_local: bool,
) -> Result<UpdateManifest, String> {
    verify_ed25519_hex(pubkey_hex, manifest_bytes, sig_hex)?;
    let manifest: UpdateManifest = serde_json::from_slice(manifest_bytes)
        .map_err(|e| format!("invalid update manifest JSON: {e}"))?;
    if manifest.schema != 1 {
        return Err("unsupported update manifest schema".to_string());
    }
    if manifest.channel != "main" {
        return Err("update manifest is not for the stable main channel".to_string());
    }
    if parse_version_tuple(&manifest.version).is_none() {
        return Err("invalid update manifest version format".to_string());
    }
    if manifest.asset_name != INSTALLER_ASSET_NAME
        && manifest.asset_name != LEGACY_INSTALLER_ASSET_NAME
    {
        return Err("unexpected update asset filename".to_string());
    }
    let asset_url =
        validate_url(&manifest.asset_url).map_err(|e| format!("invalid asset URL: {e}"))?;
    if !is_allowed_update_url(&asset_url, allow_local) {
        return Err("update asset URL is outside trusted GitHub hosts".to_string());
    }
    if manifest.size_bytes == 0 || manifest.size_bytes > MAX_UPDATE_ASSET_BYTES {
        return Err("update asset size outside allowed bounds".to_string());
    }
    if hex_decode(&manifest.sha256)?.len() != 32 {
        return Err("update manifest SHA-256 digest must be 32 bytes".to_string());
    }
    Ok(manifest)
}

pub async fn check_update(
    current_version: &str,
    api_url_override: Option<&str>,
    pinned_pubkey_hex: Option<&str>,
    allow_local: bool,
) -> Result<UpdateCheckResult, String> {
    let raw_api = api_url_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(DEFAULT_RELEASE_API_URL);
    let api_url = validate_url(raw_api).map_err(|e| format!("invalid update endpoint: {e}"))?;
    if !is_allowed_update_url(&api_url, allow_local) {
        return Err("update endpoint is outside trusted GitHub hosts".to_string());
    }

    let transport = HttpTransport::new(UrlPolicy {
        allow_local_targets: allow_local,
        max_redirects: 5,
        ..UrlPolicy::default()
    })
    .map_err(|e| e.to_string())?;
    let metrics = StreamMetrics::new(1024 * 1024);
    let (_tx, rx) = watch::channel(false);
    let headers = vec![
        CustomHeader {
            name: "Accept".to_string(),
            value: "application/vnd.github+json".to_string(),
        },
        CustomHeader {
            name: "User-Agent".to_string(),
            value: format!("MPC-PE-Updater/{current_version}"),
        },
    ];

    let resp = transport
        .execute_with_redirects(
            Method::GET,
            &api_url,
            None,
            None,
            &headers,
            false,
            false,
            &metrics,
            &rx,
        )
        .await
        .map_err(|e| format!("No internet connection or GitHub unreachable ({e})"))?;

    if resp.status != StatusCode::OK {
        return Err(format!(
            "Update server returned HTTP {}",
            resp.status.as_u16()
        ));
    }

    let val: serde_json::Value = serde_json::from_slice(&resp.body)
        .map_err(|_| "Invalid JSON from GitHub releases API".to_string())?;

    if val.get("draft").and_then(|v| v.as_bool()).unwrap_or(false)
        || val
            .get("prerelease")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    {
        return Ok(UpdateCheckResult {
            current_version: current_version.to_string(),
            latest_version: None,
            update_available: false,
            signed_verified: false,
            asset_name: None,
            asset_url: None,
            expected_size: None,
            expected_sha256: None,
            notes: String::new(),
            message: format!("You are running the latest stable version ({current_version})."),
        });
    }

    let tag = val
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if parse_version_tuple(tag).is_none() {
        return Err(format!(
            "Latest release tag '{tag}' is not a valid stable version."
        ));
    }
    let clean_tag = tag
        .strip_prefix('v')
        .or_else(|| tag.strip_prefix('V'))
        .unwrap_or(tag);
    let is_newer = is_newer_version(current_version, clean_tag);
    let is_same = current_version.trim().eq_ignore_ascii_case(clean_tag);

    let assets = val
        .get("assets")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Release contains no downloadable assets.".to_string())?;

    let mut installer_name: Option<String> = None;
    let mut installer_url: Option<String> = None;
    let mut installer_size: Option<u64> = None;
    let mut installer_sha256: Option<String> = None;
    let mut manifest_url: Option<String> = None;
    let mut manifest_sig_url: Option<String> = None;

    for asset in assets {
        let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let dl = asset
            .get("browser_download_url")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if name == INSTALLER_ASSET_NAME && !dl.is_empty() {
            installer_name = Some(name.to_string());
            installer_url = Some(dl.to_string());
            installer_size = asset.get("size").and_then(|v| v.as_u64());
            if let Some(d) = asset.get("digest").and_then(|v| v.as_str())
                && let Some(hex) = d.strip_prefix("sha256:")
            {
                installer_sha256 = Some(hex.to_ascii_lowercase());
            }
        } else if name == LEGACY_INSTALLER_ASSET_NAME && installer_url.is_none() && !dl.is_empty() {
            installer_name = Some(name.to_string());
            installer_url = Some(dl.to_string());
            installer_size = asset.get("size").and_then(|v| v.as_u64());
            if let Some(d) = asset.get("digest").and_then(|v| v.as_str())
                && let Some(hex) = d.strip_prefix("sha256:")
            {
                installer_sha256 = Some(hex.to_ascii_lowercase());
            }
        } else if name == MANIFEST_ASSET_NAME && !dl.is_empty() {
            manifest_url = Some(dl.to_string());
        } else if name == MANIFEST_SIG_ASSET_NAME && !dl.is_empty() {
            manifest_sig_url = Some(dl.to_string());
        }
    }

    let effective_pubkey = pinned_pubkey_hex
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(EMBEDDED_UPDATE_PUBKEY_HEX);

    let notes_fallback = val
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    if !effective_pubkey.is_empty() {
        let (Some(m_url_raw), Some(s_url_raw)) = (manifest_url, manifest_sig_url) else {
            return Err(
                "Unsigned release rejected: missing update-manifest.json or .sig".to_string(),
            );
        };
        let m_url = validate_url(&m_url_raw).map_err(|e| e.to_string())?;
        let s_url = validate_url(&s_url_raw).map_err(|e| e.to_string())?;
        if !is_allowed_update_url(&m_url, allow_local)
            || !is_allowed_update_url(&s_url, allow_local)
        {
            return Err("Manifest URL is outside trusted GitHub hosts".to_string());
        }
        let m_resp = transport
            .execute_with_redirects(
                Method::GET,
                &m_url,
                None,
                None,
                &headers,
                false,
                false,
                &metrics,
                &rx,
            )
            .await
            .map_err(|e| format!("failed to fetch update manifest: {e}"))?;
        let s_resp = transport
            .execute_with_redirects(
                Method::GET,
                &s_url,
                None,
                None,
                &headers,
                false,
                false,
                &metrics,
                &rx,
            )
            .await
            .map_err(|e| format!("failed to fetch update signature: {e}"))?;
        if m_resp.status != StatusCode::OK || s_resp.status != StatusCode::OK {
            return Err("failed to download update manifest/signature".to_string());
        }
        let sig_str = String::from_utf8_lossy(&s_resp.body).trim().to_string();
        let manifest =
            verify_signed_manifest(&m_resp.body, &sig_str, effective_pubkey, allow_local)?;
        if manifest.version != clean_tag {
            return Err("manifest version does not match release tag".to_string());
        }
        let message = if is_newer {
            format!("Signed update {} is available.", manifest.version)
        } else if is_same {
            format!("You are running the latest stable version ({current_version}).")
        } else {
            format!(
                "Installed build ({current_version}) differs from latest stable release ({}).",
                manifest.version
            )
        };
        return Ok(UpdateCheckResult {
            current_version: current_version.to_string(),
            latest_version: Some(manifest.version.clone()),
            update_available: is_newer,
            signed_verified: true,
            asset_name: Some(manifest.asset_name),
            asset_url: Some(manifest.asset_url),
            expected_size: Some(manifest.size_bytes),
            expected_sha256: Some(manifest.sha256.to_ascii_lowercase()),
            notes: if manifest.notes_markdown.is_empty() {
                notes_fallback
            } else {
                manifest.notes_markdown
            },
            message,
        });
    }

    let Some(dl_url_raw) = installer_url else {
        return Err(format!(
            "Release {clean_tag} does not include {INSTALLER_ASSET_NAME} (or legacy {LEGACY_INSTALLER_ASSET_NAME})."
        ));
    };
    let dl_url = validate_url(&dl_url_raw).map_err(|e| e.to_string())?;
    if !is_allowed_update_url(&dl_url, allow_local) {
        return Err("Installer download URL is outside trusted GitHub hosts".to_string());
    }

    let message = if is_newer {
        format!("Update {clean_tag} is available from main releases.")
    } else if is_same {
        format!("You are running the latest version ({current_version}).")
    } else {
        format!(
            "Installed build ({current_version}) differs from latest stable release ({clean_tag})."
        )
    };
    Ok(UpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version: Some(clean_tag.to_string()),
        update_available: is_newer,
        signed_verified: false,
        asset_name: installer_name.or_else(|| Some(INSTALLER_ASSET_NAME.to_string())),
        asset_url: Some(dl_url.as_str().to_string()),
        expected_size: installer_size,
        expected_sha256: installer_sha256,
        notes: notes_fallback,
        message,
    })
}

pub async fn download_verified_update(
    asset_url_raw: &str,
    dest_path: &Path,
    expected_size: Option<u64>,
    expected_sha256: Option<&str>,
    allow_local: bool,
) -> Result<UpdateDownloadResult, String> {
    let url = validate_url(asset_url_raw).map_err(|e| format!("invalid asset URL: {e}"))?;
    if !is_allowed_update_url(&url, allow_local) {
        return Err("refusing to download update from untrusted host".to_string());
    }
    if let Some(sz) = expected_size
        && (sz == 0 || sz > MAX_UPDATE_ASSET_BYTES)
    {
        return Err("unexpected update file size".to_string());
    }

    let transport = HttpTransport::new(UrlPolicy {
        allow_local_targets: allow_local,
        max_redirects: 5,
        ..UrlPolicy::default()
    })
    .map_err(|e| e.to_string())?;
    let metrics = StreamMetrics::new(1024 * 1024);
    let (_tx, rx) = watch::channel(false);
    let headers = vec![CustomHeader {
        name: "User-Agent".to_string(),
        value: format!("MPC-PE-Updater/{CURRENT_VERSION}"),
    }];

    let mut resp = transport
        .open_stream_with_redirects(&url, None, &headers, false, &metrics, &rx)
        .await
        .map_err(|e| format!("failed to download update: {e}"))?;

    if !is_allowed_update_url(&resp.final_url, allow_local) {
        return Err("update redirected to untrusted host".to_string());
    }
    if resp.status != StatusCode::OK {
        return Err(format!(
            "update download returned HTTP {}",
            resp.status.as_u16()
        ));
    }

    if let Some(ext) = dest_path.extension().and_then(|e| e.to_str()) {
        if !ext.eq_ignore_ascii_case("exe") {
            return Err("update destination must have a .exe extension".to_string());
        }
    } else {
        return Err("update destination must have a .exe extension".to_string());
    }
    if dest_path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("refusing update destination containing '..'".to_string());
    }
    if let Ok(meta) = std::fs::symlink_metadata(dest_path)
        && (meta.file_type().is_symlink() || !meta.is_file())
    {
        return Err("refusing to overwrite symlink or non-file update destination".to_string());
    }
    if let Some(want_sha) = expected_sha256 {
        let clean_want = want_sha.trim();
        if !clean_want.is_empty() && hex_decode(clean_want).map(|b| b.len()).unwrap_or(0) != 32 {
            return Err("invalid expected SHA-256 digest format".to_string());
        }
    }
    if let Some(parent) = dest_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create temp folder: {e}"))?;
    }
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).map_err(|e| format!("failed generating temp nonce: {e}"))?;
    let part_name = format!(
        "{}.{}.part",
        dest_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("MPC-PE-Update.exe"),
        hex_encode(&nonce)
    );
    let tmp_path = dest_path.with_file_name(part_name);
    if let Ok(meta) = std::fs::symlink_metadata(&tmp_path)
        && meta.file_type().is_symlink()
    {
        return Err("refusing to write through symlink staging file".to_string());
    }
    let mut file = std::fs::File::create(&tmp_path)
        .map_err(|e| format!("failed to create download file: {e}"))?;
    let mut hasher = Context::new(&SHA256);
    let mut written: u64 = 0;

    while let Some(frame_res) = resp.body.frame().await {
        let frame = match frame_res {
            Ok(f) => f,
            Err(e) => {
                drop(file);
                let _ = std::fs::remove_file(&tmp_path);
                return Err(format!("update stream interrupted: {e}"));
            }
        };
        if let Some(data) = frame.data_ref() {
            written = written.saturating_add(data.len() as u64);
            if written > MAX_UPDATE_ASSET_BYTES {
                drop(file);
                let _ = std::fs::remove_file(&tmp_path);
                return Err("downloaded update exceeded maximum allowed size".to_string());
            }
            hasher.update(data);
            if let Err(e) = file.write_all(data) {
                drop(file);
                let _ = std::fs::remove_file(&tmp_path);
                return Err(format!("failed writing update file: {e}"));
            }
        }
    }
    if let Err(e) = file.flush() {
        drop(file);
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("failed flushing update file: {e}"));
    }
    drop(file);

    if let Some(sz) = expected_size
        && written != sz
    {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!(
            "update size mismatch (expected {sz} bytes, got {written} bytes)"
        ));
    }

    let got_sha = hex_encode(hasher.finish().as_ref());
    if let Some(want_sha) = expected_sha256 {
        let clean_want = want_sha.trim().to_ascii_lowercase();
        if !clean_want.is_empty() && got_sha != clean_want {
            let _ = std::fs::remove_file(&tmp_path);
            return Err("update SHA-256 checksum mismatch — download rejected".to_string());
        }
    }

    let _ = std::fs::remove_file(dest_path);
    std::fs::rename(&tmp_path, dest_path)
        .map_err(|e| format!("failed to finalize downloaded update: {e}"))?;

    Ok(UpdateDownloadResult {
        saved_path: dest_path.to_string_lossy().to_string(),
        size_bytes: written,
        sha256: got_sha,
    })
}
