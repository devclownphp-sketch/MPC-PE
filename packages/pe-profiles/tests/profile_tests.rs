use std::path::PathBuf;

use pe_profiles::{
    AudioPresetHint, AutoProfileRule, BuiltinRuleKind, HdrToneMapHint, MediaProfileContext,
    ProfileRecommendation, ProfileRuleEngine, ProfileTag, ProfileTrigger, ShaderChainPlan,
    ShaderDirectoryReport, ShaderPreset, ShaderVerifyError, SubtitleFormatHint,
    evaluate_default_profile, format_mpc_shader_list, shader_filename_from_label,
    validate_shader_label, verify_shader_directory,
};
use pe_types::{
    ColorPrimaries, ColorRange, ColorTransfer, HdrMetadataKind, MediaContainer, MediaResolution,
};

#[test]
fn hdr_triggers_on_metadata_transfer_and_primaries() {
    for kind in [
        HdrMetadataKind::Hdr10,
        HdrMetadataKind::Hdr10Plus,
        HdrMetadataKind::Hlg,
        HdrMetadataKind::DolbyVision,
    ] {
        let ctx = MediaProfileContext {
            title_or_filename: "Movie.2024.1080p.mkv".to_string(),
            hdr_kind: kind,
            ..Default::default()
        };
        let rec = evaluate_default_profile(&ctx);
        assert!(rec.hdr_passthrough_recommended);
        assert_eq!(rec.tone_mapping_hint, HdrToneMapHint::PassthroughOrAuto);
        assert_eq!(rec.shader_preset, ShaderPreset::Off);
        assert!(rec.matched_tags.contains(&ProfileTag::Hdr));
    }

    let pq_ctx = MediaProfileContext {
        color_transfer: ColorTransfer::PqSmpte2084,
        ..Default::default()
    };
    assert!(evaluate_default_profile(&pq_ctx).hdr_passthrough_recommended);

    let hlg_ctx = MediaProfileContext {
        color_transfer: ColorTransfer::HlgStdB67,
        ..Default::default()
    };
    assert!(evaluate_default_profile(&hlg_ctx).hdr_passthrough_recommended);

    let bt2020_ctx = MediaProfileContext {
        color_primaries: ColorPrimaries::Bt2020,
        ..Default::default()
    };
    assert!(evaluate_default_profile(&bt2020_ctx).hdr_passthrough_recommended);
}

#[test]
fn anime_triggers_accurately_without_movie_false_positives() {
    let anime_samples = [
        "[SubsPlease] Frieren - 01 (1080p) [ABCDEF12].mkv",
        "[HorribleSubs] Mob Psycho 100 - 12 [720p].mkv",
        "[EMBER] Dungeon Meshi - 05 [1080p].mkv",
        "[Erai-raws] Solo Leveling - 03 [1080p][Multiple Subtitle].mkv",
        "Classic.Anime.Movie.1997.1080p.mkv",
        "Show.Name.S01E01.Hi10P.1080p.mkv",
        "Episode.04.1080p.10bit.x265.mkv",
    ];

    for title in anime_samples {
        let ctx = MediaProfileContext {
            title_or_filename: title.to_string(),
            container: MediaContainer::Matroska,
            resolution: MediaResolution::new(1920, 1080),
            ..Default::default()
        };
        let rec = evaluate_default_profile(&ctx);
        assert!(
            rec.matched_tags.contains(&ProfileTag::Anime),
            "expected Anime match for {title}"
        );
        assert_eq!(rec.shader_preset, ShaderPreset::AnimeCrisp);
    }

    let ass_ctx = MediaProfileContext {
        title_or_filename: "Episode 02.mkv".to_string(),
        subtitle_format: SubtitleFormatHint::Ass,
        subtitle_track_count: 1,
        ..Default::default()
    };
    assert_eq!(
        evaluate_default_profile(&ass_ctx).shader_preset,
        ShaderPreset::AnimeCrisp
    );

    let ssa_ctx = MediaProfileContext {
        title_or_filename: "Fansub.Episode.03.ssa".to_string(),
        ..Default::default()
    };
    assert!(
        evaluate_default_profile(&ssa_ctx)
            .matched_tags
            .contains(&ProfileTag::Anime)
    );

    let movie_false_positive_checks = [
        MediaProfileContext {
            title_or_filename: "The.Dark.Knight.2008.1080p.BluRay.x264.mkv".to_string(),
            container: MediaContainer::Matroska,
            resolution: MediaResolution::new(1920, 1080),
            subtitle_format: SubtitleFormatHint::Srt,
            ..Default::default()
        },
        MediaProfileContext {
            title_or_filename: "Dune.Part.Two.2024.2160p.UHD.BluRay.x265.10bit.HDR10.mkv"
                .to_string(),
            container: MediaContainer::Matroska,
            resolution: MediaResolution::new(3840, 2160),
            hdr_kind: HdrMetadataKind::Hdr10,
            subtitle_format: SubtitleFormatHint::Pgs,
            ..Default::default()
        },
        MediaProfileContext {
            title_or_filename: "Animated.Short.Film.2023.1080p.WEB-DL.mp4".to_string(),
            container: MediaContainer::Mp4,
            resolution: MediaResolution::new(1920, 1080),
            ..Default::default()
        },
        MediaProfileContext {
            title_or_filename: "Animal.Kingdom.S01E01.1080p.mkv".to_string(),
            container: MediaContainer::Matroska,
            resolution: MediaResolution::new(1920, 1080),
            ..Default::default()
        },
        MediaProfileContext {
            title_or_filename: "Kick-Ass.2010.1080p.BluRay.mkv".to_string(),
            container: MediaContainer::Matroska,
            resolution: MediaResolution::new(1920, 1080),
            ..Default::default()
        },
    ];

    for ctx in movie_false_positive_checks {
        let rec = evaluate_default_profile(&ctx);
        assert!(
            !rec.matched_tags.contains(&ProfileTag::Anime),
            "unexpected Anime false positive for {}",
            ctx.title_or_filename
        );
    }
}

#[test]
fn four_k_detection_and_edge_resolutions() {
    let uhd = MediaProfileContext {
        title_or_filename: "Nature.Documentary.2160p.mkv".to_string(),
        resolution: MediaResolution::new(3840, 2160),
        ..Default::default()
    };
    let uhd_rec = evaluate_default_profile(&uhd);
    assert!(uhd_rec.matched_tags.contains(&ProfileTag::FourK));
    assert_eq!(uhd_rec.shader_preset, ShaderPreset::Off);

    let dci_4k = MediaProfileContext {
        resolution: MediaResolution::new(4096, 2160),
        ..Default::default()
    };
    assert!(
        evaluate_default_profile(&dci_4k)
            .matched_tags
            .contains(&ProfileTag::FourK)
    );

    let fhd = MediaProfileContext {
        resolution: MediaResolution::new(1920, 1080),
        ..Default::default()
    };
    assert!(
        !evaluate_default_profile(&fhd)
            .matched_tags
            .contains(&ProfileTag::FourK)
    );

    let zero = MediaProfileContext::default();
    let zero_rec = evaluate_default_profile(&zero);
    assert!(zero_rec.matched_rule_ids.is_empty());
    assert_eq!(zero_rec.shader_preset, ShaderPreset::Off);
    assert!(!zero_rec.night_mode_recommended);
    assert!(!zero_rec.hdr_passthrough_recommended);
}

#[test]
fn night_audio_window_and_edge_hours() {
    for hour in [22u8, 23, 0, 5] {
        let ctx = MediaProfileContext {
            local_hour: Some(hour),
            ..Default::default()
        };
        let rec = evaluate_default_profile(&ctx);
        assert!(
            rec.night_mode_recommended,
            "expected night mode at hour {hour}"
        );
        assert_eq!(rec.audio_preset, AudioPresetHint::NightDialogue);
        assert!(rec.matched_tags.contains(&ProfileTag::NightAudio));
    }

    for hour in [6u8, 12, 21, 25] {
        let ctx = MediaProfileContext {
            local_hour: Some(hour),
            ..Default::default()
        };
        let rec = evaluate_default_profile(&ctx);
        assert!(
            !rec.night_mode_recommended,
            "did not expect night mode at hour {hour}"
        );
        assert_eq!(rec.audio_preset, AudioPresetHint::Flat);
    }

    let preferred_day = MediaProfileContext {
        local_hour: Some(12),
        night_audio_preferred: true,
        ..Default::default()
    };
    let pref_rec = evaluate_default_profile(&preferred_day);
    assert!(pref_rec.night_mode_recommended);
    assert_eq!(pref_rec.audio_preset, AudioPresetHint::NightDialogue);
}

#[test]
fn combined_rules_and_priority_conflict_resolution() {
    let anime_night = MediaProfileContext {
        title_or_filename: "[SubsPlease] Show - 10 (1080p).mkv".to_string(),
        container: MediaContainer::Matroska,
        resolution: MediaResolution::new(1920, 1080),
        local_hour: Some(23),
        ..Default::default()
    };
    let rec = evaluate_default_profile(&anime_night);
    assert_eq!(rec.shader_preset, ShaderPreset::AnimeCrisp);
    assert!(rec.night_mode_recommended);
    assert_eq!(rec.audio_preset, AudioPresetHint::NightDialogue);
    assert_eq!(
        rec.matched_tags,
        vec![ProfileTag::Anime, ProfileTag::NightAudio]
    );

    let anime_4k_sdr = MediaProfileContext {
        title_or_filename: "[EMBER] Movie (2160p).mkv".to_string(),
        resolution: MediaResolution::new(3840, 2160),
        ..Default::default()
    };
    let rec_4k_anime = evaluate_default_profile(&anime_4k_sdr);
    assert_eq!(rec_4k_anime.shader_preset, ShaderPreset::AnimeCrisp);
    assert!(rec_4k_anime.matched_tags.contains(&ProfileTag::Anime));
    assert!(rec_4k_anime.matched_tags.contains(&ProfileTag::FourK));

    let hdr_anime = MediaProfileContext {
        title_or_filename: "[SubsPlease] HDR OVA (2160p).mkv".to_string(),
        resolution: MediaResolution::new(3840, 2160),
        hdr_kind: HdrMetadataKind::Hdr10,
        ..Default::default()
    };
    let rec_hdr_anime = evaluate_default_profile(&hdr_anime);
    assert_eq!(rec_hdr_anime.shader_preset, ShaderPreset::Off);
    assert!(rec_hdr_anime.hdr_passthrough_recommended);
    assert!(rec_hdr_anime.matched_tags.contains(&ProfileTag::Hdr));
    assert!(rec_hdr_anime.matched_tags.contains(&ProfileTag::Anime));
}

#[test]
fn custom_rules_override_and_toggle_cleanly() {
    let mut engine = ProfileRuleEngine::new_with_builtins();
    engine.add_rule(AutoProfileRule {
        id: "custom.cinema_surround".to_string(),
        name: "1080p Surround Cinema".to_string(),
        enabled: true,
        priority: 500,
        tag: ProfileTag::Cinema,
        match_all: true,
        triggers: vec![
            ProfileTrigger::ContainerIs(MediaContainer::Matroska),
            ProfileTrigger::MinWidth(1920),
            ProfileTrigger::MinAudioChannels(6),
        ],
        shader_preset: Some(ShaderPreset::CinemaSharpen),
        audio_preset: Some(AudioPresetHint::Cinema),
        night_mode: None,
        hdr_passthrough: None,
        tone_mapping_hint: None,
    });

    engine.add_rule(AutoProfileRule {
        id: "custom.hdr_tonemap".to_string(),
        name: "Force SDR Tone Map".to_string(),
        enabled: true,
        priority: 600,
        tag: ProfileTag::Custom,
        match_all: false,
        triggers: vec![
            ProfileTrigger::HdrKindIs(HdrMetadataKind::Hdr10Plus),
            ProfileTrigger::KeywordInTitle("sdr-map".to_string()),
        ],
        shader_preset: Some(ShaderPreset::Deband),
        audio_preset: None,
        night_mode: None,
        hdr_passthrough: Some(false),
        tone_mapping_hint: Some(HdrToneMapHint::ToneMapToSdr),
    });

    let cinema_ctx = MediaProfileContext {
        title_or_filename: "Blade.Runner.2049.1080p.mkv".to_string(),
        container: MediaContainer::Matroska,
        resolution: MediaResolution::new(1920, 1080),
        audio_channels: 6,
        audio_track_count: 1,
        local_hour: Some(23),
        ..Default::default()
    };
    let rec = engine.evaluate(&cinema_ctx);
    assert_eq!(rec.shader_preset, ShaderPreset::CinemaSharpen);
    assert_eq!(rec.audio_preset, AudioPresetHint::Cinema);
    assert!(rec.night_mode_recommended);
    assert!(rec.matched_tags.contains(&ProfileTag::Cinema));

    let hdr_override_ctx = MediaProfileContext {
        title_or_filename: "Demo.HDR10Plus.mkv".to_string(),
        hdr_kind: HdrMetadataKind::Hdr10Plus,
        ..Default::default()
    };
    let hdr_rec = engine.evaluate(&hdr_override_ctx);
    assert_eq!(hdr_rec.shader_preset, ShaderPreset::Deband);
    assert!(!hdr_rec.hdr_passthrough_recommended);
    assert_eq!(hdr_rec.tone_mapping_hint, HdrToneMapHint::ToneMapToSdr);

    assert!(engine.set_rule_enabled("custom.hdr_tonemap", false));
    let after_disable = engine.evaluate(&hdr_override_ctx);
    assert_eq!(after_disable.shader_preset, ShaderPreset::Off);
    assert!(after_disable.hdr_passthrough_recommended);

    assert!(engine.set_builtin_enabled(BuiltinRuleKind::Hdr, false));
    assert!(!engine.is_builtin_enabled(BuiltinRuleKind::Hdr));
    let after_builtin_off = engine.evaluate(&hdr_override_ctx);
    assert!(!after_builtin_off.hdr_passthrough_recommended);

    assert!(engine.remove_rule("custom.cinema_surround"));
    assert_eq!(engine.custom_rules().len(), 1);
}

#[test]
fn custom_hour_window_and_empty_triggers() {
    let mut engine = ProfileRuleEngine::empty();
    engine.add_rule(AutoProfileRule {
        id: "custom.empty".to_string(),
        name: "Empty".to_string(),
        enabled: true,
        priority: 100,
        tag: ProfileTag::Custom,
        match_all: true,
        triggers: Vec::new(),
        shader_preset: Some(ShaderPreset::Deband),
        audio_preset: None,
        night_mode: None,
        hdr_passthrough: None,
        tone_mapping_hint: None,
    });
    engine.add_rule(AutoProfileRule {
        id: "custom.day_vocal".to_string(),
        name: "Daytime Vocal".to_string(),
        enabled: true,
        priority: 100,
        tag: ProfileTag::Custom,
        match_all: true,
        triggers: vec![ProfileTrigger::HourWindow {
            start_hour: 9,
            end_hour: 17,
        }],
        shader_preset: None,
        audio_preset: Some(AudioPresetHint::VocalClarity),
        night_mode: Some(false),
        hdr_passthrough: None,
        tone_mapping_hint: None,
    });

    let rec_day = engine.evaluate(&MediaProfileContext {
        local_hour: Some(12),
        ..Default::default()
    });
    assert_eq!(rec_day.matched_rule_ids, vec!["custom.day_vocal"]);
    assert_eq!(rec_day.audio_preset, AudioPresetHint::VocalClarity);

    let rec_night = engine.evaluate(&MediaProfileContext {
        local_hour: Some(23),
        ..Default::default()
    });
    assert!(rec_night.matched_rule_ids.is_empty());
}

#[test]
fn all_four_shader_presets_and_ini_formatting() {
    assert_eq!(ShaderPreset::all().len(), 4);
    assert_eq!(ShaderPreset::Off.display_name(), "Off");
    assert_eq!(ShaderPreset::AnimeCrisp.display_name(), "Anime Crisp");
    assert_eq!(ShaderPreset::Deband.display_name(), "Deband");
    assert_eq!(ShaderPreset::CinemaSharpen.display_name(), "Cinema Sharpen");

    assert_eq!(
        ShaderPreset::from_id("Anime Crisp"),
        Some(ShaderPreset::AnimeCrisp)
    );
    assert_eq!(ShaderPreset::from_id("deband"), Some(ShaderPreset::Deband));
    assert_eq!(
        ShaderPreset::from_id("cinema-sharpen"),
        Some(ShaderPreset::CinemaSharpen)
    );
    assert_eq!(ShaderPreset::from_id("off"), Some(ShaderPreset::Off));
    assert_eq!(ShaderPreset::from_id("unknown"), None);

    let off = ShaderPreset::Off.plan();
    assert!(!off.is_active());
    assert!(off.unique_shader_files().is_empty());
    assert_eq!(off.d3d11_post_scale_ini(), "");

    let anime = ShaderPreset::AnimeCrisp.plan();
    assert!(anime.is_active());
    assert_eq!(anime.pre_resize_ini(), "Debanding|");
    assert_eq!(anime.post_resize_ini(), "Edge sharpen|LumaSharpen|");
    assert_eq!(
        anime.d3d11_post_scale_ini(),
        "Debanding|Edge sharpen|LumaSharpen|"
    );
    assert_eq!(
        anime.unique_shader_files(),
        vec![
            "Debanding.hlsl".to_string(),
            "Edge sharpen.hlsl".to_string(),
            "LumaSharpen.hlsl".to_string()
        ]
    );

    let deband = ShaderPreset::Deband.plan();
    assert_eq!(deband.pre_resize_ini(), "Debanding|");
    assert_eq!(deband.d3d11_post_scale_ini(), "Debanding|");

    let cinema = ShaderPreset::CinemaSharpen.plan();
    assert_eq!(cinema.post_resize_ini(), "Adaptive sharpen|");
    assert_eq!(cinema.d3d11_post_scale_ini(), "Adaptive sharpen|");

    assert_eq!(format_mpc_shader_list(&["A", "B"]), "A|B|");
}

#[test]
fn shader_label_and_directory_traversal_protection() {
    assert!(validate_shader_label("Debanding"));
    assert!(validate_shader_label("Edge sharpen"));
    assert!(!validate_shader_label(""));
    assert!(!validate_shader_label(".."));
    assert!(!validate_shader_label("..sub"));
    assert!(!validate_shader_label("sub/Debanding"));
    assert!(!validate_shader_label("sub\\Debanding"));
    assert!(!validate_shader_label("Debanding.hlsl"));
    assert!(!validate_shader_label("Debanding|Edge"));
    assert!(shader_filename_from_label("../evil").is_err());

    let bad_plan = ShaderChainPlan {
        preset: ShaderPreset::Deband,
        display_name: "Bad".to_string(),
        description: "Bad".to_string(),
        pre_resize_labels: vec!["../Debanding".to_string()],
        post_resize_labels: Vec::new(),
        d3d11_post_scale_labels: Vec::new(),
    };
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let traversal_err =
        verify_shader_directory(&ShaderPreset::Deband.plan(), &manifest_dir.join(".."));
    assert!(matches!(
        traversal_err,
        Err(ShaderVerifyError::InvalidDirectoryPath(_))
    ));

    let shaders11_dir = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(|root| root.join("apps/windows/mpc-be-1.9.3/distrib/Shaders11"));
    if let Some(dir) = shaders11_dir
        && dir.is_dir()
    {
        for preset in ShaderPreset::all() {
            let report = verify_shader_directory(&preset.plan(), &dir)
                .expect("bundled Shaders11 directory should verify cleanly");
            assert!(
                report.is_complete(),
                "missing bundled shaders for {:?}: {:?}",
                preset,
                report.missing_files
            );
        }
        assert!(matches!(
            verify_shader_directory(&bad_plan, &dir),
            Err(ShaderVerifyError::InvalidShaderLabel(_))
        ));
    }

    let shaders9_dir = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(|root| root.join("apps/windows/mpc-be-1.9.3/distrib/Shaders"));
    if let Some(dir) = shaders9_dir
        && dir.is_dir()
    {
        for preset in ShaderPreset::all() {
            let report = verify_shader_directory(&preset.plan(), &dir)
                .expect("bundled Shaders directory should verify cleanly");
            assert!(
                report.is_complete(),
                "missing bundled DX9 shaders for {:?}: {:?}",
                preset,
                report.missing_files
            );
        }
    }
}

#[test]
fn serde_round_trips_all_public_structs() {
    let ctx = MediaProfileContext {
        title_or_filename: "[SubsPlease] Test - 01.mkv".to_string(),
        container: MediaContainer::Matroska,
        resolution: MediaResolution::new(1920, 1080),
        hdr_kind: HdrMetadataKind::Sdr,
        color_transfer: ColorTransfer::Bt709,
        color_primaries: ColorPrimaries::Bt709,
        color_range: ColorRange::Limited,
        audio_track_count: 2,
        audio_channels: 2,
        subtitle_format: SubtitleFormatHint::Ass,
        subtitle_track_count: 1,
        local_hour: Some(23),
        night_audio_preferred: false,
    };
    let ctx_json = serde_json::to_string(&ctx).expect("serialize context");
    let ctx_back: MediaProfileContext =
        serde_json::from_str(&ctx_json).expect("deserialize context");
    assert_eq!(ctx, ctx_back);

    let mut engine = ProfileRuleEngine::new_with_builtins();
    engine.add_rule(AutoProfileRule {
        id: "custom.roundtrip".to_string(),
        name: "Roundtrip".to_string(),
        enabled: true,
        priority: 300,
        tag: ProfileTag::Custom,
        match_all: false,
        triggers: vec![ProfileTrigger::IsHdr, ProfileTrigger::Is4kOrHigher],
        shader_preset: Some(ShaderPreset::CinemaSharpen),
        audio_preset: Some(AudioPresetHint::BassBoost),
        night_mode: Some(false),
        hdr_passthrough: Some(true),
        tone_mapping_hint: Some(HdrToneMapHint::PassthroughOrAuto),
    });

    let engine_json = serde_json::to_string(&engine).expect("serialize engine");
    let engine_back: ProfileRuleEngine =
        serde_json::from_str(&engine_json).expect("deserialize engine");
    assert_eq!(engine, engine_back);

    let rec = engine_back.evaluate(&ctx);
    let rec_json = serde_json::to_string(&rec).expect("serialize recommendation");
    let rec_back: ProfileRecommendation =
        serde_json::from_str(&rec_json).expect("deserialize recommendation");
    assert_eq!(rec, rec_back);

    let report = ShaderDirectoryReport {
        preset: ShaderPreset::Deband,
        verified_files: vec!["Debanding.hlsl".to_string()],
        missing_files: Vec::new(),
    };
    let report_json = serde_json::to_string(&report).expect("serialize report");
    let report_back: ShaderDirectoryReport =
        serde_json::from_str(&report_json).expect("deserialize report");
    assert_eq!(report, report_back);
}
