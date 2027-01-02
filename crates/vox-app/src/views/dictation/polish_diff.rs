use crate::app_shell::WorkbenchShell;
use crate::components::{render_lucide_icon, render_secondary_button, render_status_pill};
use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use crate::views::dictation::stats::{short_asr_name, short_llm_name};
use gpui_kit::{Context, FontWeight, div, prelude::*, px};
use vox_i18n::I18n;

pub fn render_polish_diff_card(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> Option<impl IntoElement> {
    let latest = state.latest_text.as_ref()?;
    let copy_text = latest.clone();
    let badge = if let Some(ref p) = state.last_polish {
        format!("{} · {} ms", short_llm_name(&p.model_id), p.elapsed_ms)
    } else {
        state
            .last_elapsed_ms
            .map(|ms| format!("{ms} ms"))
            .unwrap_or_else(|| short_asr_name(&state.settings.active_asr_model))
    };

    let mut header_left = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(typo::CAPTION))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.fg_secondary)
                .child(if state.last_polish.is_some() {
                    i18n.t("polish-after-label")
                } else {
                    i18n.t("polish-raw-output-label")
                }),
        )
        .child(render_status_pill(badge, palette.accent, palette));

    if let Some(ref p) = state.last_polish {
        let changed = p.raw_text.trim() != p.polished_text.trim();
        let (diff_label, diff_color) = if changed {
            (i18n.t("polish-status-edited"), palette.success)
        } else {
            (i18n.t("polish-status-unchanged"), palette.fg_muted)
        };
        header_left = header_left.child(render_status_pill(diff_label, diff_color, palette));
    }

    let body = if let Some(ref p) = state.last_polish {
        let before_box = render_diff_pane(
            "btn-copy-raw",
            "icons/mic.svg",
            format!(
                "{} · {}",
                i18n.t("polish-before-tag"),
                i18n.t("polish-raw-label")
            ),
            p.raw_text.clone(),
            i18n.t("dictation-btn-copy"),
            false,
            palette,
            cx,
        );
        let after_box = render_diff_pane(
            "btn-copy-latest",
            "icons/sparkles.svg",
            i18n.t("polish-after-tag"),
            p.polished_text.clone(),
            i18n.t("dictation-btn-copy"),
            true,
            palette,
            cx,
        );
        let arrow_divider = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded_full()
                    .bg(palette.control_track)
                    .border_1()
                    .border_color(palette.border_subtle)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(render_lucide_icon(
                        "icons/arrow-right.svg",
                        12.0,
                        palette.fg_muted,
                    )),
            );

        div()
            .w_full()
            .min_w_0()
            .flex()
            .items_stretch()
            .gap(px(10.0))
            .child(before_box)
            .child(arrow_divider)
            .child(after_box)
            .into_any_element()
    } else {
        div()
            .p(px(12.0))
            .rounded(px(12.0))
            .bg(palette.bg_canvas)
            .border_1()
            .border_color(palette.border_subtle)
            .text_size(px(typo::BODY))
            .text_color(palette.fg_primary)
            .child(latest.clone())
            .into_any_element()
    };

    let mut header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(header_left);
    if state.last_polish.is_none() {
        header = header.child(render_secondary_button(
            "btn-copy-latest",
            i18n.t("dictation-btn-copy"),
            None,
            palette,
            cx.listener(move |this, _, _, _| {
                this.on_copy_text(&copy_text);
            }),
        ));
    }

    Some(
        div()
            .p(px(18.0))
            .rounded(px(18.0))
            .bg(palette.bg_surface)
            .border_1()
            .border_color(palette.border_subtle)
            .shadow_sm()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(header)
            .child(body),
    )
}

#[allow(clippy::too_many_arguments)]
fn render_diff_pane(
    copy_id: &'static str,
    icon_path: &'static str,
    label: String,
    text: String,
    copy_label: String,
    highlighted: bool,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement + use<> {
    let copy_text = text.clone();
    div()
        .flex_1()
        .min_w_0()
        .p(px(12.0))
        .rounded(px(12.0))
        .bg(if highlighted {
            palette.bg_active
        } else {
            palette.bg_canvas
        })
        .border_1()
        .border_color(if highlighted {
            palette.accent_border
        } else {
            palette.border_subtle
        })
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(render_lucide_icon(
                            icon_path,
                            12.0,
                            if highlighted {
                                palette.accent
                            } else {
                                palette.fg_muted
                            },
                        ))
                        .child(
                            div()
                                .text_size(px(typo::CAPTION))
                                .font_weight(if highlighted {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if highlighted {
                                    palette.accent
                                } else {
                                    palette.fg_muted
                                })
                                .child(label),
                        ),
                )
                .child(
                    div()
                        .id(copy_id)
                        .h(px(22.0))
                        .px(px(8.0))
                        .rounded(px(6.0))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .bg(if highlighted {
                            palette.badge_accent_bg
                        } else {
                            palette.bg_surface
                        })
                        .border_1()
                        .border_color(if highlighted {
                            palette.accent_border
                        } else {
                            palette.border_subtle
                        })
                        .hover(|s| {
                            s.bg(if highlighted {
                                palette.bg_active
                            } else {
                                palette.bg_elevated
                            })
                        })
                        .text_size(px(typo::CAPTION))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if highlighted {
                            palette.accent
                        } else {
                            palette.fg_secondary
                        })
                        .on_click(cx.listener(move |this, _, _, _| {
                            this.on_copy_text(&copy_text);
                        }))
                        .child(copy_label),
                ),
        )
        .child(
            div()
                .text_size(px(typo::BODY))
                .font_weight(if highlighted {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if highlighted {
                    palette.fg_primary
                } else {
                    palette.fg_secondary
                })
                .child(text),
        )
}
