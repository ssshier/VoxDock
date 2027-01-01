use crate::theme::VoxPalette;
use gpui_kit::{IntoElement, div, img, prelude::*, px, rgb};

/// Crisp 24px VoxDock brand mark matching the white squircle + dual-capsule V app icon.
pub fn render_brand_mark(palette: VoxPalette) -> impl IntoElement {
    div()
        .w(px(24.0))
        .h(px(24.0))
        .rounded(px(7.0))
        .bg(rgb(0xFFFFFF))
        .border_1()
        .border_color(palette.border_subtle)
        .flex()
        .items_center()
        .justify_center()
        .child(img("voxdock/mark-color.png").size(px(18.0)))
}
