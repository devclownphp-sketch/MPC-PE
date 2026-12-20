use pe_types::ReferenceTime;

use crate::cue::{SubtitleCue, SubtitleFormat, SubtitleTrack};
use crate::encoding::normalize_newlines;

#[derive(Default)]
struct EventColumns {
    total: usize,
    layer: Option<usize>,
    start: Option<usize>,
    end: Option<usize>,
    style: Option<usize>,
    name: Option<usize>,
    text: Option<usize>,
}

pub fn parse_ass(input: &str) -> SubtitleTrack {
    let text = normalize_newlines(input);
    let mut section = "";
    let mut format = SubtitleFormat::Ass;
    let mut title = None;
    let mut play_res_x = None;
    let mut play_res_y = None;
    let mut cols = EventColumns::default();
    let mut cues = Vec::new();
    let mut idx = 1usize;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line;
            if section.eq_ignore_ascii_case("[V4 Styles]") {
                format = SubtitleFormat::Ssa;
            }
            continue;
        }

        if section.eq_ignore_ascii_case("[Script Info]") {
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim();
                let val = v.trim();
                if key.eq_ignore_ascii_case("Title") && !val.is_empty() {
                    title = Some(val.to_string());
                } else if key.eq_ignore_ascii_case("PlayResX") {
                    play_res_x = val.parse::<u32>().ok();
                } else if key.eq_ignore_ascii_case("PlayResY") {
                    play_res_y = val.parse::<u32>().ok();
                }
            }
            continue;
        }

        if !section.eq_ignore_ascii_case("[Events]") {
            continue;
        }

        if let Some(rest) = strip_prefix_ci(line, "Format:") {
            let names: Vec<&str> = rest.split(',').map(str::trim).collect();
            cols = EventColumns {
                total: names.len(),
                layer: find_col(&names, "Layer").or_else(|| find_col(&names, "Marked")),
                start: find_col(&names, "Start"),
                end: find_col(&names, "End"),
                style: find_col(&names, "Style"),
                name: find_col(&names, "Name"),
                text: find_col(&names, "Text"),
            };
            continue;
        }

        if let Some(rest) = strip_prefix_ci(line, "Dialogue:") {
            if cols.total == 0 {
                continue;
            }
            let fields: Vec<&str> = rest.trim_start().splitn(cols.total, ',').collect();
            if fields.len() < cols.total {
                continue;
            }
            let (Some(si), Some(ei), Some(ti)) = (cols.start, cols.end, cols.text) else {
                continue;
            };
            let (Some(start), Some(end)) = (
                parse_ass_timestamp(fields[si]),
                parse_ass_timestamp(fields[ei]),
            ) else {
                continue;
            };
            let layer = cols
                .layer
                .and_then(|i| fields[i].trim().parse::<i32>().ok())
                .unwrap_or(0);
            let style = cols
                .style
                .map(|i| fields[i].trim().to_string())
                .unwrap_or_else(|| "Default".to_string());
            let actor = cols
                .name
                .map(|i| fields[i].trim().to_string())
                .unwrap_or_default();
            let body = fields[ti]
                .replace("\\N", "\n")
                .replace("\\n", "\n")
                .replace("\\h", " ");
            cues.push(SubtitleCue {
                index: idx,
                start,
                end,
                text: body,
                style,
                actor,
                layer,
            });
            idx += 1;
        }
    }

    let mut track = SubtitleTrack::new(format, cues);
    track.title = title;
    track.play_res_x = play_res_x;
    track.play_res_y = play_res_y;
    track
}

fn strip_prefix_ci<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    if line.len() < prefix.len() || !line.is_char_boundary(prefix.len()) {
        return None;
    }
    let (head, tail) = line.split_at(prefix.len());
    if head.eq_ignore_ascii_case(prefix) {
        Some(tail)
    } else {
        None
    }
}

fn find_col(names: &[&str], target: &str) -> Option<usize> {
    names.iter().position(|n| n.eq_ignore_ascii_case(target))
}

fn parse_ass_timestamp(raw: &str) -> Option<ReferenceTime> {
    let trimmed = raw.trim();
    let (hms, cs_opt) = trimmed
        .split_once('.')
        .map(|(a, b)| (a, Some(b)))
        .unwrap_or((trimmed, None));
    let mut parts = hms.split(':');
    let h = parts.next()?.parse::<u64>().ok()?;
    let m = parts.next()?.parse::<u64>().ok()?;
    let s = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() || m >= 60 || s >= 60 {
        return None;
    }
    let ms = match cs_opt {
        None => 0u64,
        Some(frac) => {
            if frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let mut padded = [b'0'; 3];
            for (i, b) in frac.bytes().take(3).enumerate() {
                padded[i] = b;
            }
            std::str::from_utf8(&padded).ok()?.parse::<u64>().ok()?
        }
    };
    let total_ms = h
        .checked_mul(3600)?
        .checked_add(m.checked_mul(60)?)?
        .checked_add(s)?
        .checked_mul(1000)?
        .checked_add(ms)?;
    ReferenceTime::from_millis(i64::try_from(total_ms).ok()?).into()
}

pub fn format_ass_timestamp(rt: ReferenceTime) -> String {
    let ms = rt.to_millis().max(0) as u64;
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1_000;
    let cs = (ms % 1_000) / 10;
    format!("{h}:{m:02}:{s:02}.{cs:02}")
}

fn sanitize_ass_dialogue(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    for ch in text.chars() {
        match ch {
            '{' => depth = depth.saturating_add(1),
            '}' => depth = depth.saturating_sub(1),
            '\r' => {}
            '\n' if depth == 0 => out.push_str("\\N"),
            c if depth == 0 && !c.is_control() => out.push(c),
            _ => {}
        }
    }
    out
}

pub fn merge_dual_tracks(
    primary: &SubtitleTrack,
    secondary: &SubtitleTrack,
    play_res_x: u32,
    play_res_y: u32,
) -> String {
    let rx = play_res_x.clamp(320, 7680);
    let ry = play_res_y.clamp(240, 4320);
    let font_size = (ry / 19).clamp(18, 120);
    let margin_v = (ry / 22).clamp(12, 160);
    let mut out = String::new();
    out.push_str("[Script Info]\n");
    out.push_str("Title: MPC-PE Pink Edition Dual Subtitles\n");
    out.push_str("ScriptType: v4.00+\n");
    out.push_str(&format!("PlayResX: {rx}\n"));
    out.push_str(&format!("PlayResY: {ry}\n"));
    out.push_str("WrapStyle: 0\n\n");
    out.push_str("[V4+ Styles]\n");
    out.push_str("Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n");
    out.push_str(&format!(
        "Style: Primary,Segoe UI,{font_size},&H00FFFFFF,&H000000FF,&H00141414,&H80000000,0,0,0,0,100,100,0,0,1,2,1,2,24,24,{margin_v},1\n"
    ));
    out.push_str(&format!(
        "Style: Secondary,Segoe UI,{font_size},&H00BE80FF,&H000000FF,&H00141414,&H80000000,0,0,0,0,100,100,0,0,1,2,1,8,24,24,{margin_v},1\n\n"
    ));
    out.push_str("[Events]\n");
    out.push_str(
        "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
    );

    let mut merged: Vec<(ReferenceTime, i32, &str, String)> =
        Vec::with_capacity(primary.cues().len() + secondary.cues().len());
    for cue in primary.cues() {
        merged.push((
            cue.start,
            0,
            "Primary",
            format!(
                "Dialogue: 0,{},{},Primary,,0,0,0,,{}\n",
                format_ass_timestamp(cue.start),
                format_ass_timestamp(cue.end),
                sanitize_ass_dialogue(&cue.text)
            ),
        ));
    }
    for cue in secondary.cues() {
        merged.push((
            cue.start,
            1,
            "Secondary",
            format!(
                "Dialogue: 1,{},{},Secondary,,0,0,0,,{}\n",
                format_ass_timestamp(cue.start),
                format_ass_timestamp(cue.end),
                sanitize_ass_dialogue(&cue.text)
            ),
        ));
    }
    merged.sort_by_key(|(start, layer, _, _)| (*start, *layer));
    for (_, _, _, line) in merged {
        out.push_str(&line);
    }
    out
}
