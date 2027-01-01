use crate::components::render_lucide_icon;
use crate::theme::{VoxPalette, typo};
use gpui_kit::{App, ClickEvent, FontWeight, IntoElement, SharedString, Window, div, prelude::*, px};

/// Native macOS / Windows secondary push button: pure surface fill, 1px hairline border,
/// subtle elevation shadow, and compact 8px corner radius so it never looks like a read-only badge.
pub fn render_secondary_button(
    id: impl Into<SharedString>,
    label: impl Into<String>,
    icon_path: Option<&'static str>,
    palette: VoxPalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id.into())
        .h(px(28.0))
        .px(px(11.0))
        .rounded(px(8.0))
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border_default)
        .shadow_sm()
        .flex()
        .items_center()
        .gap(px(5.0))
        .cursor_pointer()
        .hover(|s| s.bg(palette.bg_elevated))
        .text_size(px(typo::CAPTION))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.fg_primary)
        .on_click(on_click)
        .when_some(icon_path, |el, path| {
            el.child(render_lucide_icon(path, 12.5, palette.fg_secondary))
        })
        .child(label.into())
}

/// Non-shouting active selection indicator (soft blue tint + checkmark) to replace
/// overused solid `#007AFF` primary CTAs on already-active rows.
pub fn render_active_indicator(label: impl Into<String>, palette: VoxPalette) -> impl IntoElement {
    div()
        .h(px(28.0))
        .px(px(10.0))
        .rounded(px(8.0))
        .bg(palette.badge_accent_bg)
        .border_1()
        .border_color(palette.accent_border)
        .flex()
        .items_center()
        .gap(px(5.0))
        .text_size(px(typo::CAPTION))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette.accent)
        .child(render_lucide_icon("icons/check.svg", 13.0, palette.accent))
        .child(label.into())
}

/// Native macOS / Windows Switch toggle for boolean settings (AI polish, auto-paste, floating orb).
pub fn render_native_switch(
    id: impl Into<SharedString>,
    checked: bool,
    label: Option<String>,
    palette: VoxPalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let track = div()
        .w(px(34.0))
        .h(px(20.0))
        .p(px(2.0))
        .rounded_full()
        .bg(if checked {
            palette.accent_fill
        } else {
            palette.switch_track_off
        })
        .flex()
        .items_center()
        .when(checked, |el| el.justify_end())
        .child(
            div()
                .w(px(16.0))
                .h(px(16.0))
                .rounded_full()
                .bg(palette.switch_thumb)
                .shadow_sm(),
        );

    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap(px(8.0))
        .cursor_pointer()
        .on_click(on_click)
        .when_some(label, |el, text| {
            el.child(
                div()
                    .text_size(px(typo::META))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if checked {
                        palette.fg_primary
                    } else {
                        palette.fg_secondary
                    })
                    .child(text),
            )
        })
        .child(track)
}
