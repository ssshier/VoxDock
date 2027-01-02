use crate::app_shell::WorkbenchShell;
use crate::components::{
    render_active_indicator, render_lucide_icon, render_native_switch, render_secondary_button,
    render_status_pill,
};
use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use gpui_kit::{Context, FontWeight, SharedString, div, prelude::*, px};
use vox_core::{ModelKind, ModelSpec};
use vox_i18n::I18n;
use vox_models::manifest::ModelManifest;

/// Minimal local model catalog: TinyASR language packs + Local LLM correction.
pub fn render_models_card(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let manifest = ModelManifest::bundled().ok();
    let mut container = div().w_full().min_w_0().flex().flex_col().gap(px(14.0));

    if let Some(m) = manifest {
        let groups: [(ModelKind, &str, &str, &str); 2] = [
            (
                ModelKind::Asr,
                "models-section-asr",
                "models-section-asr-hint",
                "icons/mic.svg",
            ),
            (
                ModelKind::Llm,
                "models-section-llm",
                "models-section-llm-hint",
                "icons/sparkles.svg",
            ),
        ];

        for (kind, title_key, hint_key, icon_path) in groups {
            let specs: Vec<ModelSpec> = m.by_kind(kind).into_iter().cloned().collect();
            if specs.is_empty() {
                continue;
            }
            container = container.child(render_model_group_card(
                kind,
                title_key,
                hint_key,
                icon_path,
                &specs,
                state,
                i18n,
                palette,
                cx,
            ));
        }
    }

    container
}

#[allow(clippy::too_many_arguments)]
fn render_model_group_card(
    kind: ModelKind,
    title_key: &str,
    hint_key: &str,
    icon_path: &'static str,
    specs: &[ModelSpec],
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let llm_enabled = state.settings.polish.enabled;
    let feature_enabled = match kind {
        ModelKind::Llm => llm_enabled,
        ModelKind::Asr => true,
    };

    let running_id = match kind {
        ModelKind::Asr => state
            .asr_model_status
            .as_ref()
            .filter(|s| s.loaded)
            .map(|s| s.model_id.as_str()),
        ModelKind::Llm => llm_enabled
            .then(|| {
                state
                    .llm_model_status
                    .as_ref()
                    .filter(|s| s.loaded)
                    .map(|s| s.model_id.as_str())
            })
            .flatten(),
    };

    let mut header_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(render_lucide_icon(
                    icon_path,
                    16.0,
                    if feature_enabled {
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
                        .child(i18n.t(title_key)),
                ),
        );

    if kind == ModelKind::Llm {
        let switch_label = if llm_enabled {
            i18n.t("polish-state-on")
        } else {
            i18n.t("polish-state-off")
        };
        header_row = header_row.child(render_native_switch(
            "btn-models-toggle-polish",
            llm_enabled,
            Some(switch_label),
            palette,
            cx.listener(|this, _, _, cx| this.on_toggle_polish_enabled(cx)),
        ));
    }

    let mut card = div()
        .w_full()
        .min_w_0()
        .p(px(20.0))
        .rounded(px(18.0))
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border_subtle)
        .shadow_sm()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(header_row)
        .child(
            div()
                .text_size(px(typo::META))
                .text_color(palette.fg_secondary)
                .child(if !feature_enabled {
                    i18n.t("polish-off-hint")
                } else {
                    i18n.t(hint_key)
                }),
        );

    for spec in specs {
        let is_active = match kind {
            ModelKind::Asr => spec.id == state.settings.active_asr_model,
            ModelKind::Llm => llm_enabled && spec.id == state.settings.active_llm_model,
        };
        let is_running = running_id == Some(spec.id.as_str());
        let model_dir = vox_engine::paths::default_model_dir(&state.data_dir, &spec.id);
        let is_installed = vox_engine::paths::is_model_installed(&model_dir, spec.kind)
            || (kind == ModelKind::Asr
                && is_active
                && state
                    .weights_inspection
                    .as_ref()
                    .is_some_and(|w| w.is_ready()))
            || (kind == ModelKind::Llm
                && spec.id == state.settings.active_llm_model
                && state.llm_inspection.as_ref().is_some_and(|w| w.is_ready()));
        let dl_progress = state.download_progress(&spec.id);
        let precision_label = spec.precision_slug().to_ascii_uppercase();
        let meta = if let Some(dp) = dl_progress {
            if dp.file_name.is_empty() {
                format!("{} · {:.0}%", i18n.t("settings-model-downloading"), dp.ratio * 100.0)
            } else {
                format!(
                    "{} {} · {:.0}%",
                    i18n.t("settings-model-downloading"),
                    dp.file_name,
                    dp.ratio * 100.0
                )
            }
        } else if is_installed || kind == ModelKind::Llm {
            format!(
                "{} · {} MB · {}: {}",
                precision_label,
                spec.disk_size_mb,
                i18n.t("models-dir-prefix"),
                model_dir.display()
            )
        } else {
            format!("{} · {} MB", precision_label, spec.disk_size_mb)
        };
        let model_id = spec.id.clone();
        let dl_model_id = spec.id.clone();
        let row_btn_id = SharedString::from(format!("select-model-{}", spec.id));
        let dl_btn_id = SharedString::from(format!("download-model-{}", spec.id));

        let right_action = if !is_installed && spec.hf_repo.is_some() {
            let dl_label = if dl_progress.is_some() {
                i18n.t("settings-model-downloading")
            } else {
                i18n.t("settings-model-download")
            };
            let dl_btn = render_secondary_button(
                dl_btn_id,
                dl_label,
                Some("icons/download.svg"),
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.on_download_model(&dl_model_id, cx);
                }),
            );
            if is_active {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(render_active_indicator(
                        i18n.t("settings-model-active"),
                        palette,
                    ))
                    .child(dl_btn)
                    .into_any_element()
            } else {
                dl_btn.into_any_element()
            }
        } else if is_active {
            render_active_indicator(i18n.t("settings-model-active"), palette).into_any_element()
        } else {
            render_secondary_button(
                row_btn_id,
                i18n.t("settings-model-select"),
                None,
                palette,
                cx.listener(move |this, _, _, cx| match kind {
                    ModelKind::Asr => this.on_select_asr_model(&model_id, cx),
                    ModelKind::Llm => {
                        if !this.state.settings.polish.enabled {
                            this.state.settings.polish.enabled = true;
                        }
                        this.on_select_llm_model(&model_id, cx);
                    }
                }),
            )
            .into_any_element()
        };

        let mut left_col = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(typo::UI))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.fg_primary)
                            .child(spec.display_name.clone()),
                    )
                    .when(is_installed, |el| {
                        el.child(render_status_pill(
                            i18n.t("settings-model-installed"),
                            palette.success,
                            palette,
                        ))
                    })
                    .when(is_running, |el| {
                        el.child(render_status_pill(
                            i18n.t("models-status-running"),
                            palette.accent,
                            palette,
                        ))
                    }),
            )
            .child(
                div()
                    .text_size(px(typo::CAPTION))
                    .text_color(palette.fg_secondary)
                    .child(meta),
            );

        if let Some(dp) = dl_progress {
            let ratio = dp.ratio.clamp(0.02, 1.0);
            left_col = left_col.child(
                div()
                    .w(px(220.0))
                    .h(px(4.0))
                    .mt(px(2.0))
                    .rounded_full()
                    .bg(palette.control_track)
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(gpui_kit::relative(ratio))
                            .rounded_full()
                            .bg(palette.accent_fill),
                    ),
            );
        }

        card = card.child(
            div()
                .w_full()
                .px(px(14.0))
                .py(px(12.0))
                .rounded(px(12.0))
                .bg(if is_active {
                    palette.bg_active
                } else {
                    palette.bg_canvas
                })
                .border_1()
                .border_color(if is_active {
                    palette.accent_border
                } else {
                    palette.border_subtle
                })
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(left_col)
                .child(div().flex_shrink_0().child(right_action)),
        );
    }

    card
}
