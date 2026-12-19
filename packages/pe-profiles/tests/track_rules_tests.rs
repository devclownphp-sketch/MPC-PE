#![forbid(unsafe_code)]

use pe_profiles::{TrackCandidate, TrackPreferenceRules, select_best_tracks};

#[test]
fn prefers_japanese_audio_and_signs_songs_english_sub_avoiding_commentary() {
    let audio = vec![
        TrackCandidate {
            index: 0,
            language: "eng".to_string(),
            title: "English Dub".to_string(),
            is_default: true,
            ..TrackCandidate::default()
        },
        TrackCandidate {
            index: 1,
            language: "jpn".to_string(),
            title: "Japanese Original".to_string(),
            ..TrackCandidate::default()
        },
        TrackCandidate {
            index: 2,
            language: "jpn".to_string(),
            title: "Director Commentary".to_string(),
            is_commentary: true,
            ..TrackCandidate::default()
        },
    ];

    let subs = vec![
        TrackCandidate {
            index: 0,
            language: "eng".to_string(),
            title: "English SDH".to_string(),
            is_sdh: true,
            ..TrackCandidate::default()
        },
        TrackCandidate {
            index: 1,
            language: "eng".to_string(),
            title: "English Full + Signs & Songs".to_string(),
            ..TrackCandidate::default()
        },
    ];

    let res = select_best_tracks(&audio, &subs, &TrackPreferenceRules::default());
    assert_eq!(res.audio_index, Some(1));
    assert_eq!(res.subtitle_index, Some(1));
}

#[test]
fn prefers_forced_subtitle_when_audio_matches_preferred_sub_language() {
    let audio = vec![TrackCandidate {
        index: 0,
        language: "en".to_string(),
        title: "English 5.1".to_string(),
        ..TrackCandidate::default()
    }];
    let subs = vec![
        TrackCandidate {
            index: 0,
            language: "en".to_string(),
            title: "English".to_string(),
            ..TrackCandidate::default()
        },
        TrackCandidate {
            index: 1,
            language: "en".to_string(),
            title: "English Forced".to_string(),
            is_forced: true,
            ..TrackCandidate::default()
        },
    ];
    let res = select_best_tracks(&audio, &subs, &TrackPreferenceRules::default());
    assert_eq!(res.audio_index, Some(0));
    assert_eq!(res.subtitle_index, Some(1));
}
