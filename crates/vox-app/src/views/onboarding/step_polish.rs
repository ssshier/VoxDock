use super::steps_intro::step_header;
use crate::app_shell::WorkbenchShell;
use crate::components::{render_lucide_icon, render_native_switch, render_status_pill};
use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use gpui_kit::{Context, FontWeight, IntoElement, SharedString, div, prelude::*, px, relative};
use vox_core::ModelKind;
use vox_i18n::I18n;
use vox_models::manifest::ModelManifest;

pub fn render_polish_step(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let enabled = state.settings.polish.enabled;

    let toggle_card = div()
        .w_full()
        .p(px(14.0))
        .rounded(px(14.0))
        .bg(if enabled {
            palette.bg_active
        } else {
            palette.bg_canvas
        })
        .border_1()
        .border_color(if enabled {
            palette.accent_border
        } else {
            palette.border_subtle
        })
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(render_lucide_icon(
                    "icons/sparkles.svg",
                    16.0,
                    if enabled {
                        palette.accent
                    } else {
                        palette.fg_muted
                    },
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(typo::UI))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.fg_primary)
                                .child(i18n.t("onboarding-polish-toggle-label")),
                        )
                        .child(
                            div()
                                .text_size(px(typo::CAPTION))
                                .text_color(palette.fg_secondary)
                                .child(i18n.t("onboarding-polish-toggle-desc")),
                        ),
                ),
        )
        .child(render_native_switch(
            "onb-toggle-polish",
            enabled,
            None,
            palette,
            cx.listener(|this, _, _, cx| this.on_toggle_polish_enabled(cx)),
        ));

    let mut list = div().w_full().flex().flex_col().gap(px(10.0));
    if let Ok(manifest) = ModelManifest::bundled() {
        for spec in manifest.by_kind(ModelKind::Llm) {
            let model_dir = vox_engine::paths::default_model_dir(&state.data_dir, &spec.id);
            let is_installed = vox_engine::paths::is_model_installed(&model_dir, spec.kind)
                || (spec.id == state.settings.active_llm_model
                    && state.llm_inspection.as_ref().is_some_and(|w| w.is_ready()));
            let is_active = enabled && spec.id == state.settings.active_llm_model;
            let dl_progress = state.download_progress(&spec.id);
            let dl_id = spec.id.clone();
            let sel_id = spec.id.clone();

            let mut row = div()
                .w_full()
                .p(px(14.0))
                .rounded(px(14.0))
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
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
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
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_size(px(typo::UI))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.fg_primary)
                                                .child(spec.display_name.clone()),
                                        )
                                        .when(is_installed, |el| {
                                            el.child(render_status_pill(
                                                i18n.t("settings-model-installed"),
                                                palette.success,
                                                palette,
                                            ))
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(typo::CAPTION))
                                        .text_color(palette.fg_secondary)
                                        .child(format!(
                                            "{} · {} MB",
                                            spec.precision_slug().to_ascii_uppercase(),
                                            spec.disk_size_mb
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .when(!is_installed && spec.hf_repo.is_some(), |el| {
                                    el.child(
                                        div()
                                            .id(SharedString::from(format!("onb-dl-{}", spec.id)))
                                            .h(px(28.0))
                                            .px(px(12.0))
                                            .rounded_full()
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .bg(palette.accent_fill)
                                            .text_size(px(typo::CAPTION))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.on_accent)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.on_download_model(&dl_id, cx);
                                            }))
                                            .child(if dl_progress.is_some() {
                                                i18n.t("settings-model-downloading")
                                            } else {
                                                i18n.t("settings-model-download")
                                            }),
                                    )
                                })
                                .when(is_installed, |el| {
                                    el.child(
                                        div()
                                            .id(SharedString::from(format!("onb-sel-{}", spec.id)))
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
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if !this.state.settings.polish.enabled {
                                                    this.state.settings.polish.enabled = true;
                                                }
                                                this.on_select_llm_model(&sel_id, cx);
                                            }))
                                            .child(if is_active {
                                                i18n.t("settings-model-active")
                                            } else {
                                                i18n.t("settings-model-select")
                                            }),
                                    )
                                }),
                        ),
                );

            if let Some(dp) = dl_progress {
                let pct = dp.ratio.clamp(0.0, 1.0) * 100.0;
                row = row.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .w_full()
                                .h(px(6.0))
                                .rounded_full()
                                .bg(palette.control_track)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(dp.ratio.clamp(0.02, 1.0)))
                                        .rounded_full()
                                        .bg(palette.accent_fill),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(typo::CAPTION))
                                .text_color(palette.fg_secondary)
                                .child(if dp.file_name.is_empty() {
                                    format!("{} · {:.0}%", i18n.t("settings-model-downloading"), pct)
                                } else {
                                    format!("{} · {:.0}%", dp.file_name, pct)
                                }),
                        ),
                );
            }

            list = list.child(row);
        }
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(step_header(
            i18n.t("onboarding-polish-title"),
            i18n.t("onboarding-polish-subtitle"),
            palette,
        ))
        .child(toggle_card)
        .child(list)
        .child(
            div()
                .text_size(px(typo::CAPTION))
                .text_color(palette.fg_muted)
                .child(i18n.t("onboarding-polish-skip-hint")),
        )
}
