use crate::theme::{VoxPalette, typo};
use gpui_kit::{FontWeight, Hsla, div, prelude::*, px};

/// Lightweight read-only semantic status badge.
/// Visually distinct from clickable push buttons: compact 20px height, 6px radius,
/// soft semantic tinted background, and matching semantic text.
pub fn render_status_pill(
    label: impl Into<String>,
    dot_color: Hsla,
    palette: VoxPalette,
) -> impl IntoElement {
    let (bg, fg) = if dot_color == palette.success {
        (palette.badge_success_bg, palette.success)
    } else if dot_color == palette.accent {
        (palette.badge_accent_bg, palette.accent)
    } else if dot_color == palette.warning {
        (palette.badge_warning_bg, palette.warning)
    } else {
        (palette.badge_neutral_bg, palette.fg_secondary)
    };

    div()
        .h(px(20.0))
        .px(px(7.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .gap(px(5.0))
        .bg(bg)
        .child(div().w(px(5.5)).h(px(5.5)).rounded_full().bg(dot_color))
        .child(
            div()
                .text_size(px(typo::CAPTION))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .child(label.into()),
        )
}
