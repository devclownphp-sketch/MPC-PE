use pe_types::ReferenceTime;

use crate::cue::{SubtitleCue, SubtitleFormat, SubtitleTrack};
use crate::encoding::normalize_newlines;

pub fn parse_srt(input: &str) -> SubtitleTrack {
    let text = normalize_newlines(input);
    let mut cues = Vec::new();
    let mut fallback_idx = 1usize;

    for block in text.split("\n\n") {
        let lines: Vec<&str> = block
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.trim().is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }
        let mut cursor = 0usize;
        let mut index = fallback_idx;
        if let Ok(parsed_idx) = lines[0].trim().parse::<usize>() {
            index = parsed_idx;
            cursor = 1;
        }
        if cursor >= lines.len() {
            continue;
        }
        let Some((start, end)) = parse_timing_line(lines[cursor]) else {
            continue;
        };
        if cursor + 1 >= lines.len() {
            continue;
        }
        let body = lines[cursor + 1..].join("\n");
        cues.push(SubtitleCue {
            index,
            start,
            end,
            text: body,
            style: "Default".to_string(),
            actor: String::new(),
            layer: 0,
        });
        fallback_idx = index.saturating_add(1);
    }

    SubtitleTrack::new(SubtitleFormat::Srt, cues)
}

fn parse_timing_line(line: &str) -> Option<(ReferenceTime, ReferenceTime)> {
    let (left, right_all) = line.split_once("-->")?;
    let right = right_all.split_whitespace().next()?;
    let start = ReferenceTime::parse_timestamp(left.trim())?;
    let end = ReferenceTime::parse_timestamp(right.trim())?;
    Some((start, end))
}

fn format_srt_time(t: ReferenceTime) -> String {
    t.format_hms_ms().replace('.', ",")
}

pub fn format_srt(track: &SubtitleTrack) -> String {
    let mut out = String::new();
    for (i, cue) in track.cues().iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n",
            i + 1,
            format_srt_time(cue.start),
            format_srt_time(cue.end),
            cue.text
        ));
    }
    out
}
