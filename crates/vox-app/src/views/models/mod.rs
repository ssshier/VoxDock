pub mod model_hub;

use crate::app_shell::WorkbenchShell;
use crate::components::{render_lucide_icon, render_status_pill};
use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use gpui_kit::{Context, FontWeight, IntoElement, div, prelude::*, px};
use vox_i18n::I18n;

/// Single-column Model Hub: TinyASR speech packs + minimal Local LLM correction.
pub fn render_models_view(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let mut page = div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(render_runtime_strip(state, i18n, palette, cx));

    if let Some(ref err) = state.last_error {
        page = page.child(
            div()
                .w_full()
                .p(px(14.0))
                .rounded(px(12.0))
                .bg(palette.bg_surface)
                .border_1()
                .border_color(palette.danger)
                .text_size(px(typo::META))
                .text_color(palette.recording)
                .child(err.clone()),
        );
    }

    page.child(model_hub::render_models_card(state, i18n, palette, cx))
}

fn render_runtime_strip(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let asr_loaded = state.asr_model_status.as_ref().is_some_and(|s| s.loaded);
    let llm_enabled = state.settings.polish.enabled;

    let asr_dot = if state.is_loading_asr {
        palette.accent
    } else if asr_loaded {
        palette.success
    } else {
        palette.fg_muted
    };

    let asr_label = format!(
        "ASR · {} · {}",
        crate::views::dictation::stats::short_asr_name(&state.settings.active_asr_model),
        if state.is_loading_asr {
            i18n.t("status-model-loading")
        } else if asr_loaded {
            i18n.t("models-status-running")
        } else {
            i18n.t("models-status-standby")
        }
    );
    let llm_label = if llm_enabled {
        format!(
            "AI · {}",
            crate::views::dictation::stats::short_llm_name(&state.settings.active_llm_model)
        )
    } else {
        i18n.t("polish-state-off")
    };

    div()
        .w_full()
        .px(px(18.0))
        .py(px(14.0))
        .rounded(px(16.0))
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border_subtle)
        .shadow_sm()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(typo::META))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_primary)
                        .child(i18n.t("models-dual-runtime-title")),
                )
                .child(render_status_pill(asr_label, asr_dot, palette))
                .child(render_status_pill(
                    llm_label,
                    if llm_enabled {
                        palette.accent
                    } else {
                        palette.fg_muted
                    },
                    palette,
                )),
        )
        .child(
            div()
                .id("btn-reload-active-asr")
                .h(px(30.0))
                .px(px(14.0))
                .rounded(px(8.0))
                .shadow_sm()
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .bg(palette.accent_fill)
                .text_size(px(typo::CAPTION))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.on_accent)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.on_reload_active_asr(cx);
                }))
                .child(render_lucide_icon("icons/zap.svg", 13.0, palette.on_accent))
                .child(i18n.t("models-btn-preload-both")),
        )
}
