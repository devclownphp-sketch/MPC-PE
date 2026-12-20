#![forbid(unsafe_code)]

use pe_types::ReferenceTime;
use pe_types::time::TICKS_PER_SECOND;
use serde::{Deserialize, Serialize};

pub const MAX_CHAPTERS: usize = 2000;
pub const DEFAULT_MAX_SKIP_SECS: u64 = 240;

const MAX_OPENING_DURATION_SECS: f64 = 240.0;
const OPENING_WINDOW_RATIO: f64 = 0.35;
const ENDING_WINDOW_START_RATIO: f64 = 0.70;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChapterCategory {
    Content,
    Opening,
    Recap,
    Ending,
    Preview,
    Credits,
    Sponsor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaChapter {
    pub title: String,
    pub start: ReferenceTime,
    pub end: ReferenceTime,
    pub category: ChapterCategory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkipPolicy {
    pub skip_opening: bool,
    pub skip_recap: bool,
    pub skip_ending: bool,
    pub skip_preview: bool,
    pub skip_credits: bool,
    pub skip_sponsor: bool,
    pub max_skip_secs: u64,
}

impl Default for SkipPolicy {
    fn default() -> Self {
        Self {
            skip_opening: true,
            skip_recap: true,
            skip_ending: false,
            skip_preview: false,
            skip_credits: false,
            skip_sponsor: true,
            max_skip_secs: DEFAULT_MAX_SKIP_SECS,
        }
    }
}

impl SkipPolicy {
    pub fn should_skip(&self, category: ChapterCategory) -> bool {
        match category {
            ChapterCategory::Content => false,
            ChapterCategory::Opening => self.skip_opening,
            ChapterCategory::Recap => self.skip_recap,
            ChapterCategory::Ending => self.skip_ending,
            ChapterCategory::Preview => self.skip_preview,
            ChapterCategory::Credits => self.skip_credits,
            ChapterCategory::Sponsor => self.skip_sponsor,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkipAction {
    pub from: ReferenceTime,
    pub to: ReferenceTime,
    pub category: ChapterCategory,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChapterTimeline {
    chapters: Vec<MediaChapter>,
    total_duration: ReferenceTime,
}

impl ChapterTimeline {
    pub fn from_raw(mut raw: Vec<(String, ReferenceTime)>, total_duration: ReferenceTime) -> Self {
        let total = total_duration.max(ReferenceTime::ZERO);
        let has_total = total.ticks() > 0;
        let total_secs = has_total.then(|| total.to_secs_f64());

        raw.sort_by_key(|(_, start)| *start);
        raw.truncate(MAX_CHAPTERS);

        let mut chapters = Vec::with_capacity(raw.len());
        let mut iter = raw.into_iter().peekable();
        while let Some((title, raw_start)) = iter.next() {
            let start = raw_start.max(ReferenceTime::ZERO);
            let raw_end = match iter.peek() {
                Some((_, raw_next_start)) => {
                    let next_start = (*raw_next_start).max(ReferenceTime::ZERO);
                    if has_total {
                        next_start.min(total)
                    } else {
                        next_start
                    }
                }
                None if has_total => total,
                None => start,
            };
            let end = raw_end.max(start);
            let start_secs = start.to_secs_f64();
            let duration_secs =
                ReferenceTime::from_ticks(end.ticks() - start.ticks()).to_secs_f64();
            let category = classify_chapter_title(&title, start_secs, duration_secs, total_secs);
            chapters.push(MediaChapter {
                title,
                start,
                end,
                category,
            });
        }

        Self {
            chapters,
            total_duration: total,
        }
    }

    pub fn chapters(&self) -> &[MediaChapter] {
        &self.chapters
    }

    pub fn total_duration(&self) -> ReferenceTime {
        self.total_duration
    }

    pub fn len(&self) -> usize {
        self.chapters.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chapters.is_empty()
    }

    pub fn find_skip_target(
        &self,
        position: ReferenceTime,
        policy: &SkipPolicy,
    ) -> Option<SkipAction> {
        let idx = self
            .chapters
            .partition_point(|chapter| chapter.start <= position)
            .checked_sub(1)?;
        let current = self.chapters.get(idx)?;
        if position >= current.end || !policy.should_skip(current.category) {
            return None;
        }

        let max_skip_ticks = i128::from(policy.max_skip_secs) * i128::from(TICKS_PER_SECOND);
        if !span_within_limit(current.start, current.end, max_skip_ticks) {
            return None;
        }

        let mut merged_end = current.end;
        for next in &self.chapters[idx + 1..] {
            if next.start != merged_end || !policy.should_skip(next.category) {
                break;
            }
            if !span_within_limit(current.start, next.end, max_skip_ticks) {
                break;
            }
            merged_end = next.end;
        }

        Some(SkipAction {
            from: current.start,
            to: merged_end,
            category: current.category,
            title: current.title.clone(),
        })
    }
}

pub fn classify_chapter_title(
    title: &str,
    start_secs: f64,
    duration_secs: f64,
    total_duration_secs: Option<f64>,
) -> ChapterCategory {
    let normalized = title.to_lowercase();
    let tokens: Vec<&str> = normalized
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return ChapterCategory::Content;
    }

    if is_recap(&tokens) {
        return ChapterCategory::Recap;
    }
    if is_opening(&tokens) && opening_guard_ok(start_secs, duration_secs, total_duration_secs) {
        return ChapterCategory::Opening;
    }
    if is_preview(&tokens) {
        return ChapterCategory::Preview;
    }
    if is_credits(&tokens) {
        return ChapterCategory::Credits;
    }
    if is_ending(&tokens) && ending_guard_ok(start_secs, total_duration_secs) {
        return ChapterCategory::Ending;
    }
    if is_sponsor(&tokens) {
        return ChapterCategory::Sponsor;
    }

    ChapterCategory::Content
}

fn is_numbered_tag(token: &str, prefix: &str) -> bool {
    token
        .strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.bytes().all(|b| b.is_ascii_digit()))
}

fn contains_phrase(tokens: &[&str], phrase: &[&str]) -> bool {
    if phrase.is_empty() || phrase.len() > tokens.len() {
        return false;
    }
    tokens.windows(phrase.len()).any(|window| window == phrase)
}

fn is_recap(tokens: &[&str]) -> bool {
    tokens.contains(&"recap")
        || contains_phrase(tokens, &["previously", "on"])
        || contains_phrase(tokens, &["last", "time"])
}

fn is_opening(tokens: &[&str]) -> bool {
    tokens
        .iter()
        .any(|t| is_numbered_tag(t, "op") || matches!(*t, "opening" | "intro"))
        || contains_phrase(tokens, &["title", "sequence"])
        || contains_phrase(tokens, &["theme", "song"])
        || contains_phrase(tokens, &["main", "titles"])
        || contains_phrase(tokens, &["main", "title"])
}

fn is_preview(tokens: &[&str]) -> bool {
    tokens.iter().any(|t| matches!(*t, "preview" | "teaser"))
        || contains_phrase(tokens, &["next", "episode"])
        || contains_phrase(tokens, &["next", "time"])
}

fn is_credits(tokens: &[&str]) -> bool {
    tokens.contains(&"credits") || contains_phrase(tokens, &["staff", "roll"])
}

fn is_ending(tokens: &[&str]) -> bool {
    tokens
        .iter()
        .any(|t| is_numbered_tag(t, "ed") || matches!(*t, "ending" | "outro"))
        || contains_phrase(tokens, &["end", "theme"])
}

fn is_sponsor(tokens: &[&str]) -> bool {
    tokens.iter().any(|t| {
        matches!(
            *t,
            "sponsor" | "ad" | "commercial" | "promotion" | "intermission"
        )
    })
}

fn opening_guard_ok(start_secs: f64, duration_secs: f64, total_duration_secs: Option<f64>) -> bool {
    if !start_secs.is_finite() || start_secs < 0.0 {
        return false;
    }
    if !duration_secs.is_finite() || !(0.0..=MAX_OPENING_DURATION_SECS).contains(&duration_secs) {
        return false;
    }
    match total_duration_secs {
        Some(total) if total.is_finite() && total > 0.0 => {
            start_secs <= total * OPENING_WINDOW_RATIO
        }
        _ => true,
    }
}

fn ending_guard_ok(start_secs: f64, total_duration_secs: Option<f64>) -> bool {
    match total_duration_secs {
        Some(total) if total.is_finite() && total > 0.0 => {
            start_secs.is_finite() && start_secs >= total * ENDING_WINDOW_START_RATIO
        }
        _ => start_secs.is_finite() && start_secs >= 0.0,
    }
}

fn span_within_limit(start: ReferenceTime, end: ReferenceTime, max_skip_ticks: i128) -> bool {
    let span = i128::from(end.ticks()) - i128::from(start.ticks());
    span > 0 && span <= max_skip_ticks
}
