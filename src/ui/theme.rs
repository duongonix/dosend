use nsh_core::element::AdaptiveColor;

pub mod send_confirmation;

pub const BACKGROUND: u32 = 0x0B0B0B;
pub const SIDEBAR: u32 = 0x0B0B0B;
pub const SURFACE: u32 = 0x191919;
pub const SURFACE_ELEVATED: u32 = 0x202020;
pub const SURFACE_HOVER: u32 = 0x232323;
pub const SURFACE_SELECTED: u32 = 0xD1FF45;
pub const BORDER: u32 = 0x191919;
pub const BORDER_SUBTLE: u32 = 0x191919;
pub const PRIMARY: u32 = 0xD1FF45;
pub const PRIMARY_LIGHT: u32 = 0xDDFF73;
pub const CYAN: u32 = 0x3035F5;
pub const VIOLET: u32 = 0xC4B0F5;
pub const TEXT: u32 = 0xF5F5EF;
pub const SECONDARY: u32 = 0xC5C5C5;
pub const MUTED: u32 = 0x929292;
pub const SUCCESS: u32 = 0xD1FF45;
pub const WARNING: u32 = 0xFF842D;
pub const ERROR: u32 = 0xFF5252;
pub const INFO: u32 = 0x75BFFF;
pub const TOAST_WARNING: u32 = 0xFFD54F;
pub const PROGRESS_TRACK: u32 = 0x333333;
pub const FILE_LIST: u32 = 0x151515;
pub const FILE_ROW: u32 = 0x222222;
pub const TRANSFER_ACTION_DANGER: u32 = 0xFF5252;
pub const TRANSFER_ACTION_DANGER_HOVER: u32 = 0xFF7070;

pub const LIME: u32 = 0xD1FF45;
pub const PINK: u32 = 0xFF4DB5;
pub const LAVENDER: u32 = 0xC4B0F5;
pub const ORANGE: u32 = 0xFF842D;
pub const BLUE: u32 = 0x3035F5;
pub const WHITE: u32 = 0xF5F5EF;
pub const DARK: u32 = 0x090909;
pub const INPUT: u32 = 0x1D1D1D;
pub const FOCUS: u32 = 0xF5F5EF;

pub const DESKTOP_TAB_HEIGHT: f32 = 46.0;
pub const DESKTOP_TAB_TOP_RADIUS: f32 = 26.0;

pub const TRANSFER_ACTION_COMPACT_SIZE: f32 = 44.0;
pub const TRANSFER_ACTION_SIZE: f32 = 48.0;
pub const TRANSFER_ACTION_GAP: f32 = 8.0;
pub const TRANSFER_ACTION_ICON_SIZE: f32 = 16.0;

pub const FILE_ROW_MOBILE_HEIGHT: f32 = 48.0;
pub const FILE_ROW_DESKTOP_HEIGHT: f32 = 50.0;
pub const FILE_ICON_MOBILE_SIZE: f32 = 32.0;
pub const FILE_REMOVE_TARGET_SIZE: f32 = 44.0;
pub const FILE_ADD_TARGET_HEIGHT: f32 = 44.0;
pub const FILE_LIST_MOBILE_EMPTY_HEIGHT: f32 = 64.0;
pub const FILE_LIST_MOBILE_VISIBLE_ROWS: usize = 5;

pub fn color(hex: u32) -> AdaptiveColor {
    AdaptiveColor::rgb(hex, hex)
}

pub const fn accent_hover(color: u32) -> u32 {
    match color {
        LIME => 0xDDFF73,
        PINK => 0xFF73C5,
        LAVENDER => 0xD5C5FF,
        ORANGE => 0xFF9A50,
        BLUE => 0x454AFF,
        ERROR => TRANSFER_ACTION_DANGER_HOVER,
        _ => 0x252525,
    }
}

pub const fn accent_pressed(color: u32) -> u32 {
    match color {
        LIME => 0xB8E62F,
        ERROR => 0xE93F3F,
        PINK => 0xE93B9E,
        LAVENDER => 0xAC96DE,
        ORANGE => 0xE66E1E,
        BLUE => 0x2529D5,
        _ => 0x303030,
    }
}

pub const fn accent_foreground(color: u32) -> u32 {
    if color == BLUE { WHITE } else { DARK }
}
