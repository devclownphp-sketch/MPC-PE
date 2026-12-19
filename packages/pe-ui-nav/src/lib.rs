#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum NavKey {
    Up = 0,
    Down = 1,
    Left = 2,
    Right = 3,
    Enter = 4,
    Space = 5,
    Escape = 6,
    Home = 7,
    End = 8,
    PageUp = 9,
    PageDown = 10,
}

impl NavKey {
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Up),
            1 => Some(Self::Down),
            2 => Some(Self::Left),
            3 => Some(Self::Right),
            4 => Some(Self::Enter),
            5 => Some(Self::Space),
            6 => Some(Self::Escape),
            7 => Some(Self::Home),
            8 => Some(Self::End),
            9 => Some(Self::PageUp),
            10 => Some(Self::PageDown),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum NavZone {
    SearchEdit = 0,
    SearchList = 1,
    PageTree = 2,
    PageControl = 3,
}

impl NavZone {
    pub const fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::SearchEdit,
            1 => Self::SearchList,
            2 => Self::PageTree,
            _ => Self::PageControl,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ControlKind {
    Other = 0,
    Checkbox = 1,
    Combo = 2,
    NumericEdit = 3,
    Slider = 4,
    Button = 5,
    TextEdit = 6,
    List = 7,
}

impl ControlKind {
    pub const fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::Checkbox,
            2 => Self::Combo,
            3 => Self::NumericEdit,
            4 => Self::Slider,
            5 => Self::Button,
            6 => Self::TextEdit,
            7 => Self::List,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NavAction {
    PassThrough,
    SelectSearchRow(usize),
    FocusSearchEdit,
    ActivateSearchRow(usize),
    ClearSearch,
    FocusRightPage,
    FocusLeftPane,
    MoveControlFocus(i32),
    ToggleControl,
    CycleCombo(i32),
    StepNumeric(i32),
    EnterDirectValueEdit,
    AdjustSlider(i32),
    InvokeButton,
}

pub const ACTION_PASS_THROUGH: i32 = 0;
pub const ACTION_SELECT_SEARCH_ROW: i32 = 1;
pub const ACTION_FOCUS_SEARCH_EDIT: i32 = 2;
pub const ACTION_ACTIVATE_SEARCH_ROW: i32 = 3;
pub const ACTION_CLEAR_SEARCH: i32 = 4;
pub const ACTION_FOCUS_RIGHT_PAGE: i32 = 5;
pub const ACTION_FOCUS_LEFT_PANE: i32 = 6;
pub const ACTION_MOVE_CONTROL_FOCUS: i32 = 7;
pub const ACTION_TOGGLE_CONTROL: i32 = 8;
pub const ACTION_CYCLE_COMBO: i32 = 9;
pub const ACTION_STEP_NUMERIC: i32 = 10;
pub const ACTION_ENTER_DIRECT_VALUE_EDIT: i32 = 11;
pub const ACTION_ADJUST_SLIDER: i32 = 12;
pub const ACTION_INVOKE_BUTTON: i32 = 13;

impl NavAction {
    pub const fn encode_code_and_arg(self) -> (i32, i32) {
        match self {
            Self::PassThrough => (ACTION_PASS_THROUGH, 0),
            Self::SelectSearchRow(i) => (ACTION_SELECT_SEARCH_ROW, i as i32),
            Self::FocusSearchEdit => (ACTION_FOCUS_SEARCH_EDIT, 0),
            Self::ActivateSearchRow(i) => (ACTION_ACTIVATE_SEARCH_ROW, i as i32),
            Self::ClearSearch => (ACTION_CLEAR_SEARCH, 0),
            Self::FocusRightPage => (ACTION_FOCUS_RIGHT_PAGE, 0),
            Self::FocusLeftPane => (ACTION_FOCUS_LEFT_PANE, 0),
            Self::MoveControlFocus(d) => (ACTION_MOVE_CONTROL_FOCUS, d),
            Self::ToggleControl => (ACTION_TOGGLE_CONTROL, 0),
            Self::CycleCombo(d) => (ACTION_CYCLE_COMBO, d),
            Self::StepNumeric(d) => (ACTION_STEP_NUMERIC, d),
            Self::EnterDirectValueEdit => (ACTION_ENTER_DIRECT_VALUE_EDIT, 0),
            Self::AdjustSlider(d) => (ACTION_ADJUST_SLIDER, d),
            Self::InvokeButton => (ACTION_INVOKE_BUTTON, 0),
        }
    }
}

pub fn route_options_key(
    zone: NavZone,
    key: NavKey,
    list_len: usize,
    list_sel: isize,
    control_kind: ControlKind,
    search_has_text: bool,
    direct_editing_numeric: bool,
) -> NavAction {
    match zone {
        NavZone::SearchEdit => match key {
            NavKey::Escape if search_has_text => NavAction::ClearSearch,
            NavKey::Down if list_len > 0 => {
                let next = if list_sel < 0 {
                    0
                } else {
                    ((list_sel as usize) + 1).min(list_len - 1)
                };
                NavAction::SelectSearchRow(next)
            }
            NavKey::Up if list_len > 0 && list_sel > 0 => {
                NavAction::SelectSearchRow((list_sel as usize) - 1)
            }
            NavKey::PageDown if list_len > 0 => {
                let cur = if list_sel < 0 { 0 } else { list_sel as usize };
                NavAction::SelectSearchRow((cur + 5).min(list_len - 1))
            }
            NavKey::PageUp if list_len > 0 && list_sel > 0 => {
                NavAction::SelectSearchRow((list_sel as usize).saturating_sub(5))
            }
            NavKey::Enter if list_len > 0 => {
                let idx = if list_sel < 0 {
                    0
                } else {
                    (list_sel as usize).min(list_len - 1)
                };
                NavAction::ActivateSearchRow(idx)
            }
            NavKey::Right if !search_has_text => NavAction::FocusRightPage,
            _ => NavAction::PassThrough,
        },
        NavZone::SearchList => match key {
            NavKey::Escape if search_has_text => NavAction::ClearSearch,
            NavKey::Down if list_len > 0 => {
                let cur = if list_sel < 0 { 0 } else { list_sel as usize };
                let next = if cur + 1 >= list_len { 0 } else { cur + 1 };
                NavAction::SelectSearchRow(next)
            }
            NavKey::Up if list_len > 0 => {
                if list_sel <= 0 {
                    NavAction::FocusSearchEdit
                } else {
                    NavAction::SelectSearchRow((list_sel as usize) - 1)
                }
            }
            NavKey::Home if list_len > 0 => NavAction::SelectSearchRow(0),
            NavKey::End if list_len > 0 => NavAction::SelectSearchRow(list_len - 1),
            NavKey::PageDown if list_len > 0 => {
                let cur = if list_sel < 0 { 0 } else { list_sel as usize };
                NavAction::SelectSearchRow((cur + 5).min(list_len - 1))
            }
            NavKey::PageUp if list_len > 0 => {
                let cur = if list_sel < 0 { 0 } else { list_sel as usize };
                NavAction::SelectSearchRow(cur.saturating_sub(5))
            }
            NavKey::Right | NavKey::Enter | NavKey::Space if list_len > 0 => {
                let idx = if list_sel < 0 {
                    0
                } else {
                    (list_sel as usize).min(list_len - 1)
                };
                NavAction::ActivateSearchRow(idx)
            }
            NavKey::Left => NavAction::FocusSearchEdit,
            _ => NavAction::PassThrough,
        },
        NavZone::PageTree => match key {
            NavKey::Right | NavKey::Enter => NavAction::FocusRightPage,
            NavKey::Escape if search_has_text => NavAction::ClearSearch,
            _ => NavAction::PassThrough,
        },
        NavZone::PageControl => match control_kind {
            ControlKind::Checkbox => match key {
                NavKey::Space | NavKey::Enter => NavAction::ToggleControl,
                NavKey::Down => NavAction::MoveControlFocus(1),
                NavKey::Up => NavAction::MoveControlFocus(-1),
                NavKey::Right => NavAction::MoveControlFocus(1),
                NavKey::Left => NavAction::FocusLeftPane,
                _ => NavAction::PassThrough,
            },
            ControlKind::Combo => match key {
                NavKey::Up => NavAction::CycleCombo(-1),
                NavKey::Down => NavAction::CycleCombo(1),
                NavKey::Right => NavAction::CycleCombo(1),
                NavKey::Left => NavAction::CycleCombo(-1),
                NavKey::Space | NavKey::Enter => NavAction::CycleCombo(1),
                _ => NavAction::PassThrough,
            },
            ControlKind::NumericEdit => match key {
                NavKey::Up => NavAction::StepNumeric(1),
                NavKey::Down => NavAction::StepNumeric(-1),
                NavKey::Right if !direct_editing_numeric => NavAction::StepNumeric(1),
                NavKey::Left if !direct_editing_numeric => NavAction::StepNumeric(-1),
                NavKey::Enter => NavAction::EnterDirectValueEdit,
                NavKey::Escape if direct_editing_numeric => NavAction::FocusLeftPane,
                _ => NavAction::PassThrough,
            },
            ControlKind::Slider => match key {
                NavKey::Left => NavAction::AdjustSlider(-1),
                NavKey::Right => NavAction::AdjustSlider(1),
                NavKey::Down => NavAction::MoveControlFocus(1),
                NavKey::Up => NavAction::MoveControlFocus(-1),
                _ => NavAction::PassThrough,
            },
            ControlKind::Button => match key {
                NavKey::Space | NavKey::Enter => NavAction::InvokeButton,
                NavKey::Down | NavKey::Right => NavAction::MoveControlFocus(1),
                NavKey::Up => NavAction::MoveControlFocus(-1),
                NavKey::Left => NavAction::FocusLeftPane,
                _ => NavAction::PassThrough,
            },
            ControlKind::TextEdit | ControlKind::List | ControlKind::Other => {
                NavAction::PassThrough
            }
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoundedRange {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub fast_step: f64,
    pub decimals: u8,
}

pub const RANGE_SEEK_SMALL_SECS: u32 = 1;
pub const RANGE_SEEK_MEDIUM_SECS: u32 = 2;
pub const RANGE_SEEK_LARGE_SECS: u32 = 3;
pub const RANGE_SEEK_COALESCE_MS: u32 = 4;
pub const RANGE_SLIDER_PERCENT: u32 = 5;

pub const fn range_preset(preset_id: u32) -> BoundedRange {
    match preset_id {
        RANGE_SEEK_SMALL_SECS => BoundedRange {
            min: 0.1,
            max: 3600.0,
            step: 0.5,
            fast_step: 1.0,
            decimals: 1,
        },
        RANGE_SEEK_MEDIUM_SECS => BoundedRange {
            min: 0.1,
            max: 3600.0,
            step: 1.0,
            fast_step: 5.0,
            decimals: 1,
        },
        RANGE_SEEK_LARGE_SECS => BoundedRange {
            min: 1.0,
            max: 3600.0,
            step: 5.0,
            fast_step: 15.0,
            decimals: 0,
        },
        RANGE_SEEK_COALESCE_MS => BoundedRange {
            min: 0.0,
            max: 500.0,
            step: 5.0,
            fast_step: 25.0,
            decimals: 0,
        },
        RANGE_SLIDER_PERCENT => BoundedRange {
            min: 0.0,
            max: 100.0,
            step: 5.0,
            fast_step: 10.0,
            decimals: 0,
        },
        _ => BoundedRange {
            min: 0.0,
            max: 10000.0,
            step: 1.0,
            fast_step: 10.0,
            decimals: 0,
        },
    }
}

impl BoundedRange {
    pub fn clamp(self, value: f64) -> f64 {
        if !value.is_finite() {
            return self.min;
        }
        let clamped = value.clamp(self.min, self.max);
        let factor = 10_f64.powi(i32::from(self.decimals));
        (clamped * factor).round() / factor
    }

    pub fn step_value(self, current: f64, direction: i32, fast: bool) -> f64 {
        let base = if current.is_finite() {
            current
        } else {
            self.min
        };
        let delta = if fast { self.fast_step } else { self.step };
        let signed = if direction > 0 {
            delta
        } else if direction < 0 {
            -delta
        } else {
            0.0
        };
        self.clamp(base + signed)
    }

    pub fn parse_and_clamp(self, raw: &str, fallback: f64) -> f64 {
        let trimmed = raw.trim().replace(',', ".");
        match trimmed.parse::<f64>() {
            Ok(v) if v.is_finite() => self.clamp(v),
            _ => self.clamp(fallback),
        }
    }

    pub fn format_value(self, value: f64) -> String {
        let v = self.clamp(value);
        if self.decimals == 0 || (v - v.round()).abs() < 1e-6 {
            format!("{:.0}", v.round())
        } else {
            format!("{:.*}", usize::from(self.decimals), v)
        }
    }
}

pub fn truncate_ellipsis(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let clean: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = clean.chars().count();
    if count <= max_chars {
        return clean;
    }
    if max_chars == 1 {
        return "\u{2026}".to_string();
    }
    let mut out: String = clean.chars().take(max_chars - 1).collect();
    while out.ends_with(' ') {
        out.pop();
    }
    out.push('\u{2026}');
    out
}

pub fn format_search_card(
    title: &str,
    page_name: &str,
    description: &str,
    max_title_chars: usize,
    max_sub_chars: usize,
) -> (String, String) {
    let line1 = truncate_ellipsis(title, max_title_chars);
    let sub_raw = if page_name.trim().is_empty() {
        description.trim().to_string()
    } else if description.trim().is_empty() {
        page_name.trim().to_string()
    } else {
        format!("{} \u{00B7} {}", page_name.trim(), description.trim())
    };
    let line2 = truncate_ellipsis(&sub_raw, max_sub_chars);
    (line1, line2)
}
