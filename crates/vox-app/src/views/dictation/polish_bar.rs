use crate::app_shell::WorkbenchShell;
use crate::components::{
    render_lucide_icon, render_native_switch, render_secondary_button, render_status_pill,
};
use crate::state::{NavSection, WorkbenchState};
use crate::theme::{VoxPalette, typo};
use crate::views::dictation::stats::short_llm_name;
use gpui_kit::{Context, FontWeight, SharedString, div, prelude::*, px};
use vox_core::ModelKind;
use vox_i18n::I18n;
use vox_models::manifest::ModelManifest;

const QUICK_LLM_IDS: &[&str] = &["voxdock-polish-qwen3-0.6b", "voxdock-polish-qwen3-1.7b"];

fn llm_precision_label(model_id: &str) -> String {
    ModelManifest::bundled()
        .ok()
        .and_then(|m| m.find(model_id).map(|s| s.precision_slug().to_ascii_uppercase()))
        .unwrap_or_else(|| "Q6_K".to_string())
}

fn is_llm_installed(state: &WorkbenchState, model_id: &str) -> bool {
    let model_dir = vox_engine::paths::default_model_dir(&state.data_dir, model_id);
    vox_engine::paths::is_model_installed(&model_dir, ModelKind::Llm)
        || (model_id == state.settings.active_llm_model
            && state.llm_inspection.as_ref().is_some_and(|w| w.is_ready()))
}

pub fn render_app_polish_card(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let enabled = state.settings.polish.enabled;
    let active_id = state.settings.active_llm_model.as_str();
    let active_installed = is_llm_installed(state, active_id);
    let llm_loaded = state
        .llm_model_status
        .as_ref()
        .filter(|s| s.loaded && s.model_id == active_id);

    let (status_label, status_color) = if !enabled {
        (i18n.t("polish-card-status-off"), palette.fg_muted)
    } else if llm_loaded.is_some() {
        (i18n.t("models-status-running"), palette.accent)
    } else if active_installed {
        (i18n.t("polish-card-status-ready"), palette.success)
    } else {
        (i18n.t("polish-card-status-missing"), palette.warning)
    };

    let master_toggle = render_native_switch(
        "pl-enabled",
        enabled,
        None,
        palette,
        cx.listener(|this, _, _, cx| this.on_toggle_polish_enabled(cx)),
    );

    let mut llm_chips = div().w_full().flex().items_center().gap(px(8.0));
    for &id in QUICK_LLM_IDS {
        let active = active_id == id;
        let installed = is_llm_installed(state, id);
        let owned = id.to_string();
        let chip_id = SharedString::from(format!("quick-llm-{id}"));
        llm_chips = llm_chips.child(
            div()
                .id(chip_id)
                .flex_1()
                .min_w_0()
                .h(px(28.0))
                .px(px(8.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(if active {
                    palette.accent_border
                } else {
                    palette.border_default
                })
                .flex()
                .items_center()
                .justify_center()
                .gap(px(5.0))
                .cursor_pointer()
                .bg(if active {
                    palette.badge_accent_bg
                } else {
                    palette.bg_surface
                })
                .hover(|s| {
                    s.bg(if active {
                        palette.badge_accent_bg
                    } else {
                        palette.bg_elevated
                    })
                })
                .text_size(px(typo::CAPTION))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if active {
                    palette.accent
                } else {
                    palette.fg_secondary
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.on_select_llm_model(&owned, cx);
                }))
                .child(div().w(px(5.5)).h(px(5.5)).rounded_full().bg(if installed {
                    palette.success
                } else {
                    palette.fg_muted
                }))
                .child(short_llm_name(id)),
        );
    }

    let header = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.0))
                .child(render_lucide_icon(
                    "icons/sparkles.svg",
                    15.0,
                    if enabled {
                        palette.accent
                    } else {
                        palette.fg_muted
                    },
                ))
                .child(
                    div()
                        .text_size(px(typo::SECTION_TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_primary)
                        .child(i18n.t("app-stat-polisher")),
                )
                .child(render_status_pill(status_label, status_color, palette)),
        )
        .child(master_toggle);

    let mut card = div()
        .w_full()
        .h_full()
        .min_w_0()
        .p(px(20.0))
        .rounded(px(18.0))
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border_subtle)
        .shadow_sm()
        .flex()
        .flex_col()
        .justify_between()
        .gap(px(12.0))
        .child(header);

    if enabled {
        let mut middle = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(typo::META))
                    .text_color(palette.fg_secondary)
                    .child(i18n.t("polish-card-desc")),
            );

        if active_installed {
            let precision = llm_precision_label(active_id);
            let runtime_note = llm_loaded
                .and_then(|s| s.runtime_label.as_deref())
                .map(|r| format!("{} · {precision} · {r}", short_llm_name(active_id)))
                .unwrap_or_else(|| {
                    format!(
                        "{} · {precision} · {}",
                        short_llm_name(active_id),
                        i18n.t("settings-model-installed")
                    )
                });
            middle = middle.child(
                div()
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(10.0))
                    .bg(palette.bg_canvas)
                    .border_1()
                    .border_color(palette.border_subtle)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(palette.success))
                    .child(
                        div()
                            .text_size(px(typo::CAPTION))
                            .text_color(palette.fg_secondary)
                            .child(runtime_note),
                    ),
            );
        } else {
            middle = middle.child(
                div()
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(10.0))
                    .bg(palette.badge_warning_bg)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(typo::CAPTION))
                            .text_color(palette.fg_primary)
                            .child(i18n.t("polish-card-missing-hint")),
                    )
                    .child(
                        div()
                            .id("polish-card-go-models")
                            .flex_shrink_0()
                            .cursor_pointer()
                            .text_size(px(typo::CAPTION))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.accent)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.select_section(NavSection::Models);
                                cx.notify();
                            }))
                            .child(i18n.t("polish-card-go-models")),
                    ),
            );
        }

        card = card.child(middle).child(llm_chips);
    } else {
        card = card.child(
            div()
                .p(px(12.0))
                .rounded(px(12.0))
                .bg(palette.bg_canvas)
                .border_1()
                .border_color(palette.border_subtle)
                .text_size(px(typo::META))
                .text_color(palette.fg_muted)
                .child(i18n.t("polish-off-hint")),
        );
    }

    card
}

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
            .unwrap_or_else(|| {
                crate::views::dictation::stats::short_asr_name(&state.settings.active_asr_model)
            })
    };
    let raw_diff = state
        .last_polish
        .as_ref()
        .filter(|p| p.raw_text.trim() != p.polished_text.trim())
        .map(|p| p.raw_text.clone());

    let mut card = div()
        .p(px(18.0))
        .rounded(px(18.0))
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border_subtle)
        .shadow_sm()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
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
                        .child(render_status_pill(badge, palette.accent, palette)),
                )
                .child(render_secondary_button(
                    "btn-copy-latest",
                    i18n.t("dictation-btn-copy"),
                    None,
                    palette,
                    cx.listener(move |this, _, _, _| {
                        this.on_copy_text(&copy_text);
                    }),
                )),
        )
        .child(
            div()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(palette.bg_canvas)
                .text_size(px(typo::BODY))
                .text_color(palette.fg_primary)
                .child(latest.clone()),
        );

    if let Some(raw) = raw_diff {
        card = card.child(
            div()
                .text_size(px(typo::CAPTION))
                .text_color(palette.fg_muted)
                .child(format!("{}: {raw}", i18n.t("polish-raw-label"))),
        );
    }

    Some(card)
}
