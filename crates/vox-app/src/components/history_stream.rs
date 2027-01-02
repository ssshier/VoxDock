use crate::app_shell::WorkbenchShell;
use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use chrono::Local;
use gpui_kit::{Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use vox_i18n::I18n;

pub struct HistoryStreamConfig {
    pub title: String,
    pub id_prefix: &'static str,
    pub limit: usize,
    pub allow_delete: bool,
}

/// Clean, content-first vertical speech history stream shared between
/// Dictation ("听写历史") and Voices ("最近语音记录").
pub fn render_history_stream(
    cfg: HistoryStreamConfig,
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let HistoryStreamConfig {
        title,
        id_prefix,
        limit,
        allow_delete,
    } = cfg;
    let total = state.history.len();
    let header = div()
        .h(px(28.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(typo::META))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.fg_secondary)
                .child(title),
        )
        .when(total > 0, |el| {
            el.child(
                div()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded_full()
                    .bg(palette.bg_surface)
                    .text_size(px(typo::CAPTION))
                    .text_color(palette.fg_muted)
                    .child(format!("{total}")),
            )
        });

    let mut col = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(header);

    if state.history.is_empty() {
        return col.child(
            div()
                .w_full()
                .py(px(36.0))
                .px(px(20.0))
                .rounded(px(18.0))
                .bg(palette.bg_surface)
                .border_1()
                .border_color(palette.border_subtle)
                .shadow_sm()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .w(px(44.0))
                        .h(px(44.0))
                        .rounded(px(14.0))
                        .bg(palette.bg_active)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            gpui_kit::svg()
                                .path("voxdock/mark.svg")
                                .size(px(24.0))
                                .text_color(palette.accent),
                        ),
                )
                .child(
                    div()
                        .text_size(px(typo::META))
                        .text_color(palette.fg_secondary)
                        .child(i18n.t("dictation-empty-history")),
                ),
        );
    }

    for rec in state.history.iter().take(limit) {
        let copy_val = rec.text.clone();
        let delete_id = rec.id.clone();
        let copy_btn_id = SharedString::from(format!("{id_prefix}-copy-{}", rec.id));
        let del_btn_id = SharedString::from(format!("{id_prefix}-del-{}", rec.id));
        let dur_s = (rec.duration_ms as f32 / 1000.0).max(0.1);
        let time_label = rec.created_at.with_timezone(&Local).format("%H:%M").to_string();

        let mut actions = div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .child(
                div()
                    .id(copy_btn_id)
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(palette.bg_canvas))
                    .text_size(px(typo::CAPTION))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.accent)
                    .on_click(cx.listener(move |this, _, _, _| {
                        this.on_copy_text(&copy_val);
                    }))
                    .child(i18n.t("dictation-btn-copy")),
            );

        if allow_delete {
            actions = actions.child(
                div()
                    .id(del_btn_id)
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(palette.bg_canvas).text_color(palette.danger))
                    .text_size(px(typo::CAPTION))
                    .text_color(palette.fg_muted)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.on_delete_history(&delete_id, cx);
                    }))
                    .child(i18n.t("dictation-btn-delete")),
            );
        }

        let meta_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .min_w_0()
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded_full()
                            .bg(palette.bg_canvas)
                            .text_size(px(11.0))
                            .text_color(palette.fg_secondary)
                            .child(crate::views::dictation::stats::short_asr_name(&rec.model_id)),
                    )
                    .child(
                        div()
                            .text_size(px(typo::CAPTION))
                            .text_color(palette.fg_muted)
                            .child(format!("{dur_s:.1}s · {time_label}")),
                    ),
            )
            .child(actions);

        col = col.child(
            div()
                .w_full()
                .px(px(16.0))
                .py(px(14.0))
                .rounded(px(16.0))
                .bg(palette.bg_surface)
                .border_1()
                .border_color(palette.border_subtle)
                .shadow_sm()
                .hover(|s| s.bg(palette.bg_elevated))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .w_full()
                        .text_size(px(typo::UI))
                        .line_height(px(21.0))
                        .text_color(palette.fg_primary)
                        .child(rec.text.clone()),
                )
                .child(meta_row),
        );
    }

    col
}
