use pe_subtitles::{
    SubtitleCue, SubtitleFormat, SubtitleTrack, auto_parse_text, clean_track_sdh, export_srt,
    rescale_track_fps, shift_track_ms, strip_sdh_annotations,
};
use pe_types::ReferenceTime;

fn make_cue(index: usize, start_ms: i64, end_ms: i64, text: &str) -> SubtitleCue {
    SubtitleCue {
        index,
        start: ReferenceTime::from_millis(start_ms),
        end: ReferenceTime::from_millis(end_ms),
        text: text.to_string(),
        style: "Default".to_string(),
        actor: String::new(),
        layer: 0,
    }
}

#[test]
fn strip_sdh_removes_brackets_parens_music_and_speaker_prefixes() {
    assert_eq!(strip_sdh_annotations("[door slams]"), "");
    assert_eq!(strip_sdh_annotations("(music playing)"), "");
    assert_eq!(strip_sdh_annotations("♪ Never gonna give you up ♪"), "");
    assert_eq!(
        strip_sdh_annotations("JOHN: Hello   [sighs]   there."),
        "Hello there."
    );
    assert_eq!(
        strip_sdh_annotations("NARRATOR (V.O.): Once upon a time."),
        "Once upon a time."
    );
    assert_eq!(
        strip_sdh_annotations("DR. SMITH: We must go.\n(thunder rumbles)\nNow!"),
        "We must go.\nNow!"
    );
    assert_eq!(
        strip_sdh_annotations("- MAN #1: Stop!\n- OFFICER 2: Freeze!"),
        "- Stop!\n- Freeze!"
    );
    assert_eq!(strip_sdh_annotations("JOHN: [sighs]"), "");
    assert_eq!(strip_sdh_annotations("- [sighs]"), "");
    assert_eq!(
        strip_sdh_annotations("♪ Line one\nLine two ♪\nReal dialogue."),
        "Real dialogue."
    );
    assert_eq!(strip_sdh_annotations("Wait[sighs]here"), "Wait here");
    assert_eq!(strip_sdh_annotations("Wait[sighs]."), "Wait.");
    assert_eq!(
        strip_sdh_annotations("[outer [inner]] Keep this."),
        "Keep this."
    );
}

#[test]
fn strip_sdh_preserves_normal_dialogue_and_edge_cases() {
    assert_eq!(strip_sdh_annotations("Hello: world"), "Hello: world");
    assert_eq!(strip_sdh_annotations("Time is 12:30"), "Time is 12:30");
    assert_eq!(strip_sdh_annotations("Ratio 16:9"), "Ratio 16:9");
    assert_eq!(strip_sdh_annotations("I: agree"), "I: agree");
    assert_eq!(
        strip_sdh_annotations("Unclosed (parenthesis stays"),
        "Unclosed (parenthesis stays"
    );
    assert_eq!(
        strip_sdh_annotations("♪ Single note lyric"),
        "Single note lyric"
    );
    assert_eq!(
        strip_sdh_annotations("Line one\n\nLine two\t  end"),
        "Line one\nLine two end"
    );
}

#[test]
fn clean_track_sdh_drops_empty_cues_and_preserves_metadata() {
    let mut track = SubtitleTrack::new(
        SubtitleFormat::Srt,
        vec![
            make_cue(1, 1_000, 2_000, "[music playing]"),
            make_cue(2, 2_500, 4_500, "ALICE: (laughs) Hello!"),
            make_cue(3, 5_000, 6_000, "♪ instrumental ♪"),
            make_cue(4, 6_500, 8_000, "BOB: Good evening.\n[door closes]"),
        ],
    );
    track.title = Some("Episode 1".to_string());
    track.play_res_x = Some(1920);
    track.play_res_y = Some(1080);

    let cleaned = clean_track_sdh(&track);
    assert_eq!(cleaned.format, SubtitleFormat::Srt);
    assert_eq!(cleaned.title.as_deref(), Some("Episode 1"));
    assert_eq!(cleaned.play_res_x, Some(1920));
    assert_eq!(cleaned.play_res_y, Some(1080));
    assert_eq!(cleaned.len(), 2);
    assert_eq!(cleaned.cues()[0].text, "Hello!");
    assert_eq!(cleaned.cues()[0].index, 1);
    assert_eq!(cleaned.cues()[1].text, "Good evening.");
    assert_eq!(cleaned.cues()[1].index, 2);
}

#[test]
fn rescale_track_fps_converts_pal_ntsc_and_rejects_invalid_fps() {
    let track = SubtitleTrack::new(
        SubtitleFormat::Srt,
        vec![make_cue(1, 100_000, 105_000, "Test")],
    );

    let pal_to_ntsc = rescale_track_fps(&track, 25.0, 23.976_023_976).expect("valid pal to ntsc");
    let expected_start = 100_000.0 * (25.0 / 23.976_023_976);
    assert!((pal_to_ntsc.cues()[0].start.to_secs_f64() * 1_000.0 - expected_start).abs() < 0.01);

    let round_trip =
        rescale_track_fps(&pal_to_ntsc, 23.976_023_976, 25.0).expect("valid ntsc to pal");
    assert_eq!(round_trip.cues()[0].start.to_millis(), 100_000);
    assert_eq!(round_trip.cues()[0].end.to_millis(), 105_000);

    let film_to_ntsc = rescale_track_fps(&track, 24.0, 29.97).expect("valid 24 to 29.97");
    assert!(film_to_ntsc.cues()[0].start.to_millis() < 100_000);

    assert!(rescale_track_fps(&track, 0.0, 25.0).is_err());
    assert!(rescale_track_fps(&track, -24.0, 25.0).is_err());
    assert!(rescale_track_fps(&track, f64::NAN, 25.0).is_err());
    assert!(rescale_track_fps(&track, f64::INFINITY, 25.0).is_err());
    assert!(rescale_track_fps(&track, 25.0, 0.0).is_err());
    assert!(rescale_track_fps(&track, 25.0, -23.976).is_err());
    assert!(rescale_track_fps(&track, 25.0, f64::NEG_INFINITY).is_err());
    assert!(rescale_track_fps(&track, f64::MAX, f64::MIN_POSITIVE).is_err());
}

#[test]
fn shift_track_ms_clamps_negative_starts_and_drops_expired_cues() {
    let track = SubtitleTrack::new(
        SubtitleFormat::Srt,
        vec![
            make_cue(1, 500, 1_000, "Dropped"),
            make_cue(2, 1_000, 3_000, "Clamped"),
            make_cue(3, 5_000, 7_000, "Shifted"),
        ],
    );

    let back = shift_track_ms(&track, -1_500);
    assert_eq!(back.len(), 2);
    assert_eq!(back.cues()[0].text, "Clamped");
    assert_eq!(back.cues()[0].start, ReferenceTime::ZERO);
    assert_eq!(back.cues()[0].end, ReferenceTime::from_millis(1_500));
    assert_eq!(back.cues()[1].start, ReferenceTime::from_millis(3_500));
    assert_eq!(back.cues()[1].end, ReferenceTime::from_millis(5_500));

    let forward = shift_track_ms(&track, 2_000);
    assert_eq!(forward.len(), 3);
    assert_eq!(forward.cues()[0].start, ReferenceTime::from_millis(2_500));
}

#[test]
fn export_srt_produces_valid_round_trippable_utf8_srt() {
    let track = SubtitleTrack::new(
        SubtitleFormat::Srt,
        vec![
            make_cue(10, 1_234, 3_456, "Hello world"),
            make_cue(20, 4_500, 6_789, "Café line\nSecond line"),
        ],
    );
    let exported = export_srt(&track);
    assert_eq!(
        exported,
        "1\n00:00:01,234 --> 00:00:03,456\nHello world\n\n2\n00:00:04,500 --> 00:00:06,789\nCafé line\nSecond line\n"
    );
    let reparsed = auto_parse_text(&exported);
    assert_eq!(reparsed.len(), 2);
    assert_eq!(reparsed.cues()[0].text, "Hello world");
    assert_eq!(reparsed.cues()[1].text, "Café line\nSecond line");
}
