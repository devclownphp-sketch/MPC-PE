use pe_settings::{PeSettings, SETTINGS_SCHEMA_VERSION};

#[test]
fn settings_defaults_clamping_and_legacy_json_compat() {
    let legacy = r#"{"seek_small_ms":50,"hud_mask":255,"yt_dlp_enabled":true}"#;
    let parsed: PeSettings = serde_json::from_str(legacy).expect("parse legacy");
    let clamped = parsed.clamped();
    assert_eq!(clamped.schema_version, SETTINGS_SCHEMA_VERSION);
    assert_eq!(clamped.seek_small_ms, 100);
    assert_eq!(clamped.hud_mask, 0x1F);
    assert!(clamped.yt_dlp_enabled);
    assert!(clamped.pink_accent_enabled);
    assert_eq!(clamped.bass_redirect_cutoff_hz, 120);
    assert_eq!(clamped.subtitle_scale_pct, 100);

    let dir = std::env::temp_dir().join("mpc_pe_settings_crate_test");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("pe-settings.json");

    let custom = PeSettings {
        subtitle_delay_ms: -999_999,
        subtitle_scale_pct: 999,
        bass_redirect_cutoff_hz: 10,
        auto_update_check_days: 9999,
        yt_dlp_path: "a\0b".to_string(),
        ..PeSettings::default()
    };
    let saved = custom.save_atomic(&file).expect("save");
    assert_eq!(saved.subtitle_delay_ms, -60_000);
    assert_eq!(saved.subtitle_scale_pct, 300);
    assert_eq!(saved.bass_redirect_cutoff_hz, 40);
    assert_eq!(saved.auto_update_check_days, 365);
    assert!(saved.yt_dlp_path.is_empty());

    let reloaded = PeSettings::load_or_default(&file);
    assert_eq!(reloaded, saved);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_rejects_blank_path_and_recovers_oversize_or_corrupt() {
    let s = PeSettings::default();
    assert!(s.save_atomic(std::path::Path::new("")).is_err());
    assert!(
        s.save_atomic(std::path::Path::new("C:\\temp\\bad.exe"))
            .is_err()
    );
    assert!(
        s.save_atomic(std::path::Path::new("C:\\temp\\..\\escape.json"))
            .is_err()
    );
    assert!(
        s.save_atomic(std::path::Path::new("C:\\temp\\bad.exe"))
            .is_err()
    );
    assert!(
        s.save_atomic(std::path::Path::new("C:\\temp\\..\\escape.json"))
            .is_err()
    );

    let dir = std::env::temp_dir().join("mpc_pe_settings_corrupt_test");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("corrupt.json");
    std::fs::write(&file, vec![b'x'; 300 * 1024]).expect("write big");
    assert_eq!(PeSettings::load_or_default(&file), PeSettings::default());
    let _ = std::fs::remove_dir_all(&dir);
}
