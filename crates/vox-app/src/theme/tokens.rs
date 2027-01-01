use gpui_kit::{Hsla, rgb, rgba};
use vox_core::ThemePreference;

/// macOS Tahoe / Apple Native & Windows 11 Fluent design tokens.
#[derive(Debug, Clone, Copy)]
pub struct VoxPalette {
    pub bg_sidebar: Hsla,
    pub bg_sidebar_active: Hsla,
    pub bg_canvas: Hsla,
    pub bg_surface: Hsla,
    pub bg_elevated: Hsla,
    pub bg_hover: Hsla,
    pub bg_active: Hsla,
    pub control_track: Hsla,
    pub glass_bg: Hsla,
    pub glass_border: Hsla,
    pub backdrop: Hsla,
    pub fg_primary: Hsla,
    pub fg_secondary: Hsla,
    pub fg_muted: Hsla,
    pub border_subtle: Hsla,
    pub border_default: Hsla,
    pub accent: Hsla,
    pub accent_fill: Hsla,
    pub accent_border: Hsla,
    pub on_accent: Hsla,
    pub recording: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub danger: Hsla,
    pub badge_success_bg: Hsla,
    pub badge_accent_bg: Hsla,
    pub badge_warning_bg: Hsla,
    pub badge_neutral_bg: Hsla,
    pub switch_track_off: Hsla,
    pub switch_thumb: Hsla,
    pub win_close_hover: Hsla,
    pub card_blue: Hsla,
    pub card_indigo: Hsla,
    pub card_coral: Hsla,
    pub card_amber: Hsla,
    pub card_slate: Hsla,
    pub card_badge_bg: Hsla,
    pub card_on_color: Hsla,
    pub card_on_color_muted: Hsla,
}

impl VoxPalette {
    pub fn for_preference(pref: ThemePreference) -> Self {
        match pref {
            ThemePreference::Light => Self::light(),
            ThemePreference::Dark | ThemePreference::System => Self::dark(),
        }
    }

    pub fn dark() -> Self {
        Self {
            bg_sidebar: rgb(0x1C1C1E).into(),
            bg_sidebar_active: rgba(0xFFFFFF1A).into(),
            bg_canvas: rgb(0x141416).into(),
            bg_surface: rgb(0x222225).into(),
            bg_elevated: rgb(0x2C2C30).into(),
            bg_hover: rgba(0xFFFFFF10).into(),
            bg_active: rgba(0x0A84FF24).into(),
            control_track: rgb(0x2C2C30).into(),
            glass_bg: rgba(0x2C2C30E6).into(),
            glass_border: rgba(0xFFFFFF1E).into(),
            backdrop: rgba(0x0000008C).into(),
            fg_primary: rgb(0xF5F5F7).into(),
            fg_secondary: rgb(0xAEAEB2).into(),
            fg_muted: rgb(0x8E8E93).into(),
            border_subtle: rgba(0xFFFFFF12).into(),
            border_default: rgba(0xFFFFFF22).into(),
            accent: rgb(0x0A84FF).into(),
            accent_fill: rgb(0x0A84FF).into(),
            accent_border: rgba(0x0A84FF66).into(),
            on_accent: rgb(0xFFFFFF).into(),
            recording: rgb(0xFF453A).into(),
            success: rgb(0x30D158).into(),
            warning: rgb(0xFFD60A).into(),
            danger: rgb(0xFF453A).into(),
            badge_success_bg: rgba(0x30D15826).into(),
            badge_accent_bg: rgba(0x0A84FF2A).into(),
            badge_warning_bg: rgba(0xFFD60A24).into(),
            badge_neutral_bg: rgba(0xFFFFFF14).into(),
            switch_track_off: rgba(0xFFFFFF28).into(),
            switch_thumb: rgb(0xFFFFFF).into(),
            win_close_hover: rgb(0xE81123).into(),
            card_blue: rgb(0x3B5BDB).into(),
            card_indigo: rgb(0x6366E8).into(),
            card_coral: rgb(0xE0604A).into(),
            card_amber: rgb(0xD99B00).into(),
            card_slate: rgb(0x5A616E).into(),
            card_badge_bg: rgba(0xFFFFFF28).into(),
            card_on_color: rgb(0xFFFFFF).into(),
            card_on_color_muted: rgba(0xFFFFFFCC).into(),
        }
    }

    pub fn light() -> Self {
        Self {
            bg_sidebar: rgb(0xF2F1EF).into(),
            bg_sidebar_active: rgba(0x00000010).into(),
            bg_canvas: rgb(0xFAF9F8).into(),
            bg_surface: rgb(0xFFFFFF).into(),
            bg_elevated: rgb(0xF5F4F2).into(),
            bg_hover: rgba(0x0000000A).into(),
            bg_active: rgba(0x007AFF14).into(),
            control_track: rgb(0xECECEB).into(),
            glass_bg: rgba(0xFFFFFFE8).into(),
            glass_border: rgba(0x00000016).into(),
            backdrop: rgba(0x1D1D1F52).into(),
            fg_primary: rgb(0x1D1D1F).into(),
            fg_secondary: rgb(0x6E6E73).into(),
            fg_muted: rgb(0x8E8E93).into(),
            border_subtle: rgba(0x0000000D).into(),
            border_default: rgba(0x0000001C).into(),
            accent: rgb(0x007AFF).into(),
            accent_fill: rgb(0x007AFF).into(),
            accent_border: rgba(0x007AFF55).into(),
            on_accent: rgb(0xFFFFFF).into(),
            recording: rgb(0xFF3B30).into(),
            success: rgb(0x28A745).into(),
            warning: rgb(0xD97706).into(),
            danger: rgb(0xFF3B30).into(),
            badge_success_bg: rgba(0x34C7591E).into(),
            badge_accent_bg: rgba(0x007AFF18).into(),
            badge_warning_bg: rgba(0xFF95001E).into(),
            badge_neutral_bg: rgba(0x0000000B).into(),
            switch_track_off: rgba(0x0000001C).into(),
            switch_thumb: rgb(0xFFFFFF).into(),
            win_close_hover: rgb(0xE81123).into(),
            card_blue: rgb(0x4B6BF5).into(),
            card_indigo: rgb(0x8A8BF4).into(),
            card_coral: rgb(0xFF7E67).into(),
            card_amber: rgb(0xF5B800).into(),
            card_slate: rgb(0x8C94A0).into(),
            card_badge_bg: rgba(0xFFFFFF38).into(),
            card_on_color: rgb(0xFFFFFF).into(),
            card_on_color_muted: rgba(0xFFFFFFDC).into(),
        }
    }
}

pub mod typo {
    pub const PAGE_TITLE: f32 = 22.0;
    pub const HERO_VALUE: f32 = 24.0;
    pub const SECTION_TITLE: f32 = 15.0;
    pub const BODY: f32 = 13.5;
    pub const UI: f32 = 13.0;
    pub const META: f32 = 12.0;
    pub const CAPTION: f32 = 11.0;
    pub const BADGE: f32 = 10.0;
}
