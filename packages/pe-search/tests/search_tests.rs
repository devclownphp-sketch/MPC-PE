use std::collections::HashSet;

use pe_search::{SearchHit, SettingEntry, default_options_catalog, search_options};
use serde::Serialize;

fn assert_serialize<T: Serialize>(_: &T) {}

#[test]
fn catalog_covers_all_pages_with_unique_ids() {
    let catalog = default_options_catalog();
    assert!(catalog.len() >= 45);

    let mut ids = HashSet::new();
    let mut pages = HashSet::new();

    for entry in catalog {
        assert!(ids.insert(entry.id), "duplicate id: {}", entry.id);
        assert!(
            entry.page_id <= 26 || entry.page_id == 100,
            "unexpected page_id {} for {}",
            entry.page_id,
            entry.id
        );
        pages.insert(entry.page_id);
        assert_serialize(entry);
    }

    for page_id in 0..=26 {
        assert!(pages.contains(&page_id), "missing page_id {page_id}");
    }
    assert!(pages.contains(&100));
}

#[test]
fn empty_query_returns_top_twelve_popular() {
    let hits = search_options("", 50);
    assert_eq!(hits.len(), 12);
    assert_serialize(&hits[0]);

    let ws_hits = search_options("   \t\n  ", 50);
    assert_eq!(hits, ws_hits);

    let capped = search_options("", 5);
    assert_eq!(capped.len(), 5);

    assert!(search_options("", 0).is_empty());
    assert!(search_options("pink", 0).is_empty());
}

#[test]
fn multi_word_and_semantics_rank_themes_accurately() {
    let light = search_options("pink light", 10);
    assert!(!light.is_empty());
    assert_eq!(light[0].entry.id, "pe.theme.pink_light");
    assert_eq!(light[0].entry.page_id, 26);
    assert_eq!(light[0].entry.control_id, 22141);
    assert!(!light.iter().any(|h| h.entry.id == "pe.theme.pink_dark"));

    let dark = search_options("pink dark", 10);
    assert!(!dark.is_empty());
    assert_eq!(dark[0].entry.id, "pe.theme.pink_dark");
    assert_eq!(dark[0].entry.page_id, 26);
    assert!(!dark.iter().any(|h| h.entry.id == "pe.theme.pink_light"));

    let black = search_options("default black", 10);
    assert!(!black.is_empty());
    assert_eq!(black[0].entry.id, "pe.theme.default_black");
    assert_eq!(black[0].entry.page_id, 26);
}

#[test]
fn exact_and_prefix_scores_outrank_partial_matches() {
    let exact = search_options("Theme: Pink Light", 10);
    assert!(!exact.is_empty());
    assert_eq!(exact[0].entry.id, "pe.theme.pink_light");
    assert!(exact[0].score >= 200);

    let prefix = search_options("yt-dlp", 10);
    assert!(prefix.len() >= 2);
    assert!(prefix.iter().any(|h| h.entry.id == "pe.stream.ytdlp"));
    assert!(prefix.iter().any(|h| h.entry.id == "youtube.ytdlp_path"));
    assert_eq!(prefix[0].entry.id, "youtube.ytdlp_path");
    assert!(prefix[0].score > prefix[1].score);
}

#[test]
fn case_insensitivity_and_page_routing() {
    let lower = search_options("mpcvr", 10);
    let upper = search_options("MPCVR", 10);
    let mixed = search_options("MpCvR", 10);
    assert_eq!(lower, upper);
    assert_eq!(lower, mixed);
    assert_eq!(lower[0].entry.id, "video.renderer");
    assert_eq!(lower[0].entry.page_id, 13);

    let hdr = search_options("dolby hdr", 10);
    assert_eq!(hdr[0].entry.id, "video.hdr_tone_mapping");
    assert_eq!(hdr[0].entry.page_id, 13);

    let seek_delay = search_options("seek delay", 10);
    assert_eq!(seek_delay[0].entry.id, "pe.stream.repeat_delay");
    assert_eq!(seek_delay[0].entry.page_id, 26);

    let five_sec = search_options("5 sec", 10);
    assert!(five_sec.iter().any(|h| h.entry.page_id == 25));

    let cmd = search_options("ctrl+k", 10);
    assert_eq!(cmd[0].entry.id, "pe.command_palette");
    assert_eq!(cmd[0].entry.page_id, 100);

    let sub_font = search_options("subtitle font", 10);
    assert_eq!(sub_font[0].entry.id, "subtitles.style_font");
    assert_eq!(sub_font[0].entry.page_id, 21);

    let eq = search_options("audio eq night", 10);
    assert_eq!(eq[0].entry.id, "pe.audio.eq_night");
    assert_eq!(eq[0].entry.page_id, 26);
}

#[test]
fn fuzzy_subsequence_fallback_works() {
    let mpvr = search_options("mpvr", 10);
    assert!(mpvr.iter().any(|h| h.entry.id == "video.renderer"));

    let pnklgt = search_options("pnklgt", 10);
    assert!(pnklgt.iter().any(|h| h.entry.id == "pe.theme.pink_light"));

    let dbnd = search_options("dbnd", 10);
    assert!(dbnd.iter().any(|h| h.entry.id == "video.debanding"));

    assert!(search_options("zzqqxxvv", 10).is_empty());
}

#[test]
fn unicode_punctuation_and_long_queries_do_not_panic() {
    assert!(search_options("???", 10).is_empty());
    assert!(search_options("日本語 テスト", 10).is_empty());
    assert!(search_options("🎬🔥🚀", 10).is_empty());
    assert!(search_options("CAFÉ", 10).is_empty());

    let long_query = "pink ".repeat(2000);
    let long_hits = search_options(&long_query, 5);
    assert_eq!(long_hits.len(), 5);

    let long_token = "a".repeat(10_000);
    assert!(search_options(&long_token, 10).is_empty());

    let sample_entry = &default_options_catalog()[0];
    let sample_hit = SearchHit {
        entry: sample_entry.clone(),
        score: 1,
    };
    let _: &SettingEntry = &sample_hit.entry;
    assert_serialize(&sample_hit);
}

#[test]
fn common_user_terms_return_hits() {
    let required_terms = [
        "pink",
        "light",
        "black",
        "theme",
        "seek",
        "jump",
        "5 sec",
        "delay",
        "hdr",
        "dolby",
        "mpcvr",
        "evr",
        "yt-dlp",
        "youtube",
        "twitch",
        "hud",
        "ping",
        "speed",
        "update",
        "subtitle",
        "font",
        "audio",
        "eq",
        "night",
        "bass",
        "shader",
        "anime",
        "deband",
        "hotkey",
        "key",
        "mouse",
        "fullscreen",
        "resume",
        "history",
        "chapter",
        "skip",
        "playlist",
        "buffer",
        "ram",
        "filter",
        "hardware",
        "gpu",
        "d3d11",
        "screenshot",
    ];

    for term in required_terms {
        let hits = search_options(term, 10);
        assert!(!hits.is_empty(), "expected hits for term '{term}'");
        for pair in hits.windows(2) {
            assert!(
                pair[0].score >= pair[1].score,
                "results not sorted for '{term}'"
            );
        }
    }
}
