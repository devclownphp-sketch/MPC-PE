#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub const fn to_colorref_bgr(self) -> u32 {
        (self.r as u32) | ((self.g as u32) << 8) | ((self.b as u32) << 16)
    }

    pub fn relative_luminance(self) -> f64 {
        fn linearize(channel: u8) -> f64 {
            let s = f64::from(channel) / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linearize(self.r) + 0.7152 * linearize(self.g) + 0.0722 * linearize(self.b)
    }
}

pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let la = a.relative_luminance();
    let lb = b.relative_luminance();
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ThemeId {
    BlackClassic = 0,
    WhiteClassic = 1,
    PinkBlack = 2,
    PinkWhite = 3,
}

impl ThemeId {
    pub const COUNT: usize = 4;

    pub const fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::BlackClassic,
            1 => Self::WhiteClassic,
            2 => Self::PinkBlack,
            3 => Self::PinkWhite,
            _ => Self::PinkBlack,
        }
    }

    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::BlackClassic => "Black Classic",
            Self::WhiteClassic => "White Classic",
            Self::PinkBlack => "Pink Black",
            Self::PinkWhite => "Pink White",
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::BlackClassic => "black_classic",
            Self::WhiteClassic => "white_classic",
            Self::PinkBlack => "pink_black",
            Self::PinkWhite => "pink_white",
        }
    }

    pub const fn is_dark(self) -> bool {
        matches!(self, Self::BlackClassic | Self::PinkBlack)
    }

    pub const fn is_pink(self) -> bool {
        matches!(self, Self::PinkBlack | Self::PinkWhite)
    }

    pub const fn has_gradient_header(self) -> bool {
        matches!(self, Self::PinkWhite | Self::PinkBlack)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemePalette {
    pub id: u8,
    pub is_dark: bool,
    pub is_pink: bool,
    pub has_gradient_header: bool,
    pub caption_bg: Rgb,
    pub face_bg: Rgb,
    pub panel_bg: Rgb,
    pub ctrl_bg: Rgb,
    pub ctrl_border: Rgb,
    pub gridline: Rgb,
    pub header_grad_top: Rgb,
    pub header_grad_bottom: Rgb,
    pub text_primary: Rgb,
    pub text_secondary: Rgb,
    pub text_disabled: Rgb,
    pub accent: Rgb,
    pub accent_hover: Rgb,
    pub selection_bg: Rgb,
    pub selection_text: Rgb,
    pub focus_ring: Rgb,
    pub btn_face: Rgb,
    pub btn_hover: Rgb,
    pub btn_pressed: Rgb,
    pub btn_disabled: Rgb,
    pub seek_bg_top: Rgb,
    pub seek_bg_bottom: Rgb,
    pub seek_played_top: Rgb,
    pub seek_played_bottom: Rgb,
    pub seek_buf_top: Rgb,
    pub seek_buf_bottom: Rgb,
    pub seek_border: Rgb,
    pub seek_text: Rgb,
    pub hud_primary: Rgb,
    pub hud_secondary: Rgb,
    pub toolbar_bg_top: Rgb,
    pub toolbar_bg_bottom: Rgb,
    pub toolbar_icon: Rgb,
    pub status_bg_top: Rgb,
    pub status_bg_bottom: Rgb,
    pub status_divider: Rgb,
    pub status_text: Rgb,
    pub flybar_bg: Rgb,
    pub flybar_text_top: Rgb,
    pub flybar_text_bottom: Rgb,
}

pub const SLOT_CAPTION_BG: u32 = 0;
pub const SLOT_FACE_BG: u32 = 1;
pub const SLOT_PANEL_BG: u32 = 2;
pub const SLOT_CTRL_BG: u32 = 3;
pub const SLOT_CTRL_BORDER: u32 = 4;
pub const SLOT_GRIDLINE: u32 = 5;
pub const SLOT_HEADER_GRAD_TOP: u32 = 6;
pub const SLOT_HEADER_GRAD_BOTTOM: u32 = 7;
pub const SLOT_TEXT_PRIMARY: u32 = 8;
pub const SLOT_TEXT_SECONDARY: u32 = 9;
pub const SLOT_TEXT_DISABLED: u32 = 10;
pub const SLOT_ACCENT: u32 = 11;
pub const SLOT_ACCENT_HOVER: u32 = 12;
pub const SLOT_SELECTION_BG: u32 = 13;
pub const SLOT_SELECTION_TEXT: u32 = 14;
pub const SLOT_FOCUS_RING: u32 = 15;
pub const SLOT_BTN_FACE: u32 = 16;
pub const SLOT_BTN_HOVER: u32 = 17;
pub const SLOT_BTN_PRESSED: u32 = 18;
pub const SLOT_BTN_DISABLED: u32 = 19;
pub const SLOT_SEEK_BG_TOP: u32 = 20;
pub const SLOT_SEEK_BG_BOTTOM: u32 = 21;
pub const SLOT_SEEK_PLAYED_TOP: u32 = 22;
pub const SLOT_SEEK_PLAYED_BOTTOM: u32 = 23;
pub const SLOT_SEEK_BUF_TOP: u32 = 24;
pub const SLOT_SEEK_BUF_BOTTOM: u32 = 25;
pub const SLOT_SEEK_BORDER: u32 = 26;
pub const SLOT_SEEK_TEXT: u32 = 27;
pub const SLOT_HUD_PRIMARY: u32 = 28;
pub const SLOT_HUD_SECONDARY: u32 = 29;
pub const SLOT_TOOLBAR_BG_TOP: u32 = 30;
pub const SLOT_TOOLBAR_BG_BOTTOM: u32 = 31;
pub const SLOT_TOOLBAR_ICON: u32 = 32;
pub const SLOT_STATUS_BG_TOP: u32 = 33;
pub const SLOT_STATUS_BG_BOTTOM: u32 = 34;
pub const SLOT_STATUS_DIVIDER: u32 = 35;
pub const SLOT_STATUS_TEXT: u32 = 36;
pub const SLOT_FLYBAR_BG: u32 = 37;
pub const SLOT_FLYBAR_TEXT_TOP: u32 = 38;
pub const SLOT_FLYBAR_TEXT_BOTTOM: u32 = 39;

pub const fn palette_for(id: ThemeId) -> ThemePalette {
    match id {
        ThemeId::BlackClassic => ThemePalette {
            id: 0,
            is_dark: true,
            is_pink: false,
            has_gradient_header: false,
            caption_bg: Rgb::new(26, 30, 34),
            face_bg: Rgb::new(24, 28, 32),
            panel_bg: Rgb::new(30, 35, 40),
            ctrl_bg: Rgb::new(18, 22, 26),
            ctrl_border: Rgb::new(58, 66, 74),
            gridline: Rgb::new(38, 43, 49),
            header_grad_top: Rgb::new(30, 35, 40),
            header_grad_bottom: Rgb::new(24, 28, 32),
            text_primary: Rgb::new(226, 231, 236),
            text_secondary: Rgb::new(152, 162, 174),
            text_disabled: Rgb::new(108, 116, 124),
            accent: Rgb::new(82, 164, 245),
            accent_hover: Rgb::new(112, 184, 255),
            selection_bg: Rgb::new(34, 96, 168),
            selection_text: Rgb::new(248, 251, 255),
            focus_ring: Rgb::new(112, 176, 242),
            btn_face: Rgb::new(42, 48, 54),
            btn_hover: Rgb::new(56, 64, 72),
            btn_pressed: Rgb::new(32, 37, 42),
            btn_disabled: Rgb::new(32, 36, 40),
            seek_bg_top: Rgb::new(14, 18, 22),
            seek_bg_bottom: Rgb::new(24, 28, 34),
            seek_played_top: Rgb::new(66, 134, 206),
            seek_played_bottom: Rgb::new(42, 102, 172),
            seek_buf_top: Rgb::new(48, 60, 72),
            seek_buf_bottom: Rgb::new(66, 78, 90),
            seek_border: Rgb::new(54, 62, 70),
            seek_text: Rgb::new(224, 230, 236),
            hud_primary: Rgb::new(118, 232, 152),
            hud_secondary: Rgb::new(178, 206, 232),
            toolbar_bg_top: Rgb::new(32, 37, 42),
            toolbar_bg_bottom: Rgb::new(20, 24, 28),
            toolbar_icon: Rgb::new(222, 228, 234),
            status_bg_top: Rgb::new(24, 28, 32),
            status_bg_bottom: Rgb::new(18, 21, 25),
            status_divider: Rgb::new(48, 54, 60),
            status_text: Rgb::new(198, 205, 212),
            flybar_bg: Rgb::new(18, 21, 26),
            flybar_text_top: Rgb::new(118, 232, 152),
            flybar_text_bottom: Rgb::new(196, 214, 234),
        },
        ThemeId::WhiteClassic => ThemePalette {
            id: 1,
            is_dark: false,
            is_pink: false,
            has_gradient_header: false,
            caption_bg: Rgb::new(244, 246, 249),
            face_bg: Rgb::new(245, 247, 250),
            panel_bg: Rgb::new(251, 252, 254),
            ctrl_bg: Rgb::new(255, 255, 255),
            ctrl_border: Rgb::new(196, 204, 214),
            gridline: Rgb::new(226, 230, 236),
            header_grad_top: Rgb::new(250, 251, 253),
            header_grad_bottom: Rgb::new(240, 243, 248),
            text_primary: Rgb::new(24, 27, 32),
            text_secondary: Rgb::new(78, 86, 98),
            text_disabled: Rgb::new(136, 144, 156),
            accent: Rgb::new(20, 102, 198),
            accent_hover: Rgb::new(14, 82, 166),
            selection_bg: Rgb::new(22, 104, 198),
            selection_text: Rgb::new(255, 255, 255),
            focus_ring: Rgb::new(22, 104, 198),
            btn_face: Rgb::new(236, 240, 245),
            btn_hover: Rgb::new(222, 229, 238),
            btn_pressed: Rgb::new(206, 216, 228),
            btn_disabled: Rgb::new(238, 240, 243),
            seek_bg_top: Rgb::new(236, 240, 245),
            seek_bg_bottom: Rgb::new(226, 231, 238),
            seek_played_top: Rgb::new(42, 128, 220),
            seek_played_bottom: Rgb::new(22, 100, 188),
            seek_buf_top: Rgb::new(198, 212, 228),
            seek_buf_bottom: Rgb::new(182, 198, 218),
            seek_border: Rgb::new(184, 194, 206),
            seek_text: Rgb::new(24, 27, 32),
            hud_primary: Rgb::new(15, 96, 178),
            hud_secondary: Rgb::new(66, 74, 86),
            toolbar_bg_top: Rgb::new(248, 250, 252),
            toolbar_bg_bottom: Rgb::new(236, 240, 245),
            toolbar_icon: Rgb::new(34, 38, 46),
            status_bg_top: Rgb::new(242, 244, 248),
            status_bg_bottom: Rgb::new(234, 238, 244),
            status_divider: Rgb::new(204, 210, 218),
            status_text: Rgb::new(32, 36, 44),
            flybar_bg: Rgb::new(28, 32, 38),
            flybar_text_top: Rgb::new(124, 222, 255),
            flybar_text_bottom: Rgb::new(232, 238, 246),
        },
        ThemeId::PinkBlack => ThemePalette {
            id: 2,
            is_dark: true,
            is_pink: true,
            has_gradient_header: true,
            caption_bg: Rgb::new(27, 19, 24),
            face_bg: Rgb::new(24, 18, 22),
            panel_bg: Rgb::new(31, 23, 28),
            ctrl_bg: Rgb::new(36, 26, 33),
            ctrl_border: Rgb::new(98, 62, 82),
            gridline: Rgb::new(48, 34, 43),
            header_grad_top: Rgb::new(42, 24, 35),
            header_grad_bottom: Rgb::new(24, 18, 22),
            text_primary: Rgb::new(248, 236, 243),
            text_secondary: Rgb::new(196, 164, 182),
            text_disabled: Rgb::new(134, 108, 122),
            accent: Rgb::new(255, 92, 168),
            accent_hover: Rgb::new(255, 130, 190),
            selection_bg: Rgb::new(156, 38, 98),
            selection_text: Rgb::new(255, 246, 251),
            focus_ring: Rgb::new(255, 118, 184),
            btn_face: Rgb::new(48, 34, 43),
            btn_hover: Rgb::new(68, 44, 58),
            btn_pressed: Rgb::new(38, 26, 34),
            btn_disabled: Rgb::new(34, 26, 31),
            seek_bg_top: Rgb::new(20, 14, 18),
            seek_bg_bottom: Rgb::new(30, 20, 26),
            seek_played_top: Rgb::new(255, 106, 178),
            seek_played_bottom: Rgb::new(196, 44, 118),
            seek_buf_top: Rgb::new(82, 38, 62),
            seek_buf_bottom: Rgb::new(112, 50, 84),
            seek_border: Rgb::new(104, 56, 82),
            seek_text: Rgb::new(248, 234, 242),
            hud_primary: Rgb::new(255, 142, 198),
            hud_secondary: Rgb::new(224, 196, 212),
            toolbar_bg_top: Rgb::new(34, 22, 30),
            toolbar_bg_bottom: Rgb::new(22, 15, 20),
            toolbar_icon: Rgb::new(246, 224, 236),
            status_bg_top: Rgb::new(28, 19, 25),
            status_bg_bottom: Rgb::new(20, 14, 18),
            status_divider: Rgb::new(76, 46, 63),
            status_text: Rgb::new(232, 210, 222),
            flybar_bg: Rgb::new(24, 16, 22),
            flybar_text_top: Rgb::new(255, 132, 194),
            flybar_text_bottom: Rgb::new(244, 224, 236),
        },
        ThemeId::PinkWhite => ThemePalette {
            id: 3,
            is_dark: false,
            is_pink: true,
            has_gradient_header: true,
            caption_bg: Rgb::new(255, 236, 245),
            face_bg: Rgb::new(255, 246, 250),
            panel_bg: Rgb::new(255, 250, 253),
            ctrl_bg: Rgb::new(255, 255, 255),
            ctrl_border: Rgb::new(224, 174, 200),
            gridline: Rgb::new(244, 218, 232),
            header_grad_top: Rgb::new(255, 226, 241),
            header_grad_bottom: Rgb::new(255, 248, 252),
            text_primary: Rgb::new(36, 16, 28),
            text_secondary: Rgb::new(102, 56, 82),
            text_disabled: Rgb::new(158, 120, 140),
            accent: Rgb::new(196, 24, 108),
            accent_hover: Rgb::new(164, 18, 90),
            selection_bg: Rgb::new(194, 26, 108),
            selection_text: Rgb::new(255, 255, 255),
            focus_ring: Rgb::new(208, 36, 120),
            btn_face: Rgb::new(252, 232, 242),
            btn_hover: Rgb::new(248, 210, 230),
            btn_pressed: Rgb::new(240, 190, 216),
            btn_disabled: Rgb::new(248, 238, 243),
            seek_bg_top: Rgb::new(252, 230, 241),
            seek_bg_bottom: Rgb::new(246, 218, 233),
            seek_played_top: Rgb::new(242, 74, 156),
            seek_played_bottom: Rgb::new(196, 26, 108),
            seek_buf_top: Rgb::new(244, 196, 220),
            seek_buf_bottom: Rgb::new(236, 176, 206),
            seek_border: Rgb::new(218, 164, 192),
            seek_text: Rgb::new(36, 16, 28),
            hud_primary: Rgb::new(168, 18, 92),
            hud_secondary: Rgb::new(98, 52, 78),
            toolbar_bg_top: Rgb::new(255, 234, 245),
            toolbar_bg_bottom: Rgb::new(252, 244, 248),
            toolbar_icon: Rgb::new(62, 22, 44),
            status_bg_top: Rgb::new(255, 238, 246),
            status_bg_bottom: Rgb::new(250, 228, 240),
            status_divider: Rgb::new(224, 178, 202),
            status_text: Rgb::new(44, 20, 34),
            flybar_bg: Rgb::new(38, 20, 32),
            flybar_text_top: Rgb::new(255, 134, 194),
            flybar_text_bottom: Rgb::new(252, 236, 244),
        },
    }
}

pub fn theme_color_slot_bgr(theme_id: u8, slot: u32) -> u32 {
    let p = palette_for(ThemeId::from_u8(theme_id));
    let rgb = match slot {
        SLOT_CAPTION_BG => p.caption_bg,
        SLOT_FACE_BG => p.face_bg,
        SLOT_PANEL_BG => p.panel_bg,
        SLOT_CTRL_BG => p.ctrl_bg,
        SLOT_CTRL_BORDER => p.ctrl_border,
        SLOT_GRIDLINE => p.gridline,
        SLOT_HEADER_GRAD_TOP => p.header_grad_top,
        SLOT_HEADER_GRAD_BOTTOM => p.header_grad_bottom,
        SLOT_TEXT_PRIMARY => p.text_primary,
        SLOT_TEXT_SECONDARY => p.text_secondary,
        SLOT_TEXT_DISABLED => p.text_disabled,
        SLOT_ACCENT => p.accent,
        SLOT_ACCENT_HOVER => p.accent_hover,
        SLOT_SELECTION_BG => p.selection_bg,
        SLOT_SELECTION_TEXT => p.selection_text,
        SLOT_FOCUS_RING => p.focus_ring,
        SLOT_BTN_FACE => p.btn_face,
        SLOT_BTN_HOVER => p.btn_hover,
        SLOT_BTN_PRESSED => p.btn_pressed,
        SLOT_BTN_DISABLED => p.btn_disabled,
        SLOT_SEEK_BG_TOP => p.seek_bg_top,
        SLOT_SEEK_BG_BOTTOM => p.seek_bg_bottom,
        SLOT_SEEK_PLAYED_TOP => p.seek_played_top,
        SLOT_SEEK_PLAYED_BOTTOM => p.seek_played_bottom,
        SLOT_SEEK_BUF_TOP => p.seek_buf_top,
        SLOT_SEEK_BUF_BOTTOM => p.seek_buf_bottom,
        SLOT_SEEK_BORDER => p.seek_border,
        SLOT_SEEK_TEXT => p.seek_text,
        SLOT_HUD_PRIMARY => p.hud_primary,
        SLOT_HUD_SECONDARY => p.hud_secondary,
        SLOT_TOOLBAR_BG_TOP => p.toolbar_bg_top,
        SLOT_TOOLBAR_BG_BOTTOM => p.toolbar_bg_bottom,
        SLOT_TOOLBAR_ICON => p.toolbar_icon,
        SLOT_STATUS_BG_TOP => p.status_bg_top,
        SLOT_STATUS_BG_BOTTOM => p.status_bg_bottom,
        SLOT_STATUS_DIVIDER => p.status_divider,
        SLOT_STATUS_TEXT => p.status_text,
        SLOT_FLYBAR_BG => p.flybar_bg,
        SLOT_FLYBAR_TEXT_TOP => p.flybar_text_top,
        SLOT_FLYBAR_TEXT_BOTTOM => p.flybar_text_bottom,
        _ => p.face_bg,
    };
    rgb.to_colorref_bgr()
}

pub fn theme_from_name(raw: &str) -> Option<ThemeId> {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "0" | "black" | "black_classic" | "default" | "default_black" | "dark" => {
            Some(ThemeId::BlackClassic)
        }
        "1" | "white" | "white_classic" | "light" | "classic_light" => Some(ThemeId::WhiteClassic),
        "2" | "pink" | "pink_black" | "pink_dark" => Some(ThemeId::PinkBlack),
        "3" | "pink_white" | "pink_light" => Some(ThemeId::PinkWhite),
        _ => None,
    }
}
