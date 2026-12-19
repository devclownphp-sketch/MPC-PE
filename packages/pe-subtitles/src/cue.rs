use pe_types::ReferenceTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubtitleFormat {
    Srt,
    WebVtt,
    Ass,
    Ssa,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleCue {
    pub index: usize,
    pub start: ReferenceTime,
    pub end: ReferenceTime,
    pub text: String,
    pub style: String,
    pub actor: String,
    pub layer: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleTrack {
    pub format: SubtitleFormat,
    pub title: Option<String>,
    pub play_res_x: Option<u32>,
    pub play_res_y: Option<u32>,
    cues: Vec<SubtitleCue>,
    prefix_max_end: Vec<ReferenceTime>,
}

pub const MAX_SUBTITLE_CUES: usize = 100_000;

impl SubtitleTrack {
    pub fn new(format: SubtitleFormat, mut cues: Vec<SubtitleCue>) -> Self {
        cues.retain(|c| c.end > c.start);
        cues.sort_by_key(|c| (c.start, c.layer, c.end, c.index));
        if cues.len() > MAX_SUBTITLE_CUES {
            cues.truncate(MAX_SUBTITLE_CUES);
        }
        let prefix_max_end = build_prefix_max_end(&cues);
        Self {
            format,
            title: None,
            play_res_x: None,
            play_res_y: None,
            cues,
            prefix_max_end,
        }
    }

    pub fn cues(&self) -> &[SubtitleCue] {
        &self.cues
    }

    pub fn len(&self) -> usize {
        self.cues.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cues.is_empty()
    }

    pub fn active_cues_at(&self, time: ReferenceTime) -> Vec<&SubtitleCue> {
        if self.cues.is_empty() {
            return Vec::new();
        }
        let upper = self.cues.partition_point(|c| c.start <= time);
        if upper == 0 {
            return Vec::new();
        }
        let mut active = Vec::new();
        for i in (0..upper).rev() {
            if self.prefix_max_end[i] <= time {
                break;
            }
            if self.cues[i].end > time {
                active.push(&self.cues[i]);
            }
        }
        active.reverse();
        active
    }

    pub fn shift_all_ms(&mut self, delta_ms: i64) {
        let delta = ReferenceTime::from_millis(delta_ms);
        for cue in &mut self.cues {
            cue.start = ReferenceTime::from_ticks(cue.start.ticks().saturating_add(delta.ticks()));
            cue.end = ReferenceTime::from_ticks(cue.end.ticks().saturating_add(delta.ticks()));
        }
        self.prefix_max_end = build_prefix_max_end(&self.cues);
    }
}

fn build_prefix_max_end(cues: &[SubtitleCue]) -> Vec<ReferenceTime> {
    let mut out = Vec::with_capacity(cues.len());
    let mut max_end = ReferenceTime::from_ticks(i64::MIN);
    for cue in cues {
        if cue.end > max_end {
            max_end = cue.end;
        }
        out.push(max_end);
    }
    out
}

pub fn strip_markup_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_brace = 0usize;
    let mut in_angle = 0usize;
    for ch in text.chars() {
        match ch {
            '{' => in_brace += 1,
            '}' if in_brace > 0 => in_brace -= 1,
            '<' if in_brace == 0 => in_angle += 1,
            '>' if in_angle > 0 && in_brace == 0 => in_angle -= 1,
            _ if in_brace == 0 && in_angle == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}
