use pe_types::ReferenceTime;

use crate::cue::SubtitleTrack;

pub fn strip_sdh_annotations(text: &str) -> String {
    let no_brackets = remove_paired_spans(text, '[', ']');
    let no_parens = remove_paired_spans(&no_brackets, '(', ')');
    let no_music = remove_musical_spans(&no_parens);
    let spans_removed = no_music != text;

    let mut lines = Vec::new();
    for raw_line in no_music.lines() {
        let no_speaker = strip_speaker_prefix(raw_line);
        let collapsed = collapse_spaces(&no_speaker);
        if collapsed.is_empty() {
            continue;
        }
        if spans_removed && matches!(collapsed.as_str(), "-" | "—" | "–") {
            continue;
        }
        lines.push(collapsed);
    }
    lines.join("\n")
}

pub fn clean_track_sdh(track: &SubtitleTrack) -> SubtitleTrack {
    let mut cleaned = Vec::with_capacity(track.len());
    for cue in track.cues() {
        let text = strip_sdh_annotations(&cue.text);
        if text.is_empty() {
            continue;
        }
        let mut next = cue.clone();
        next.text = text;
        next.index = cleaned.len() + 1;
        cleaned.push(next);
    }
    rebuild_track_with_metadata(track, cleaned)
}

pub fn rescale_track_fps(
    track: &SubtitleTrack,
    src_fps: f64,
    dst_fps: f64,
) -> Result<SubtitleTrack, String> {
    if !src_fps.is_finite() || src_fps <= 0.0 {
        return Err("source fps must be finite and greater than zero".to_string());
    }
    if !dst_fps.is_finite() || dst_fps <= 0.0 {
        return Err("destination fps must be finite and greater than zero".to_string());
    }
    let ratio = src_fps / dst_fps;
    if !ratio.is_finite() || ratio <= 0.0 {
        return Err("fps conversion ratio must be finite and greater than zero".to_string());
    }

    let mut cues = Vec::with_capacity(track.len());
    for cue in track.cues() {
        let start = scale_time(cue.start, ratio)?;
        let end = scale_time(cue.end, ratio)?;
        if end <= start {
            continue;
        }
        let mut next = cue.clone();
        next.start = start;
        next.end = end;
        cues.push(next);
    }
    Ok(rebuild_track_with_metadata(track, cues))
}

pub fn shift_track_ms(track: &SubtitleTrack, delta_ms: i64) -> SubtitleTrack {
    let delta = ReferenceTime::from_millis(delta_ms);
    let mut cues = Vec::with_capacity(track.len());
    for cue in track.cues() {
        let raw_start = cue.start.ticks().saturating_add(delta.ticks());
        let raw_end = cue.end.ticks().saturating_add(delta.ticks());
        let start = ReferenceTime::from_ticks(raw_start).max(ReferenceTime::ZERO);
        let end = ReferenceTime::from_ticks(raw_end);
        if end <= start {
            continue;
        }
        let mut next = cue.clone();
        next.start = start;
        next.end = end;
        cues.push(next);
    }
    rebuild_track_with_metadata(track, cues)
}

pub fn export_srt(track: &SubtitleTrack) -> String {
    crate::srt::format_srt(track)
}

fn rebuild_track_with_metadata(
    source: &SubtitleTrack,
    cues: Vec<crate::cue::SubtitleCue>,
) -> SubtitleTrack {
    let mut out = SubtitleTrack::new(source.format, cues);
    out.title = source.title.clone();
    out.play_res_x = source.play_res_x;
    out.play_res_y = source.play_res_y;
    out
}

fn scale_time(time: ReferenceTime, ratio: f64) -> Result<ReferenceTime, String> {
    let scaled = time.ticks() as f64 * ratio;
    if !scaled.is_finite() || scaled >= i64::MAX as f64 || scaled <= i64::MIN as f64 {
        return Err("scaled subtitle timestamp exceeds representable range".to_string());
    }
    Ok(ReferenceTime::from_ticks(scaled.round() as i64))
}

fn remove_paired_spans(input: &str, open: char, close: char) -> String {
    let mut out = String::with_capacity(input.len());
    let mut stack: Vec<usize> = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == open {
            stack.push(out.len());
            out.push(ch);
        } else if ch == close {
            if let Some(start) = stack.pop() {
                out.truncate(start);
                if stack.is_empty() {
                    let prev_non_space =
                        out.chars().next_back().is_some_and(|c| !c.is_whitespace());
                    let next_word_char = chars.peek().is_some_and(|c| c.is_alphanumeric());
                    if prev_non_space && next_word_char {
                        out.push(' ');
                    }
                }
            } else {
                out.push(ch);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn remove_musical_spans(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut open_pos: Option<usize> = None;
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '♪' {
            if let Some(start) = open_pos.take() {
                out.truncate(start);
                let prev_non_space = out.chars().next_back().is_some_and(|c| !c.is_whitespace());
                let next_word_char = chars.peek().is_some_and(|c| c.is_alphanumeric());
                if prev_non_space && next_word_char {
                    out.push(' ');
                }
            } else {
                open_pos = Some(out.len());
                out.push(ch);
            }
        } else {
            out.push(ch);
        }
    }
    if let Some(start) = open_pos {
        out.drain(start..start + '♪'.len_utf8());
    }
    out
}

fn strip_speaker_prefix(line: &str) -> String {
    let trimmed = line.trim();
    let (dash_prefix, rest) = if let Some(after) = trimmed.strip_prefix("- ") {
        ("- ", after)
    } else if let Some(after) = trimmed.strip_prefix("— ") {
        ("— ", after)
    } else if let Some(after) = trimmed.strip_prefix("– ") {
        ("– ", after)
    } else {
        ("", trimmed)
    };
    let Some((candidate, after_colon)) = rest.split_once(':') else {
        return trimmed.to_string();
    };
    if !after_colon.is_empty() && !after_colon.starts_with(' ') {
        return trimmed.to_string();
    }
    let speaker = candidate.trim_end();
    if !is_all_caps_speaker(speaker) {
        return trimmed.to_string();
    }
    let dialogue = after_colon.trim_start();
    if dialogue.is_empty() {
        String::new()
    } else if dash_prefix.is_empty() {
        dialogue.to_string()
    } else {
        format!("{dash_prefix}{dialogue}")
    }
}

fn is_all_caps_speaker(speaker: &str) -> bool {
    if speaker.is_empty() {
        return false;
    }
    let mut uppercase_letters = 0usize;
    for ch in speaker.chars() {
        if ch.is_alphabetic() {
            if !ch.is_uppercase() {
                return false;
            }
            uppercase_letters += 1;
        } else if !matches!(ch, ' ' | '.' | '\'' | '-' | '#' | '0'..='9' | '/' | '&') {
            return false;
        }
    }
    uppercase_letters >= 2
}

fn collapse_spaces(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut prev_space = false;
    for ch in line.trim().chars() {
        if ch == ' ' || ch == '\t' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}
