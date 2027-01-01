use crate::app_shell::WorkbenchShell;
use crate::components::render_status_pill;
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
                    .or(Some(state.settings.active_llm_model.as_str()))
            })
            .flatten(),
    };

    let (status_text, status_color) = if !feature_enabled {
        (i18n.t("polish-off-short"), palette.fg_muted)
    } else if kind == ModelKind::Asr && state.is_loading_asr {
        (i18n.t("status-model-loading"), palette.accent)
    } else if let Some(id) = running_id {
        (
            format!("{} · {id}", i18n.t("models-status-running")),
            palette.success,
        )
    } else {
        (i18n.t("models-status-standby"), palette.fg_muted)
    };

    let mut header_right = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .child(render_status_pill(status_text, status_color, palette));

    if kind == ModelKind::Llm {
        header_right = header_right.child(render_feature_toggle_pill(
            "btn-models-toggle-polish",
            llm_enabled,
            if llm_enabled {
                i18n.t("polish-state-on")
            } else {
                i18n.t("polish-state-off")
            },
            palette,
            cx.listener(|this, _, _, cx| this.on_toggle_polish_enabled(cx)),
        ));
    }

    let mut card = div()
        .w_full()
        .min_w_0()
        .p(px(18.0))
        .rounded(px(12.0))
        .bg(palette.bg_surface)
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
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
                        .child(crate::components::render_lucide_icon(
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
                )
                .child(header_right),
        )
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
        let dl_progress = state
            .active_download
            .as_ref()
            .filter(|d| d.model_id == spec.id);
        let meta = if let Some(dp) = dl_progress {
            format!(
                "{} {} · {:.0}%",
                i18n.t("settings-model-downloading"),
                dp.file_name,
                dp.ratio * 100.0
            )
        } else if is_installed || kind == ModelKind::Llm {
            format!(
                "{:?} · {} MB · {}: {}",
                spec.quantization,
                spec.disk_size_mb,
                i18n.t("models-dir-prefix"),
                model_dir.display()
            )
        } else {
            format!("{:?} · {} MB", spec.quantization, spec.disk_size_mb)
        };
        let model_id = spec.id.clone();
        let dl_model_id = spec.id.clone();
        let row_btn_id = SharedString::from(format!("select-model-{}", spec.id));
        let dl_btn_id = SharedString::from(format!("download-model-{}", spec.id));
        let row_btn_label = if is_active {
            i18n.t("settings-model-active")
        } else {
            i18n.t("settings-model-select")
        };

        card = card.child(
            div()
                .w_full()
                .p(px(12.0))
                .rounded(px(10.0))
                .bg(if is_active {
                    palette.bg_active
                } else {
                    palette.bg_canvas
                })
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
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
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .when(!is_installed && spec.hf_repo.is_some(), |el| {
                            el.child(
                                div()
                                    .id(dl_btn_id)
                                    .h(px(28.0))
                                    .px(px(12.0))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .bg(palette.control_track)
                                    .hover(|s| s.bg(palette.bg_elevated))
                                    .text_size(px(typo::CAPTION))
                                    .text_color(palette.fg_primary)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.on_download_model(&dl_model_id, cx);
                                    }))
                                    .child(if dl_progress.is_some() {
                                        i18n.t("settings-model-downloading")
                                    } else {
                                        i18n.t("settings-model-download")
                                    }),
                            )
                        })
                        .child(
                            div()
                                .id(row_btn_id)
                                .h(px(28.0))
                                .px(px(12.0))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .bg(if is_active {
                                    palette.accent_fill
                                } else {
                                    palette.control_track
                                })
                                .text_size(px(typo::CAPTION))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if is_active {
                                    palette.on_accent
                                } else {
                                    palette.fg_primary
                                })
                                .on_click(cx.listener(move |this, _, _, cx| match kind {
                                    ModelKind::Asr => this.on_select_asr_model(&model_id, cx),
                                    ModelKind::Llm => {
                                        if !this.state.settings.polish.enabled {
                                            this.state.settings.polish.enabled = true;
                                        }
                                        this.on_select_llm_model(&model_id, cx);
                                    }
                                }))
                                .child(row_btn_label),
                        ),
                ),
        );
    }

    card
}

fn render_feature_toggle_pill(
    id: &'static str,
    enabled: bool,
    label: String,
    palette: VoxPalette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .h(px(26.0))
        .px(px(11.0))
        .rounded_full()
        .flex()
        .items_center()
        .cursor_pointer()
        .bg(if enabled {
            palette.accent_fill
        } else {
            palette.control_track
        })
        .text_size(px(typo::CAPTION))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if enabled {
            palette.on_accent
        } else {
            palette.fg_primary
        })
        .on_click(on_click)
        .child(label)
}
