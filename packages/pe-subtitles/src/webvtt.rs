use pe_types::ReferenceTime;

use crate::cue::{SubtitleCue, SubtitleFormat, SubtitleTrack};
use crate::encoding::normalize_newlines;

pub fn parse_webvtt(input: &str) -> SubtitleTrack {
    let text = normalize_newlines(input);
    let mut cues = Vec::new();
    let mut idx = 1usize;

    for block in text.split("\n\n") {
        let trimmed = block.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("WEBVTT")
            || trimmed.starts_with("NOTE")
            || trimmed.starts_with("STYLE")
            || trimmed.starts_with("REGION")
        {
            continue;
        }
        let lines: Vec<&str> = trimmed.lines().map(str::trim_end).collect();
        let timing_pos = if lines[0].contains("-->") {
            0
        } else if lines.len() > 1 && lines[1].contains("-->") {
            1
        } else {
            continue;
        };
        let Some((start, end)) = parse_vtt_timing(lines[timing_pos]) else {
            continue;
        };
        if timing_pos + 1 >= lines.len() {
            continue;
        }
        let body = lines[timing_pos + 1..].join("\n");
        cues.push(SubtitleCue {
            index: idx,
            start,
            end,
            text: body,
            style: "Default".to_string(),
            actor: String::new(),
            layer: 0,
        });
        idx += 1;
    }

    SubtitleTrack::new(SubtitleFormat::WebVtt, cues)
}

fn parse_vtt_timing(line: &str) -> Option<(ReferenceTime, ReferenceTime)> {
    let (left, right_all) = line.split_once("-->")?;
    let right = right_all.split_whitespace().next()?;
    let start = ReferenceTime::parse_timestamp(left.trim())?;
    let end = ReferenceTime::parse_timestamp(right.trim())?;
    Some((start, end))
}

pub fn format_webvtt(track: &SubtitleTrack) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for (i, cue) in track.cues().iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "{} --> {}\n{}\n",
            cue.start.format_hms_ms(),
            cue.end.format_hms_ms(),
            cue.text
        ));
    }
    out
}
