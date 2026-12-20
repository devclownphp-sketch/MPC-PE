use pe_subtitles::ass::merge_dual_tracks;
use pe_subtitles::auto_parse_text;

#[test]
fn merges_primary_and_secondary_subtitles_into_dual_ass() {
    let primary = auto_parse_text("1\n00:00:01,000 --> 00:00:03,000\nHello world\n");
    let secondary = auto_parse_text("1\n00:00:01,250 --> 00:00:03,500\nBonjour {\\an5}monde\n");
    let merged = merge_dual_tracks(&primary, &secondary, 1920, 1080);
    assert!(merged.contains("Style: Primary,"));
    assert!(merged.contains("Style: Secondary,"));
    assert!(merged.contains("&H00BE80FF"));
    assert!(merged.contains("Dialogue: 0,0:00:01.00,0:00:03.00,Primary,,0,0,0,,Hello world"));
    assert!(merged.contains("Dialogue: 1,0:00:01.25,0:00:03.50,Secondary,,0,0,0,,Bonjour monde"));
    assert!(!merged.contains("{\\an5}"));
}
