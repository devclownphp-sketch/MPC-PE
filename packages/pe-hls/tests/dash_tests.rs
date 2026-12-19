use pe_hls::dash::{expand_segment_template, parse_dash_mpd, pick_best_dash_video};
use pe_types::{HdrMetadataKind, TrackKind};
use url::Url;

#[test]
fn parses_dash_mpd_hdr_and_expands_segment_template() {
    let mpd = r#"<?xml version="1.0" encoding="utf-8"?>
<MPD type="static" mediaPresentationDuration="PT1M30S" minBufferTime="PT2S">
  <BaseURL>https://cdn.example.com/movie/</BaseURL>
  <Period>
    <AdaptationSet contentType="video" mimeType="video/mp4">
      <SupplementalProperty schemeIdUri="urn:mpeg:mpegB:cicp:TransferCharacteristics" value="16"/>
      <SegmentTemplate timescale="1000" duration="4000" startNumber="1" initialization="init-$RepresentationID$.mp4" media="seg-$RepresentationID$-$Number$.m4s"/>
      <Representation id="1080p" bandwidth="6000000" width="1920" height="1080" codecs="hev1.2.4.L150.B0"/>
      <Representation id="2160p" bandwidth="18000000" width="3840" height="2160" codecs="hev1.2.4.L153.B0"/>
    </AdaptationSet>
    <AdaptationSet contentType="audio" mimeType="audio/mp4" lang="en">
      <SegmentTemplate timescale="48000" duration="96000" startNumber="1" initialization="init-$RepresentationID$.mp4" media="seg-$RepresentationID$-$Number$.m4s"/>
      <Representation id="eng" bandwidth="192000" codecs="mp4a.40.2"/>
    </AdaptationSet>
  </Period>
</MPD>"#;
    let base = Url::parse("https://cdn.example.com/movie/manifest.mpd").unwrap();
    let parsed = parse_dash_mpd(mpd, Some(&base)).expect("valid mpd");
    assert!(!parsed.is_live);
    assert_eq!(parsed.media_presentation_duration_secs, Some(90.0));
    assert_eq!(parsed.min_buffer_time_secs, Some(2.0));
    assert_eq!(parsed.representations.len(), 3);

    let best = pick_best_dash_video(&parsed, None).expect("best video");
    assert_eq!(best.id, "2160p");
    assert_eq!(best.video_range, HdrMetadataKind::Hdr10);
    assert_eq!(
        best.initialization_url.as_deref(),
        Some("https://cdn.example.com/movie/init-2160p.mp4")
    );
    let capped = pick_best_dash_video(&parsed, Some(8_000_000)).expect("capped video");
    assert_eq!(capped.id, "1080p");

    let audio = parsed
        .representations
        .iter()
        .find(|r| r.kind == TrackKind::Audio)
        .expect("audio");
    assert_eq!(audio.language.as_deref(), Some("en"));
    assert_eq!(
        expand_segment_template("seg-$RepresentationID$-$Number$.m4s", "2160p", 18000000, 3),
        "seg-2160p-3.m4s"
    );
}

#[test]
fn blocks_non_http_uris_in_dash_mpd() {
    let mpd = r#"<MPD type="static"><BaseURL>file:///C:/secret/</BaseURL></MPD>"#;
    assert!(parse_dash_mpd(mpd, None).is_err());
}
