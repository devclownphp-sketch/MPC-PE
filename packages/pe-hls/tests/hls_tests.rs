use pe_hls::{
    HlsPlaylist, QualityPreference, parse_hls, pick_best_variant, pick_variant_by_preference,
    ytdlp_format_selector,
};
use pe_types::HdrMetadataKind;
use url::Url;

#[test]
fn parses_master_playlist_with_hdr_variants_and_renditions() {
    let m3u8 = "\
#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",NAME=\"Hindi 5.1\",LANGUAGE=\"hin\",DEFAULT=YES,AUTOSELECT=YES,URI=\"audio/hin.m3u8\"
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"sub\",NAME=\"English\",LANGUAGE=\"eng\",URI=\"subs/eng.m3u8\"
#EXT-X-STREAM-INF:BANDWIDTH=4000000,AVERAGE-BANDWIDTH=3500000,RESOLUTION=1920x1080,FRAME-RATE=23.976,CODECS=\"avc1.640028,mp4a.40.2\",VIDEO-RANGE=SDR,AUDIO=\"aud\",SUBTITLES=\"sub\"
1080p/index.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=25000000,RESOLUTION=3840x2160,CODECS=\"hvc1.2.4.L153.B0\",VIDEO-RANGE=PQ,AUDIO=\"aud\",SUBTITLES=\"sub\"
4k_hdr/index.m3u8
";
    let base = Url::parse("https://cdn.example.com/movie/master.m3u8").unwrap();
    let HlsPlaylist::Master(master) = parse_hls(m3u8, Some(&base)).expect("parse master") else {
        panic!("expected master playlist");
    };
    assert_eq!(master.renditions.len(), 2);
    assert_eq!(
        master.renditions[0].uri.as_deref(),
        Some("https://cdn.example.com/movie/audio/hin.m3u8")
    );
    assert_eq!(master.variants.len(), 2);
    assert_eq!(master.variants[1].video_range, HdrMetadataKind::Hdr10);
    let best = pick_best_variant(&master.variants, None).unwrap();
    assert_eq!(best.bandwidth, 25_000_000);
    let capped = pick_best_variant(&master.variants, Some(8_000_000)).unwrap();
    assert_eq!(capped.bandwidth, 4_000_000);
}

#[test]
fn parses_media_playlist_and_blocks_unsafe_schemes() {
    let media = "\
#EXTM3U
#EXT-X-TARGETDURATION:6
#EXT-X-MEDIA-SEQUENCE:10
#EXT-X-PLAYLIST-TYPE:VOD
#EXT-X-MAP:URI=\"init.mp4\"
#EXTINF:6.000,Part 1
#EXT-X-BYTERANGE:1024@0
seg10.m4s
#EXT-X-DISCONTINUITY
#EXTINF:4.500,
seg11.m4s
#EXT-X-ENDLIST
";
    let base = Url::parse("https://cdn.example.com/hls/v.m3u8").unwrap();
    let HlsPlaylist::Media(pl) = parse_hls(media, Some(&base)).expect("parse media") else {
        panic!("expected media playlist");
    };
    assert!(pl.is_vod_or_ended);
    assert_eq!(pl.segments.len(), 2);
    assert_eq!(pl.segments[0].sequence, 10);
    assert_eq!(
        pl.init_map_url.as_deref(),
        Some("https://cdn.example.com/hls/init.mp4")
    );
    assert!(pl.segments[1].discontinuity);
    assert!((pl.total_duration_secs - 10.5).abs() < 1e-6);

    let bad = "#EXTM3U\n#EXTINF:5.0,\nfile:///C:/Windows/win.ini\n";
    assert!(parse_hls(bad, Some(&base)).is_err());
    assert!(parse_hls("not a playlist", None).is_err());
}

#[test]
fn selects_variants_by_quality_preference() {
    let m3u8 = "\
#EXTM3U
#EXT-X-STREAM-INF:BANDWIDTH=128000,CODECS=\"mp4a.40.2\"
audio/index.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=1200000,RESOLUTION=854x480
480p/index.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=2800000,RESOLUTION=1280x720
720p/index.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080
1080p/index.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=20000000,RESOLUTION=3840x2160,VIDEO-RANGE=PQ
4k/index.m3u8
";
    let base = Url::parse("https://cdn.example.com/movie/master.m3u8").unwrap();
    let HlsPlaylist::Master(master) = parse_hls(m3u8, Some(&base)).expect("parse master") else {
        panic!("expected master playlist");
    };
    let vs = &master.variants;

    assert_eq!(
        pick_variant_by_preference(vs, QualityPreference::Auto, None)
            .unwrap()
            .bandwidth,
        20_000_000
    );
    assert_eq!(
        pick_variant_by_preference(vs, QualityPreference::Auto, Some(6_000_000))
            .unwrap()
            .bandwidth,
        5_000_000
    );
    assert_eq!(
        pick_variant_by_preference(vs, QualityPreference::MaxHeight(1080), None)
            .unwrap()
            .bandwidth,
        5_000_000
    );
    assert_eq!(
        pick_variant_by_preference(vs, QualityPreference::MaxHeight(720), None)
            .unwrap()
            .bandwidth,
        2_800_000
    );
    assert_eq!(
        pick_variant_by_preference(vs, QualityPreference::MaxHeight(720), Some(2_000_000))
            .unwrap()
            .bandwidth,
        1_200_000
    );
    assert_eq!(
        pick_variant_by_preference(vs, QualityPreference::MaxHeight(720), Some(500_000))
            .unwrap()
            .bandwidth,
        1_200_000
    );
    assert_eq!(
        pick_variant_by_preference(vs, QualityPreference::MaxHeight(360), None)
            .unwrap()
            .bandwidth,
        1_200_000
    );
    assert_eq!(
        pick_variant_by_preference(vs, QualityPreference::AudioOnly, None)
            .unwrap()
            .bandwidth,
        128_000
    );
    assert_eq!(
        pick_variant_by_preference(&vs[1..], QualityPreference::AudioOnly, None)
            .unwrap()
            .bandwidth,
        1_200_000
    );
    assert!(pick_variant_by_preference(&[], QualityPreference::Auto, None).is_none());
    assert!(pick_variant_by_preference(&[], QualityPreference::MaxHeight(720), None).is_none());
    assert!(pick_variant_by_preference(&[], QualityPreference::AudioOnly, None).is_none());
}

#[test]
fn builds_bounded_ytdlp_format_selectors() {
    let auto = ytdlp_format_selector(QualityPreference::Auto);
    assert!(auto.contains("mp4"));
    assert!(auto.contains("mkv"));
    assert!(auto.contains("best"));
    assert_eq!(
        ytdlp_format_selector(QualityPreference::MaxHeight(2160)),
        "bestvideo[height<=2160]+bestaudio/best[height<=2160]/best"
    );
    assert_eq!(
        ytdlp_format_selector(QualityPreference::MaxHeight(1440)),
        "bestvideo[height<=1080]+bestaudio/best[height<=1080]/best"
    );
    assert_eq!(
        ytdlp_format_selector(QualityPreference::MaxHeight(1080)),
        "bestvideo[height<=1080]+bestaudio/best[height<=1080]/best"
    );
    assert_eq!(
        ytdlp_format_selector(QualityPreference::MaxHeight(720)),
        "bestvideo[height<=720]+bestaudio/best[height<=720]/best"
    );
    assert_eq!(
        ytdlp_format_selector(QualityPreference::MaxHeight(480)),
        "bestvideo[height<=480]+bestaudio/best[height<=480]/best"
    );
    assert_eq!(
        ytdlp_format_selector(QualityPreference::MaxHeight(360)),
        "bestvideo[height<=480]+bestaudio/best[height<=480]/best"
    );
    assert_eq!(
        ytdlp_format_selector(QualityPreference::AudioOnly),
        "bestaudio/best"
    );
}
