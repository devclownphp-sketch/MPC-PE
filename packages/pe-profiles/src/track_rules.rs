#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackCandidate {
    pub index: usize,
    pub language: String,
    pub title: String,
    pub is_default: bool,
    pub is_forced: bool,
    pub is_sdh: bool,
    pub is_commentary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackPreferenceRules {
    pub preferred_audio_langs: Vec<String>,
    pub preferred_sub_langs: Vec<String>,
    pub prefer_sub_keywords: Vec<String>,
    pub avoid_keywords: Vec<String>,
    pub prefer_forced_when_audio_matches: bool,
}

impl Default for TrackPreferenceRules {
    fn default() -> Self {
        Self {
            preferred_audio_langs: vec!["jpn".to_string(), "eng".to_string(), "hin".to_string()],
            preferred_sub_langs: vec!["eng".to_string(), "hin".to_string()],
            prefer_sub_keywords: vec![
                "signs & songs".to_string(),
                "signs".to_string(),
                "full".to_string(),
                "dialogue".to_string(),
            ],
            avoid_keywords: vec![
                "commentary".to_string(),
                "audio description".to_string(),
                "sdh".to_string(),
                "dubtitle".to_string(),
            ],
            prefer_forced_when_audio_matches: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackSelectionResult {
    pub audio_index: Option<usize>,
    pub subtitle_index: Option<usize>,
    pub reason: String,
}

pub fn normalize_lang_code(raw: &str) -> &'static str {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "en" | "eng" | "english" => "eng",
        "ja" | "jp" | "jpn" | "japanese" => "jpn",
        "hi" | "hin" | "hindi" => "hin",
        "es" | "spa" | "spanish" => "spa",
        "fr" | "fre" | "fra" | "french" => "fra",
        "de" | "ger" | "deu" | "german" => "deu",
        "ko" | "kor" | "korean" => "kor",
        "zh" | "chi" | "zho" | "chinese" => "zho",
        "ru" | "rus" | "russian" => "rus",
        "ta" | "tam" | "tamil" => "tam",
        "te" | "tel" | "telugu" => "tel",
        "kn" | "kan" | "kannada" => "kan",
        "ml" | "mal" | "malayalam" => "mal",
        _ => "",
    }
}

fn lang_match_rank(track_lang: &str, prefs: &[String]) -> Option<usize> {
    let norm_t = normalize_lang_code(track_lang);
    let raw_t = track_lang.trim().to_ascii_lowercase();
    for (idx, p) in prefs.iter().enumerate() {
        let norm_p = normalize_lang_code(p);
        let raw_p = p.trim().to_ascii_lowercase();
        if (!norm_t.is_empty() && norm_t == norm_p) || (!raw_t.is_empty() && raw_t == raw_p) {
            return Some(idx);
        }
    }
    None
}

fn score_track(
    track: &TrackCandidate,
    lang_prefs: &[String],
    prefer_kw: &[String],
    avoid_kw: &[String],
    want_forced: bool,
) -> i32 {
    let mut score = 0i32;
    if let Some(rank) = lang_match_rank(&track.language, lang_prefs) {
        score += 1000 - (rank as i32) * 100;
    }
    let title_lower = track.title.to_ascii_lowercase();
    if track.is_commentary
        || track.is_sdh
        || avoid_kw
            .iter()
            .any(|k| !k.is_empty() && title_lower.contains(&k.to_ascii_lowercase()))
    {
        score -= 400;
    }
    for (idx, kw) in prefer_kw.iter().enumerate() {
        if !kw.is_empty() && title_lower.contains(&kw.to_ascii_lowercase()) {
            score += 220 - (idx as i32) * 20;
            break;
        }
    }
    if want_forced && (track.is_forced || title_lower.contains("forced")) {
        score += 320;
    }
    if track.is_default {
        score += 30;
    }
    score
}

pub fn select_best_tracks(
    audio_tracks: &[TrackCandidate],
    sub_tracks: &[TrackCandidate],
    rules: &TrackPreferenceRules,
) -> TrackSelectionResult {
    let best_audio = audio_tracks
        .iter()
        .max_by_key(|t| {
            (
                score_track(
                    t,
                    &rules.preferred_audio_langs,
                    &[],
                    &rules.avoid_keywords,
                    false,
                ),
                std::cmp::Reverse(t.index),
            )
        })
        .cloned();

    let audio_matches_top_sub = best_audio.as_ref().is_some_and(|a| {
        rules.preferred_sub_langs.first().is_some_and(|sub_lang| {
            let na = normalize_lang_code(&a.language);
            let ns = normalize_lang_code(sub_lang);
            !na.is_empty() && na == ns
        })
    });

    let want_forced = rules.prefer_forced_when_audio_matches && audio_matches_top_sub;

    let best_sub = sub_tracks
        .iter()
        .max_by_key(|t| {
            (
                score_track(
                    t,
                    &rules.preferred_sub_langs,
                    &rules.prefer_sub_keywords,
                    &rules.avoid_keywords,
                    want_forced,
                ),
                std::cmp::Reverse(t.index),
            )
        })
        .cloned();

    let reason = match (&best_audio, &best_sub) {
        (Some(a), Some(s)) => format!(
            "Selected audio #{} ({}) and subtitle #{} ({}){}",
            a.index,
            a.language,
            s.index,
            s.language,
            if want_forced {
                " [forced preference]"
            } else {
                ""
            }
        ),
        (Some(a), None) => format!("Selected audio #{} ({})", a.index, a.language),
        (None, Some(s)) => format!("Selected subtitle #{} ({})", s.index, s.language),
        (None, None) => "No audio or subtitle tracks to score".to_string(),
    };

    TrackSelectionResult {
        audio_index: best_audio.map(|t| t.index),
        subtitle_index: best_sub.map(|t| t.index),
        reason,
    }
}
