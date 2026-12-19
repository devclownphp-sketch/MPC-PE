use std::cmp::Ordering;

use pe_playlist::{
    MAX_PLAYLIST_BYTES, MAX_PLAYLIST_ITEMS, PlaylistItem, export_m3u, extract_episode_key,
    find_next_episode, natural_compare, parse_m3u, parse_pls, parse_xspf, sort_series_items,
};

#[test]
fn natural_compare_orders_numbers_case_insensitively() {
    assert_eq!(natural_compare("S01E2.mkv", "S01E10.mkv"), Ordering::Less);
    assert_eq!(natural_compare("Episode 2", "Episode 10"), Ordering::Less);
    assert_eq!(
        natural_compare("episode 10", "EPISODE 2"),
        Ordering::Greater
    );
    assert_eq!(natural_compare("Episode 1", "episode 1"), Ordering::Equal);
    assert_eq!(natural_compare("S01E02", "S01E2"), Ordering::Equal);
    assert_eq!(
        natural_compare("a10000000000000000000000000", "a9999999999999999999999999"),
        Ordering::Greater
    );
    assert_eq!(natural_compare("a", "ab"), Ordering::Less);
    assert_eq!(natural_compare("ep02a.mkv", "ep2b.mkv"), Ordering::Less);
}

#[test]
fn extract_episode_key_handles_common_patterns_and_rejects_noise() {
    assert_eq!(extract_episode_key("Show.S01E02.1080p.mkv"), Some((1, 2)));
    assert_eq!(extract_episode_key("show_s1e12.mp4"), Some((1, 12)));
    assert_eq!(extract_episode_key("S00E01.mkv"), Some((0, 1)));
    assert_eq!(extract_episode_key("Show.S02E05v2.mkv"), Some((2, 5)));
    assert_eq!(extract_episode_key("Show 1x04.mkv"), Some((1, 4)));
    assert_eq!(extract_episode_key("02x11 - Finale.mp4"), Some((2, 11)));
    assert_eq!(extract_episode_key("EP08.mkv"), Some((1, 8)));
    assert_eq!(extract_episode_key("Show.ep.08.mkv"), Some((1, 8)));
    assert_eq!(extract_episode_key("Episode 12.mkv"), Some((1, 12)));
    assert_eq!(
        extract_episode_key("Season 2 - Episode 05.mkv"),
        Some((2, 5))
    );
    assert_eq!(
        extract_episode_key("[SubGroup] Anime - 03 [1080p].mkv"),
        Some((1, 3))
    );
    assert_eq!(extract_episode_key("- 03 "), Some((1, 3)));
    assert_eq!(extract_episode_key("Season 3 - 07.mkv"), Some((3, 7)));
    assert_eq!(
        extract_episode_key("https://example.com/s2/show_S01E04.mkv"),
        Some((1, 4))
    );

    assert_eq!(extract_episode_key("1920x1080.mkv"), None);
    assert_eq!(extract_episode_key("640x480.avi"), None);
    assert_eq!(extract_episode_key("Movie.2024.1080p.mkv"), None);
    assert_eq!(extract_episode_key("Show - 1080p.mkv"), None);
    assert_eq!(extract_episode_key("Show - 720p.mkv"), None);
    assert_eq!(extract_episode_key("Show - 2024.mkv"), None);
    assert_eq!(extract_episode_key("Keep01.mkv"), None);
    assert_eq!(extract_episode_key("Step 2.mkv"), None);
    assert_eq!(extract_episode_key("My-03-Video.mkv"), None);
}

#[test]
fn sort_series_and_find_next_episode() {
    let mut items = vec![
        PlaylistItem {
            uri: "extra_z.mkv".to_string(),
            title: Some("Extra 10".to_string()),
            duration_secs: None,
        },
        PlaylistItem {
            uri: "s02e01.mkv".to_string(),
            title: Some("Show S02E01".to_string()),
            duration_secs: None,
        },
        PlaylistItem {
            uri: "s01e10.mkv".to_string(),
            title: Some("Show S01E10".to_string()),
            duration_secs: None,
        },
        PlaylistItem {
            uri: "s01e02.mkv".to_string(),
            title: Some("Pilot Part 2".to_string()),
            duration_secs: None,
        },
        PlaylistItem {
            uri: "extra_a.mkv".to_string(),
            title: Some("Extra 2".to_string()),
            duration_secs: None,
        },
        PlaylistItem {
            uri: "anime_01.mkv".to_string(),
            title: Some("Anime - 01 ".to_string()),
            duration_secs: None,
        },
    ];

    sort_series_items(&mut items);

    let ordered: Vec<&str> = items.iter().map(|i| i.uri.as_str()).collect();
    assert_eq!(
        ordered,
        vec![
            "anime_01.mkv",
            "s01e02.mkv",
            "s01e10.mkv",
            "s02e01.mkv",
            "extra_a.mkv",
            "extra_z.mkv",
        ]
    );

    assert_eq!(
        find_next_episode(&items, "s01e02.mkv").map(|i| i.uri.as_str()),
        Some("s01e10.mkv")
    );
    assert_eq!(find_next_episode(&items, "extra_z.mkv"), None);
    assert_eq!(find_next_episode(&items, "missing.mkv"), None);
}

#[test]
fn parse_and_export_m3u_round_trip() {
    let raw = "\u{FEFF}#EXTM3U\n\
        #EXTINF:1420.5,Show S01E01, Pilot\n\
        https://example.com/s01e01.mkv\n\
        #EXTINF:-1,Live Stream\n\
        http://127.0.0.1:8080/live.m3u8\n\
        #comment line\n\
        C:\\Shows\\Show S01E02.mkv\n\
        episodes/s01e03.mkv\n\
        file:///C:/Shows/s01e04.mkv\n";

    let items = parse_m3u(raw).expect("valid m3u");
    assert_eq!(items.len(), 5);
    assert_eq!(items[0].title.as_deref(), Some("Show S01E01, Pilot"));
    assert_eq!(items[0].duration_secs, Some(1420.5));
    assert_eq!(items[1].title.as_deref(), Some("Live Stream"));
    assert_eq!(items[1].duration_secs, None);
    assert_eq!(items[2].uri, "C:\\Shows\\Show S01E02.mkv");
    assert_eq!(items[2].title, None);
    assert_eq!(items[3].uri, "episodes/s01e03.mkv");
    assert_eq!(items[4].uri, "file:///C:/Shows/s01e04.mkv");

    let exported = export_m3u(&items);
    assert!(exported.starts_with("#EXTM3U\n"));
    let reparsed = parse_m3u(&exported).expect("reparse exported m3u");
    assert_eq!(reparsed, items);
}

#[test]
fn export_m3u_sanitizes_control_characters() {
    let items = vec![PlaylistItem {
        uri: "episodes/ep1.mkv\r\n#EXTINF:0,evil".to_string(),
        title: Some("Line1\nLine2".to_string()),
        duration_secs: Some(0.0),
    }];
    let exported = export_m3u(&items);
    assert_eq!(
        exported,
        "#EXTM3U\n#EXTINF:0,Line1 Line2\nepisodes/ep1.mkv#EXTINF:0,evil\n"
    );
}

#[test]
fn parse_pls_handles_out_of_order_and_metadata() {
    let raw = "[playlist]\n\
        Title2=Episode 2\n\
        File2=episodes/ep2.mkv\n\
        Length2=120\n\
        File1=https://example.com/ep1.mkv\n\
        Title1=Episode 1\n\
        Length1=-1\n\
        File10=C:/Media/ep10.mkv\n\
        Length10=65.5\n\
        NumberOfEntries=3\n\
        Version=2\n\
        [ignored]\n\
        File3=javascript:alert(1)\n";

    let items = parse_pls(raw).expect("valid pls");
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].uri, "https://example.com/ep1.mkv");
    assert_eq!(items[0].title.as_deref(), Some("Episode 1"));
    assert_eq!(items[0].duration_secs, None);
    assert_eq!(items[1].uri, "episodes/ep2.mkv");
    assert_eq!(items[1].title.as_deref(), Some("Episode 2"));
    assert_eq!(items[1].duration_secs, Some(120.0));
    assert_eq!(items[2].uri, "C:/Media/ep10.mkv");
    assert_eq!(items[2].duration_secs, Some(65.5));
}

#[test]
fn parse_xspf_handles_namespaces_entities_cdata_and_comments() {
    let raw = r#"<?xml version="1.0" encoding="UTF-8"?>
        <playlist version="1" xmlns="http://xspf.org/ns/0/">
            <trackList>
                <!-- <track><location>javascript:alert(1)</location></track> -->
                <track id="https://example.com/">
                    <location>https://example.com/ep1.mkv?a=1&amp;b=2</location>
                    <title>Pilot &amp; &lt;Intro&gt;</title>
                    <duration>142500</duration>
                </track>
                <xspf:track>
                    <xspf:location><![CDATA[https://example.com/ep2.mkv?x=1&y=2]]></xspf:location>
                    <xspf:title><![CDATA[</track> & Friends]]></xspf:title>
                </xspf:track>
                <track/>
                <track>
                    <location>episodes/ep3.mkv</location>
                </track>
            </trackList>
        </playlist>"#;

    let items = parse_xspf(raw).expect("valid xspf");
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].uri, "https://example.com/ep1.mkv?a=1&b=2");
    assert_eq!(items[0].title.as_deref(), Some("Pilot & <Intro>"));
    assert_eq!(items[0].duration_secs, Some(142.5));
    assert_eq!(items[1].uri, "https://example.com/ep2.mkv?x=1&y=2");
    assert_eq!(items[1].title.as_deref(), Some("</track> & Friends"));
    assert_eq!(items[1].duration_secs, None);
    assert_eq!(items[2].uri, "episodes/ep3.mkv");
    assert_eq!(items[2].title, None);
}

#[test]
fn blocks_dangerous_schemes_and_control_chars_across_parsers() {
    let bad_uris = [
        "javascript:alert(1)",
        "JAVASCRIPT:alert(1)",
        "vbscript:msgbox(1)",
        "data:text/html,<script>alert(1)</script>",
        "ftp://example.com/a.mkv",
        "http://",
        "ep1.mkv\0evil",
    ];

    for bad in bad_uris {
        let m3u = format!("#EXTM3U\n{bad}\n");
        assert!(parse_m3u(&m3u).is_err(), "m3u should block {bad}");

        let pls = format!("[playlist]\nFile1={bad}\n");
        assert!(parse_pls(&pls).is_err(), "pls should block {bad}");
    }

    let xspf_entity_bypass = r#"<playlist><trackList><track>
        <location>&#106;avascript:alert(1)</location>
    </track></trackList></playlist>"#;
    assert!(parse_xspf(xspf_entity_bypass).is_err());

    let xspf_dtd = r#"<!DOCTYPE x [<!ENTITY a "b">]><playlist><trackList/></playlist>"#;
    assert!(parse_xspf(xspf_dtd).is_err());
}

#[test]
fn enforces_size_and_item_caps() {
    let oversized = "a".repeat(MAX_PLAYLIST_BYTES + 1);
    assert!(parse_m3u(&oversized).is_err());
    assert!(parse_pls(&oversized).is_err());
    assert!(parse_xspf(&oversized).is_err());

    let mut m3u = String::from("#EXTM3U\n");
    let mut pls = String::from("[playlist]\n");
    let mut xspf = String::from("<playlist><trackList>");
    for i in 1..=(MAX_PLAYLIST_ITEMS + 1) {
        m3u.push_str(&format!("ep{i}.mkv\n"));
        pls.push_str(&format!("File{i}=ep{i}.mkv\n"));
        xspf.push_str(&format!("<track><location>ep{i}.mkv</location></track>"));
    }
    xspf.push_str("</trackList></playlist>");

    assert!(parse_m3u(&m3u).is_err());
    assert!(parse_pls(&pls).is_err());
    assert!(parse_xspf(&xspf).is_err());
}
