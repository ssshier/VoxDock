use crate::theme::VoxPalette;
use gpui_kit::{IntoElement, div, prelude::*, px, svg};

/// Crisp 24px VoxDock brand mark matching the white squircle + bold 6-bar waveform icon.
pub fn render_brand_mark(palette: VoxPalette) -> impl IntoElement {
    div()
        .w(px(24.0))
        .h(px(24.0))
        .rounded(px(7.0))
        .bg(palette.bg_surface)
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path("voxdock/mark.svg")
                .size(px(18.0))
                .text_color(palette.accent),
        )
}
