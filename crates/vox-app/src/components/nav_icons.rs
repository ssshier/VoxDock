use crate::state::NavSection;
use gpui_kit::{Hsla, IntoElement, prelude::*, px, svg};
use vox_core::ThemePreference;

/// Render any bundled Lucide SVG icon from `gpui-kit-assets` (`AllAssets`),
/// matching BlinkIM's Lucide iconography.
pub fn render_lucide_icon(path: &'static str, size_px: f32, color: Hsla) -> impl IntoElement {
    svg().path(path).size(px(size_px)).text_color(color)
}

/// Primary left-rail navigation icon backed by bundled Lucide SVGs.
pub fn render_nav_icon(section: NavSection, color: Hsla) -> impl IntoElement {
    let path = match section {
        NavSection::Dictation => "icons/mic.svg",
        NavSection::Dictionary => "icons/book-open.svg",
        NavSection::Models => "icons/box.svg",
        NavSection::Settings => "icons/settings.svg",
    };
    render_lucide_icon(path, 19.0, color)
}

/// Theme toggle Lucide icon (`sun` in dark mode, `moon` in light mode).
pub fn render_theme_icon(pref: ThemePreference, color: Hsla) -> impl IntoElement {
    let path = match pref {
        ThemePreference::Light => "icons/moon.svg",
        ThemePreference::Dark | ThemePreference::System => "icons/sun.svg",
    };
    render_lucide_icon(path, 16.0, color)
}
