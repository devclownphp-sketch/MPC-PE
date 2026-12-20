use pe_palette::{
    LiveStatsSnapshot, PaletteAction, default_palette_actions, format_stats_overlay,
    fuzzy_filter_actions,
};
use pe_types::HdrMetadataKind;

#[test]
fn default_actions_cover_core_commands_and_round_trip_serde() {
    let actions = default_palette_actions();
    let expected_ids = [
        "file.open",
        "app.options",
        "queue.next",
        "view.stats",
        "theme.pink_dark",
        "theme.default_black",
        "theme.pink_light",
        "audio.night_mode",
        "audio.flat",
        "audio.bass_boost",
        "playback.skip_intro",
        "shader.anime_crisp",
        "shader.deband",
        "shader.off",
        "library.bookmark_scene",
        "view.fullscreen",
        "app.check_updates",
    ];
    for id in expected_ids {
        assert!(
            actions.iter().any(|a| a.id == id),
            "missing default action {id}"
        );
    }

    let open = actions.iter().find(|a| a.id == "file.open").expect("open");
    assert_eq!(open.shortcut, "Ctrl+O");
    let options = actions
        .iter()
        .find(|a| a.id == "app.options")
        .expect("options");
    assert_eq!(options.shortcut, "O");
    let next = actions.iter().find(|a| a.id == "queue.next").expect("next");
    assert_eq!(next.shortcut, "Ctrl+Shift+N");
    let stats = actions
        .iter()
        .find(|a| a.id == "view.stats")
        .expect("stats");
    assert_eq!(stats.shortcut, "Shift+I");
    let fs = actions
        .iter()
        .find(|a| a.id == "view.fullscreen")
        .expect("fullscreen");
    assert_eq!(fs.shortcut, "Alt+Enter");

    let json = serde_json::to_string(&actions).expect("serialize");
    let decoded: Vec<PaletteAction> = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, actions);
}

#[test]
fn fuzzy_filter_handles_empty_limits_multiword_and_subsequence() {
    let actions = default_palette_actions();

    assert!(fuzzy_filter_actions(&actions, "open", 0).is_empty());

    let default_top = fuzzy_filter_actions(&actions, "   ", 4);
    assert_eq!(default_top.len(), 4);
    assert_eq!(default_top[0].0.id, actions[0].id);
    assert_eq!(default_top[0].1, 0);

    let pink_dark = fuzzy_filter_actions(&actions, "pink dark", 5);
    assert_eq!(pink_dark[0].0.id, "theme.pink_dark");
    assert!(!pink_dark.iter().any(|(a, _)| a.id == "theme.pink_light"));

    let cross_field = fuzzy_filter_actions(&actions, "shift stats", 5);
    assert!(!cross_field.is_empty());
    assert_eq!(cross_field[0].0.id, "view.stats");

    let subseq = fuzzy_filter_actions(&actions, "bks", 5);
    assert!(subseq.iter().any(|(a, _)| a.id == "library.bookmark_scene"));

    let anime = fuzzy_filter_actions(&actions, "ANIME CRISP", 2);
    assert_eq!(anime[0].0.id, "shader.anime_crisp");

    let capped = fuzzy_filter_actions(&actions, "theme", 2);
    assert_eq!(capped.len(), 2);
    assert!(capped[0].1 >= capped[1].1);

    assert!(fuzzy_filter_actions(&actions, "no_such_command_xyz", 10).is_empty());
    assert!(fuzzy_filter_actions(&actions, "café", 10).is_empty());
}

#[test]
fn stats_overlay_is_aligned_and_sanitizes_control_characters() {
    let snap = LiveStatsSnapshot {
        title: "Episode\n01\r\t\x1b[31m\x00Special".to_string(),
        container: "Matroska\x07".to_string(),
        video_codec: "HEVC".to_string(),
        width: 3840,
        height: 2160,
        fps: 23.976,
        dropped_frames: 2,
        hdr_kind: HdrMetadataKind::DolbyVision,
        audio_codec: "EAC3".to_string(),
        audio_channels: 6,
        bitrate_mbps: 18.5,
        dl_mbps: 64.25,
        ping_ms: 21,
        ahead_mb: 42.125,
        buf_mb: 128.0,
        theme_name: "Pink Dark\x1b\nInjected".to_string(),
        ..LiveStatsSnapshot::default()
    };

    let overlay = format_stats_overlay(&snap);
    let lines: Vec<&str> = overlay.lines().collect();
    assert_eq!(lines.len(), 8);
    assert!(!overlay.chars().any(|c| c.is_control() && c != '\n'));
    assert!(overlay.contains("Episode 01 [31mSpecial"));
    assert!(overlay.contains("Matroska"));
    assert!(overlay.contains("3840x2160 @ 23.98 fps | Dolby Vision | Dropped: 2"));
    assert!(overlay.contains("EAC3 | 5.1"));
    assert!(overlay.contains("18.50 Mbps avg | DL: 64.25 Mbps | Ping: 21 ms"));
    assert!(
        overlay.contains("Ahead 42.12 MB | Total 128.00 MB")
            || overlay.contains("Ahead 42.13 MB | Total 128.00 MB")
    );
    assert!(overlay.contains("Pink Dark Injected"));

    for line in &lines[1..] {
        assert_eq!(line.find(':'), Some(10), "misaligned line: {line}");
    }
}

#[test]
fn stats_overlay_clamps_non_finite_values_and_empty_strings() {
    let snap = LiveStatsSnapshot {
        fps: f64::NAN,
        bitrate_mbps: f64::INFINITY,
        dl_mbps: -5.0,
        ahead_mb: f64::NEG_INFINITY,
        buf_mb: f64::NAN,
        title: "\n\r\t\x1b".to_string(),
        ..LiveStatsSnapshot::default()
    };

    let overlay = format_stats_overlay(&snap);
    assert!(!overlay.contains("NaN"));
    assert!(!overlay.contains("inf"));
    assert!(overlay.contains("Title     : -"));
    assert!(overlay.contains("0.00 fps | SDR | Dropped: 0"));
    assert!(overlay.contains("0.00 Mbps avg | DL: 0.00 Mbps | Ping: 0 ms"));
    assert!(overlay.contains("Ahead 0.00 MB | Total 0.00 MB"));
}
