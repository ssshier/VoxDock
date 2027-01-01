use crate::theme::{VoxPalette, typo};
use gpui_kit::{FontWeight, Hsla, div, prelude::*, px};

/// Stateless L1 status pill primitive (no hardcoded hex values).
pub fn render_status_pill(
    label: impl Into<String>,
    dot_color: Hsla,
    palette: VoxPalette,
) -> impl IntoElement {
    div()
        .h(px(26.0))
        .px(px(10.0))
        .rounded_full()
        .flex()
        .items_center()
        .gap(px(6.0))
        .bg(palette.control_track)
        .child(div().w(px(7.0)).h(px(7.0)).rounded_full().bg(dot_color))
        .child(
            div()
                .text_size(px(typo::CAPTION))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.fg_secondary)
                .child(label.into()),
        )
}
