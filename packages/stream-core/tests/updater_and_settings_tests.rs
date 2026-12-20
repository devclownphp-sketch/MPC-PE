use std::convert::Infallible;
use std::net::SocketAddr;

use bytes::Bytes;
use http::{Request, Response, StatusCode};
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use tokio::net::TcpListener;
use url::Url;

use stream_core::settings_store::StreamCoreSettings;
use stream_core::updater::{
    INSTALLER_ASSET_NAME, UpdateManifest, check_update, download_verified_update, hex_encode,
    is_allowed_update_url, is_newer_version, parse_version_tuple, sha256_hex,
    verify_signed_manifest,
};

async fn spawn_update_server(
    manifest_bytes: Vec<u8>,
    sig_hex: String,
    installer_bytes: Vec<u8>,
    latest_tag: String,
) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let port = addr.port();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                break;
            };
            let mb = manifest_bytes.clone();
            let sh = sig_hex.clone();
            let ib = installer_bytes.clone();
            let lt = latest_tag.clone();
            tokio::spawn(async move {
                let io = TokioIo::new(tcp);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let mb = mb.clone();
                    let sh = sh.clone();
                    let ib = ib.clone();
                    let lt = lt.clone();
                    async move {
                        let resp = match req.uri().path() {
                            "/latest" => {
                                let body = serde_json::json!({
                                    "tag_name": lt,
                                    "draft": false,
                                    "prerelease": false,
                                    "body": "Signed beta test release notes",
                                    "assets": [
                                        {
                                            "name": INSTALLER_ASSET_NAME,
                                            "size": ib.len(),
                                            "browser_download_url": format!("http://127.0.0.1:{port}/{INSTALLER_ASSET_NAME}")
                                        },
                                        {
                                            "name": "update-manifest.json",
                                            "size": mb.len(),
                                            "browser_download_url": format!("http://127.0.0.1:{port}/update-manifest.json")
                                        },
                                        {
                                            "name": "update-manifest.json.sig",
                                            "size": sh.len(),
                                            "browser_download_url": format!("http://127.0.0.1:{port}/update-manifest.json.sig")
                                        }
                                    ]
                                });
                                Response::builder()
                                    .status(StatusCode::OK)
                                    .header(http::header::CONTENT_TYPE, "application/json")
                                    .body(Full::new(Bytes::from(
                                        serde_json::to_vec(&body).unwrap(),
                                    )))
                                    .unwrap()
                            }
                            "/update-manifest.json" => Response::builder()
                                .status(StatusCode::OK)
                                .body(Full::new(Bytes::from(mb)))
                                .unwrap(),
                            "/update-manifest.json.sig" => Response::builder()
                                .status(StatusCode::OK)
                                .body(Full::new(Bytes::from(sh)))
                                .unwrap(),
                            "/MPC-PE-Portable-Setup.exe" => Response::builder()
                                .status(StatusCode::OK)
                                .header(http::header::CONTENT_LENGTH, ib.len().to_string())
                                .body(Full::new(Bytes::from(ib)))
                                .unwrap(),
                            _ => Response::builder()
                                .status(StatusCode::NOT_FOUND)
                                .body(Full::new(Bytes::new()))
                                .unwrap(),
                        };
                        Ok::<_, Infallible>(resp)
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(io, svc)
                    .await;
            });
        }
    });
    addr
}

#[test]
fn version_comparison_and_host_allowlist_work_strictly() {
    assert_eq!(parse_version_tuple("1.9.3.1.4"), Some([1, 9, 3, 1, 4]));
    assert!(is_newer_version("1.9.3.1.3", "1.9.3.1.4"));
    assert!(is_newer_version("1.9.3.1.9", "1.9.3.1.10"));
    assert!(!is_newer_version("1.9.3.1.4", "1.9.3.1.4"));
    assert!(!is_newer_version("1.9.3.1.4", "1.9.3.1.5-beta"));

    assert!(is_allowed_update_url(
        &Url::parse("https://api.github.com/repos/devclownphp-sketch/MPC-PE/releases/latest")
            .unwrap(),
        false
    ));
    assert!(!is_allowed_update_url(
        &Url::parse("http://api.github.com/repos/x/y").unwrap(),
        false
    ));
    assert!(!is_allowed_update_url(
        &Url::parse("https://evil.example/MPC-BE-Stream-Portable-Setup.exe").unwrap(),
        false
    ));
}

#[tokio::test]
async fn signed_ed25519_update_verifies_and_rejects_tampering() {
    let rng = SystemRandom::new();
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).expect("keygen");
    let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).expect("kp");
    let pub_hex = hex_encode(kp.public_key().as_ref());

    let installer_bytes = b"fake-installer-payload-bytes-for-test".to_vec();
    let installer_sha = sha256_hex(&installer_bytes);

    let placeholder_manifest = UpdateManifest {
        schema: 1,
        channel: "main".to_string(),
        version: "1.9.3.1.5".to_string(),
        asset_name: INSTALLER_ASSET_NAME.to_string(),
        asset_url: "http://127.0.0.1:1/placeholder".to_string(),
        size_bytes: installer_bytes.len() as u64,
        sha256: installer_sha.clone(),
        published_at: "2026-12-18".to_string(),
        notes_markdown: "**StreamCore**\nUpdate test".to_string(),
    };
    let placeholder_bytes = serde_json::to_vec(&placeholder_manifest).unwrap();
    let placeholder_sig = hex_encode(kp.sign(&placeholder_bytes).as_ref());

    let addr = spawn_update_server(
        placeholder_bytes.clone(),
        placeholder_sig.clone(),
        installer_bytes.clone(),
        "1.9.3.1.5".to_string(),
    )
    .await;

    let mut real_manifest = placeholder_manifest;
    real_manifest.asset_url = format!("http://127.0.0.1:{}/{INSTALLER_ASSET_NAME}", addr.port());
    let real_bytes = serde_json::to_vec(&real_manifest).unwrap();
    let real_sig = hex_encode(kp.sign(&real_bytes).as_ref());

    assert!(verify_signed_manifest(&real_bytes, &real_sig, &pub_hex, true).is_ok());
    let mut tampered = real_bytes.clone();
    tampered[0] ^= 0x01;
    assert!(verify_signed_manifest(&tampered, &real_sig, &pub_hex, true).is_err());

    let other_pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).expect("keygen2");
    let other_kp = Ed25519KeyPair::from_pkcs8(other_pkcs8.as_ref()).expect("kp2");
    let other_pub_hex = hex_encode(other_kp.public_key().as_ref());
    assert!(verify_signed_manifest(&real_bytes, &real_sig, &other_pub_hex, true).is_err());

    let check_unsigned_err = check_update(
        "1.9.3.1.4",
        Some(&format!("http://127.0.0.1:{}/latest", addr.port())),
        Some(&other_pub_hex),
        true,
    )
    .await;
    assert!(check_unsigned_err.is_err());

    let same_ver_addr = spawn_update_server(
        real_bytes.clone(),
        real_sig.clone(),
        installer_bytes.clone(),
        "1.9.3.1.5".to_string(),
    )
    .await;
    let mut fixed_manifest = real_manifest.clone();
    fixed_manifest.asset_url = format!(
        "http://127.0.0.1:{}/{INSTALLER_ASSET_NAME}",
        same_ver_addr.port()
    );
    let fixed_bytes = serde_json::to_vec(&fixed_manifest).unwrap();
    let fixed_sig = hex_encode(kp.sign(&fixed_bytes).as_ref());
    let sync_addr = spawn_update_server(
        fixed_bytes,
        fixed_sig,
        installer_bytes.clone(),
        "1.9.3.1.5".to_string(),
    )
    .await;

    let ahead_check = check_update(
        "1.9.3.2.4",
        Some(&format!("http://127.0.0.1:{}/latest", sync_addr.port())),
        Some(&pub_hex),
        true,
    )
    .await
    .expect("ahead dev build should still get signed manifest for sync");
    assert!(!ahead_check.update_available);
    assert!(ahead_check.signed_verified);
    assert_eq!(ahead_check.latest_version.as_deref(), Some("1.9.3.1.5"));
    assert!(ahead_check.asset_url.is_some());
    assert_eq!(
        ahead_check.expected_sha256.as_deref(),
        Some(installer_sha.as_str())
    );

    let tmp_dir = std::env::temp_dir().join("mpcbe_sc_upd_test");
    let _ = std::fs::create_dir_all(&tmp_dir);
    let dest = tmp_dir.join("upd.exe");

    let bad_dl = download_verified_update(
        &format!("http://127.0.0.1:{}/{INSTALLER_ASSET_NAME}", addr.port()),
        &dest,
        Some(installer_bytes.len() as u64),
        Some("0000000000000000000000000000000000000000000000000000000000000000"),
        true,
    )
    .await;
    assert!(bad_dl.is_err());
    assert!(!dest.exists());

    let ok_dl = download_verified_update(
        &format!("http://127.0.0.1:{}/{INSTALLER_ASSET_NAME}", addr.port()),
        &dest,
        Some(installer_bytes.len() as u64),
        Some(&installer_sha),
        true,
    )
    .await
    .expect("valid download");
    assert_eq!(ok_dl.sha256, installer_sha);
    assert!(dest.exists());
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn settings_store_round_trips_clamps_and_recovers_corrupt_json() {
    let dir = std::env::temp_dir().join("mpcbe_sc_settings_test");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("settings.json");

    let s = StreamCoreSettings {
        seek_small_ms: 10,
        seek_med_ms: 5000,
        seek_large_ms: 9_999_999,
        seek_coalesce_ms: 999,
        hud_mask: 0xFF,
        yt_dlp_enabled: true,
        yt_dlp_path: "yt-dlp.exe".to_string(),
        ..StreamCoreSettings::default()
    };
    s.save_atomic(&file).expect("save");
    let loaded = StreamCoreSettings::load_or_default(&file);
    assert_eq!(loaded.seek_small_ms, 100);
    assert_eq!(loaded.seek_med_ms, 5000);
    assert_eq!(loaded.seek_large_ms, 3_600_000);
    assert_eq!(loaded.seek_coalesce_ms, 500);
    assert_eq!(loaded.hud_mask, 0x1F);
    assert!(loaded.yt_dlp_enabled);

    std::fs::write(&file, b"{corrupt").expect("write corrupt");
    let fallback = StreamCoreSettings::load_or_default(&file);
    assert_eq!(fallback, StreamCoreSettings::default());
    let _ = std::fs::remove_dir_all(&dir);
}
