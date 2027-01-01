use crate::theme::VoxPalette;
use gpui_kit::{IntoElement, WindowControlArea, div, prelude::*, px};

/// Windows 11 / Linux native top-right caption buttons (`—`, `☐`/`❐`, `✕`),
/// flush to the top-right edge with `WindowControlArea` hit-testing for Snap Layouts.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn render_windows_caption_controls(is_maximized: bool, palette: VoxPalette) -> impl IntoElement {
    let max_glyph = if is_maximized {
        div()
            .relative()
            .w(px(10.0))
            .h(px(10.0))
            .child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .right(px(0.0))
                    .w(px(8.0))
                    .h(px(8.0))
                    .border_1()
                    .border_color(palette.fg_primary)
                    .rounded(px(1.5)),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(0.0))
                    .left(px(0.0))
                    .w(px(8.0))
                    .h(px(8.0))
                    .bg(palette.bg_canvas)
                    .border_1()
                    .border_color(palette.fg_primary)
                    .rounded(px(1.5)),
            )
    } else {
        div()
            .w(px(9.5))
            .h(px(9.5))
            .border_1()
            .border_color(palette.fg_primary)
            .rounded(px(1.5))
    };

    div()
        .h_full()
        .flex()
        .items_center()
        .child(
            div()
                .id("win-ctrl-min")
                .w(px(46.0))
                .h_full()
                .window_control_area(WindowControlArea::Min)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(palette.bg_hover))
                .on_click(|_, window, _| window.minimize_window())
                .child(div().w(px(10.0)).h(px(1.5)).bg(palette.fg_primary)),
        )
        .child(
            div()
                .id("win-ctrl-max")
                .w(px(46.0))
                .h_full()
                .window_control_area(WindowControlArea::Max)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(palette.bg_hover))
                .on_click(|_, window, _| window.zoom_window())
                .child(max_glyph),
        )
        .child(
            div()
                .id("win-ctrl-close")
                .w(px(46.0))
                .h_full()
                .window_control_area(WindowControlArea::Close)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(palette.fg_primary)
                .hover(|s| s.bg(palette.win_close_hover).text_color(palette.on_accent))
                .on_click(|_, window, cx| {
                    window.dispatch_action(Box::new(crate::HideWindow), cx);
                })
                .child(
                    gpui_kit::svg()
                        .path("icons/x.svg")
                        .size(px(14.0))
                        .text_color(palette.fg_primary),
                ),
        )
}
