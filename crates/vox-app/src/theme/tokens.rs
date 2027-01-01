use gpui_kit::{Hsla, rgb, rgba};
use vox_core::ThemePreference;

/// L0 Codex Precision Workbench + Voicebox Split-Studio design tokens (`docs/DESIGN_SYSTEM.md`).
#[derive(Debug, Clone, Copy)]
pub struct VoxPalette {
    pub bg_sidebar: Hsla,
    pub bg_canvas: Hsla,
    pub bg_surface: Hsla,
    pub bg_elevated: Hsla,
    pub bg_hover: Hsla,
    pub bg_active: Hsla,
    pub control_track: Hsla,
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
            bg_sidebar: rgb(0x0B0B0E).into(),
            bg_canvas: rgb(0x111114).into(),
            bg_surface: rgb(0x18181C).into(),
            bg_elevated: rgb(0x202026).into(),
            bg_hover: rgba(0xFFFFFF0D).into(),
            bg_active: rgba(0x3B82F622).into(),
            control_track: rgb(0x212127).into(),
            fg_primary: rgb(0xF4F4F5).into(),
            fg_secondary: rgb(0xA1A1AA).into(),
            fg_muted: rgb(0x71717A).into(),
            border_subtle: rgba(0xFFFFFF08).into(),
            border_default: rgba(0xFFFFFF12).into(),
            accent: rgb(0x3B82F6).into(),
            accent_fill: rgb(0x2563EB).into(),
            accent_border: rgba(0x3B82F666).into(),
            on_accent: rgb(0xFFFFFF).into(),
            recording: rgb(0xF87171).into(),
            success: rgb(0x4ADE80).into(),
            warning: rgb(0xFBBF24).into(),
            danger: rgb(0xEF4444).into(),
        }
    }

    pub fn light() -> Self {
        Self {
            bg_sidebar: rgb(0xEDF2F7).into(),
            bg_canvas: rgb(0xF3F6FA).into(),
            bg_surface: rgb(0xFFFFFF).into(),
            bg_elevated: rgb(0xF8FAFC).into(),
            bg_hover: rgba(0x0F172A0A).into(),
            bg_active: rgba(0x0169CC18).into(),
            control_track: rgb(0xE8EEF5).into(),
            fg_primary: rgb(0x18181B).into(),
            fg_secondary: rgb(0x52525B).into(),
            fg_muted: rgb(0x8E8E93).into(),
            border_subtle: rgba(0x0F172A0A).into(),
            border_default: rgba(0x0F172A14).into(),
            accent: rgb(0x0169CC).into(),
            accent_fill: rgb(0x0169CC).into(),
            accent_border: rgba(0x0169CC55).into(),
            on_accent: rgb(0xFFFFFF).into(),
            recording: rgb(0xDC2626).into(),
            success: rgb(0x15803D).into(),
            warning: rgb(0xB45309).into(),
            danger: rgb(0xB91C1C).into(),
        }
    }
}

pub mod typo {
    pub const PAGE_TITLE: f32 = 20.0;
    pub const HERO_VALUE: f32 = 20.0;
    pub const SECTION_TITLE: f32 = 14.0;
    pub const BODY: f32 = 13.5;
    pub const UI: f32 = 13.0;
    pub const META: f32 = 12.0;
    pub const CAPTION: f32 = 11.0;
    pub const BADGE: f32 = 10.0;
}
