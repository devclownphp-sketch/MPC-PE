use pe_chapters::{
    ChapterCategory, ChapterTimeline, MAX_CHAPTERS, SkipAction, SkipPolicy, classify_chapter_title,
};
use pe_types::ReferenceTime;
use serde::Serialize;
use serde::de::DeserializeOwned;

fn secs(s: i64) -> ReferenceTime {
    ReferenceTime::from_millis(s * 1000)
}

fn assert_serde<T: Serialize + DeserializeOwned>() {}

#[test]
fn types_implement_serde_and_default_policy_is_safe() {
    assert_serde::<ChapterCategory>();
    assert_serde::<SkipPolicy>();

    let policy = SkipPolicy::default();
    assert!(policy.skip_opening);
    assert!(policy.skip_recap);
    assert!(policy.skip_sponsor);
    assert!(!policy.skip_ending);
    assert!(!policy.skip_preview);
    assert!(!policy.skip_credits);
    assert_eq!(policy.max_skip_secs, 240);
}

#[test]
fn avoids_word_boundary_false_positives() {
    let cases = [
        "Operation Daybreak",
        "Director's Edition",
        "Opened the Vault",
        "Redemption Arc",
        "Credit Card Fraud",
        "Head to Head",
        "2000 A.D.",
        "Introduction to Physics",
        "Stop and Go",
        "Chapter 1: Episode Setup",
    ];
    for title in cases {
        assert_eq!(
            classify_chapter_title(title, 0.0, 90.0, Some(1440.0)),
            ChapterCategory::Content,
            "false positive for {title}"
        );
        assert_eq!(
            classify_chapter_title(title, 1300.0, 90.0, Some(1440.0)),
            ChapterCategory::Content,
            "false positive late in media for {title}"
        );
    }
}

#[test]
fn classifies_anime_and_tv_chapters() {
    let total = Some(1440.0);

    assert_eq!(
        classify_chapter_title("OP", 60.0, 90.0, total),
        ChapterCategory::Opening
    );
    assert_eq!(
        classify_chapter_title("OP1 - Unravel", 0.0, 90.0, total),
        ChapterCategory::Opening
    );
    assert_eq!(
        classify_chapter_title("Opening Credits", 90.0, 90.0, total),
        ChapterCategory::Opening
    );
    assert_eq!(
        classify_chapter_title("Intro", 30.0, 85.0, total),
        ChapterCategory::Opening
    );
    assert_eq!(
        classify_chapter_title("Title Sequence", 0.0, 120.0, total),
        ChapterCategory::Opening
    );
    assert_eq!(
        classify_chapter_title("Theme Song", 10.0, 90.0, total),
        ChapterCategory::Opening
    );
    assert_eq!(
        classify_chapter_title("Main Titles", 0.0, 100.0, total),
        ChapterCategory::Opening
    );

    assert_eq!(
        classify_chapter_title("Recap", 0.0, 60.0, total),
        ChapterCategory::Recap
    );
    assert_eq!(
        classify_chapter_title("Previously on Season 2", 0.0, 45.0, total),
        ChapterCategory::Recap
    );
    assert_eq!(
        classify_chapter_title("Last Time", 0.0, 45.0, total),
        ChapterCategory::Recap
    );
    assert_eq!(
        classify_chapter_title("Prologue Recap", 0.0, 50.0, total),
        ChapterCategory::Recap
    );

    assert_eq!(
        classify_chapter_title("ED", 1300.0, 90.0, total),
        ChapterCategory::Ending
    );
    assert_eq!(
        classify_chapter_title("ED1", 1250.0, 90.0, total),
        ChapterCategory::Ending
    );
    assert_eq!(
        classify_chapter_title("Ending", 1280.0, 90.0, total),
        ChapterCategory::Ending
    );
    assert_eq!(
        classify_chapter_title("Outro", 1350.0, 90.0, total),
        ChapterCategory::Ending
    );
    assert_eq!(
        classify_chapter_title("End Theme", 1300.0, 90.0, total),
        ChapterCategory::Ending
    );

    assert_eq!(
        classify_chapter_title("Credits", 1320.0, 120.0, total),
        ChapterCategory::Credits
    );
    assert_eq!(
        classify_chapter_title("End Credits", 1320.0, 120.0, total),
        ChapterCategory::Credits
    );
    assert_eq!(
        classify_chapter_title("Closing Credits", 1320.0, 120.0, total),
        ChapterCategory::Credits
    );
    assert_eq!(
        classify_chapter_title("Staff Roll", 1320.0, 120.0, total),
        ChapterCategory::Credits
    );

    assert_eq!(
        classify_chapter_title("Preview", 1410.0, 30.0, total),
        ChapterCategory::Preview
    );
    assert_eq!(
        classify_chapter_title("Next Episode", 1410.0, 30.0, total),
        ChapterCategory::Preview
    );
    assert_eq!(
        classify_chapter_title("Next Time", 1410.0, 30.0, total),
        ChapterCategory::Preview
    );
    assert_eq!(
        classify_chapter_title("Teaser", 1410.0, 30.0, total),
        ChapterCategory::Preview
    );
    assert_eq!(
        classify_chapter_title("Epilogue Preview", 1410.0, 30.0, total),
        ChapterCategory::Preview
    );

    assert_eq!(
        classify_chapter_title("Sponsor", 500.0, 45.0, total),
        ChapterCategory::Sponsor
    );
    assert_eq!(
        classify_chapter_title("Ad-Break", 600.0, 30.0, total),
        ChapterCategory::Sponsor
    );
    assert_eq!(
        classify_chapter_title("Commercial", 700.0, 30.0, total),
        ChapterCategory::Sponsor
    );
    assert_eq!(
        classify_chapter_title("Promotion", 800.0, 30.0, total),
        ChapterCategory::Sponsor
    );
    assert_eq!(
        classify_chapter_title("Intermission", 900.0, 60.0, total),
        ChapterCategory::Sponsor
    );
}

#[test]
fn enforces_position_and_duration_guards() {
    assert_eq!(
        classify_chapter_title("Opening", 0.0, 300.0, Some(1440.0)),
        ChapterCategory::Content
    );
    assert_eq!(
        classify_chapter_title("Opening", 600.0, 90.0, Some(1440.0)),
        ChapterCategory::Content
    );
    assert_eq!(
        classify_chapter_title("Opening Credits", 1300.0, 90.0, Some(1440.0)),
        ChapterCategory::Credits
    );
    assert_eq!(
        classify_chapter_title("Ending", 200.0, 90.0, Some(1440.0)),
        ChapterCategory::Content
    );
    assert_eq!(
        classify_chapter_title("Ending", 1008.0, 90.0, Some(1440.0)),
        ChapterCategory::Ending
    );
    assert_eq!(
        classify_chapter_title("Ending", 500.0, 90.0, None),
        ChapterCategory::Ending
    );
}

#[test]
fn sorts_raw_chapters_and_caps_at_max() {
    let raw = vec![
        ("Main Part".to_string(), secs(150)),
        ("Opening".to_string(), secs(60)),
        ("Recap".to_string(), secs(0)),
    ];
    let timeline = ChapterTimeline::from_raw(raw, secs(1440));
    assert_eq!(timeline.len(), 3);
    assert_eq!(timeline.chapters()[0].title, "Recap");
    assert_eq!(timeline.chapters()[0].start, secs(0));
    assert_eq!(timeline.chapters()[0].end, secs(60));
    assert_eq!(timeline.chapters()[1].title, "Opening");
    assert_eq!(timeline.chapters()[1].start, secs(60));
    assert_eq!(timeline.chapters()[1].end, secs(150));
    assert_eq!(timeline.chapters()[2].title, "Main Part");
    assert_eq!(timeline.chapters()[2].end, secs(1440));

    let oversized: Vec<(String, ReferenceTime)> = (0..2500)
        .map(|i| (format!("Chapter {i}"), secs(i)))
        .collect();
    let capped = ChapterTimeline::from_raw(oversized, secs(3000));
    assert_eq!(capped.len(), MAX_CHAPTERS);
}

#[test]
fn merges_adjacent_skippable_chapters_into_single_jump() {
    let raw = vec![
        ("Recap".to_string(), secs(0)),
        ("Opening".to_string(), secs(60)),
        ("Part A".to_string(), secs(150)),
        ("Sponsor".to_string(), secs(700)),
        ("Part B".to_string(), secs(745)),
        ("Ending".to_string(), secs(1260)),
        ("Credits".to_string(), secs(1350)),
        ("Preview".to_string(), secs(1410)),
    ];
    let timeline = ChapterTimeline::from_raw(raw, secs(1440));
    let default_policy = SkipPolicy::default();

    assert_eq!(
        timeline.find_skip_target(secs(10), &default_policy),
        Some(SkipAction {
            from: secs(0),
            to: secs(150),
            category: ChapterCategory::Recap,
            title: "Recap".to_string(),
        })
    );
    assert_eq!(timeline.find_skip_target(secs(150), &default_policy), None);
    assert_eq!(
        timeline.find_skip_target(secs(710), &default_policy),
        Some(SkipAction {
            from: secs(700),
            to: secs(745),
            category: ChapterCategory::Sponsor,
            title: "Sponsor".to_string(),
        })
    );
    assert_eq!(timeline.find_skip_target(secs(1260), &default_policy), None);

    let skip_all_tail = SkipPolicy {
        skip_ending: true,
        skip_credits: true,
        skip_preview: true,
        ..default_policy
    };
    assert_eq!(
        timeline.find_skip_target(secs(1265), &skip_all_tail),
        Some(SkipAction {
            from: secs(1260),
            to: secs(1440),
            category: ChapterCategory::Ending,
            title: "Ending".to_string(),
        })
    );
}

#[test]
fn max_skip_secs_prevents_mislabeled_long_chapter_and_bounds_merges() {
    let mislabeled = ChapterTimeline::from_raw(
        vec![
            ("Recap".to_string(), secs(0)),
            ("Epilogue".to_string(), secs(2400)),
        ],
        secs(2700),
    );
    let policy = SkipPolicy::default();
    assert_eq!(mislabeled.find_skip_target(secs(0), &policy), None);
    assert_eq!(mislabeled.find_skip_target(secs(2350), &policy), None);

    let boundary_merge = ChapterTimeline::from_raw(
        vec![
            ("Recap".to_string(), secs(0)),
            ("Opening".to_string(), secs(150)),
            ("Main".to_string(), secs(270)),
        ],
        secs(1440),
    );
    assert_eq!(
        boundary_merge.find_skip_target(secs(0), &policy),
        Some(SkipAction {
            from: secs(0),
            to: secs(150),
            category: ChapterCategory::Recap,
            title: "Recap".to_string(),
        })
    );
    assert_eq!(
        boundary_merge.find_skip_target(secs(150), &policy),
        Some(SkipAction {
            from: secs(150),
            to: secs(270),
            category: ChapterCategory::Opening,
            title: "Opening".to_string(),
        })
    );
}
