use pe_subtitles::{
    SubtitleFormat, auto_parse_bytes, auto_parse_text, srt, strip_markup_tags, webvtt,
};
use pe_types::ReferenceTime;

#[test]
fn parses_and_formats_srt_including_utf16le_bom() {
    let sample = "1\r\n00:00:01,000 --> 00:00:04,500\r\n<i>Hello</i>\r\nWorld\r\n\r\n2\r\n00:00:03,000 --> 00:00:06,000\r\nSecond\r\n";
    let mut bytes = vec![0xFF, 0xFE];
    for u in sample.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    let track = auto_parse_bytes(&bytes);
    assert_eq!(track.format, SubtitleFormat::Srt);
    assert_eq!(track.len(), 2);
    assert_eq!(strip_markup_tags(&track.cues()[0].text), "Hello\nWorld");

    let at_3500 = track.active_cues_at(ReferenceTime::from_millis(3500));
    assert_eq!(at_3500.len(), 2);
    let at_5000 = track.active_cues_at(ReferenceTime::from_millis(5000));
    assert_eq!(at_5000.len(), 1);
    assert_eq!(at_5000[0].text, "Second");

    let serialized = srt::format_srt(&track);
    let reparsed = srt::parse_srt(&serialized);
    assert_eq!(reparsed.len(), 2);
}

#[test]
fn parses_webvtt_with_notes_and_mm_ss_timestamps() {
    let sample = "WEBVTT\n\nNOTE ignore me\n\n00:05.250 --> 00:08.500 align:center\nFirst line\n\n00:01:00.000 --> 00:01:02.000\nLater\n";
    let track = auto_parse_text(sample);
    assert_eq!(track.format, SubtitleFormat::WebVtt);
    assert_eq!(track.len(), 2);
    assert_eq!(
        track.active_cues_at(ReferenceTime::from_millis(6000)).len(),
        1
    );
    let vtt_out = webvtt::format_webvtt(&track);
    assert!(vtt_out.starts_with("WEBVTT\n\n"));
}

#[test]
fn parses_ass_with_custom_column_order_commas_and_delay_shift() {
    let sample = "[Script Info]\nTitle: Pink Test\nPlayResX: 1920\nPlayResY: 1080\n\n[Events]\nFormat: Start, End, Style, Name, Layer, Text\nDialogue: 0:00:02.10,0:00:05.50,Default,Hero,1,{\\pos(100,200)}Hi, world!\\NSecond\n";
    let mut track = auto_parse_text(sample);
    assert_eq!(track.format, SubtitleFormat::Ass);
    assert_eq!(track.title.as_deref(), Some("Pink Test"));
    assert_eq!(track.play_res_x, Some(1920));
    assert_eq!(track.play_res_y, Some(1080));
    assert_eq!(track.len(), 1);
    assert_eq!(track.cues()[0].actor, "Hero");
    assert_eq!(track.cues()[0].layer, 1);
    assert_eq!(
        strip_markup_tags(&track.cues()[0].text),
        "Hi, world!\nSecond"
    );

    track.shift_all_ms(1000);
    assert!(
        track
            .active_cues_at(ReferenceTime::from_millis(2500))
            .is_empty()
    );
    assert_eq!(
        track.active_cues_at(ReferenceTime::from_millis(3500)).len(),
        1
    );
}
