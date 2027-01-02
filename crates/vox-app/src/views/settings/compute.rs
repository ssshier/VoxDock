use crate::app_shell::WorkbenchShell;
use crate::components::{render_secondary_button, render_status_pill};
use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use gpui_kit::{Context, FontWeight, SharedString, div, prelude::*, px};
use vox_core::ComputeBackend;
use vox_engine::ModelLoadStatus;
use vox_i18n::I18n;

pub fn render_compute_card(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let env = &state.compute_env;

    let (gpu_label, gpu_badge, gpu_color) = if cfg!(target_os = "macos") {
        if env.metal_available {
            (
                i18n.t("settings-compute-metal-label"),
                i18n.t("settings-compute-ready"),
                palette.success,
            )
        } else {
            (
                i18n.t("settings-compute-metal-label"),
                i18n.t("settings-compute-unavailable"),
                palette.fg_muted,
            )
        }
    } else if env.cuda_driver_detected || env.cuda_path_effective.is_some() {
        (
            i18n.t("settings-compute-cuda-driver-label"),
            i18n.t("settings-compute-detected"),
            palette.success,
        )
    } else {
        (
            i18n.t("settings-compute-cuda-driver-label"),
            i18n.t("settings-compute-not-detected"),
            palette.fg_muted,
        )
    };

    let device_detail = if !env.llama_devices.is_empty() {
        env.llama_devices.join(" · ")
    } else if env.metal_available {
        format!("Apple Metal ({} CPU cores)", state.hardware.cpu_cores)
    } else {
        i18n.t("settings-compute-no-gpu-device")
    };

    let (asr_badge, asr_color) = format_runtime_pill(
        state.asr_model_status.as_ref(),
        state.is_loading_asr,
        i18n,
        palette,
    );
    let (llm_badge, llm_color) =
        format_runtime_pill(state.llm_model_status.as_ref(), false, i18n, palette);

    let gpu_choice = if cfg!(target_os = "macos") {
        (Some(ComputeBackend::Metal), "Metal".to_string())
    } else {
        (Some(ComputeBackend::Cuda), "CUDA".to_string())
    };
    let mode_options = [
        ("auto", None, i18n.t("settings-compute-mode-auto")),
        ("gpu", gpu_choice.0, gpu_choice.1),
        (
            "cpu",
            Some(ComputeBackend::Cpu),
            i18n.t("settings-compute-mode-cpu"),
        ),
    ];

    let mut mode_segmented = div()
        .flex_shrink_0()
        .p(px(3.0))
        .rounded(px(10.0))
        .bg(palette.control_track)
        .border_1()
        .border_color(palette.border_subtle)
        .flex()
        .items_center()
        .gap(px(2.0));
    for (id, target_backend, label) in mode_options {
        let active = state.settings.preferred_backend == target_backend;
        mode_segmented = mode_segmented.child(
            div()
                .id(SharedString::from(format!("btn-compute-mode-{id}")))
                .h(px(26.0))
                .px(px(12.0))
                .rounded(px(7.0))
                .flex()
                .items_center()
                .cursor_pointer()
                .bg(if active {
                    palette.bg_surface
                } else {
                    palette.control_track
                })
                .when(active, |el| el.shadow_sm())
                .text_size(px(typo::CAPTION))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if active {
                    palette.fg_primary
                } else {
                    palette.fg_secondary
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.on_set_preferred_backend(target_backend, cx);
                }))
                .child(label),
        );
    }

    let llama_row = render_path_config_row(
        "llama-server",
        i18n.t("settings-compute-llama-label"),
        env.llama_server_effective
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        env.llama_server_is_manual,
        state.settings.llama_server_path.is_some(),
        i18n.t("settings-compute-path-not-found"),
        i18n,
        palette,
        cx.listener(|this, _, _, cx| this.on_paste_llama_server_path(cx)),
        cx.listener(|this, _, _, cx| this.on_clear_llama_server_path(cx)),
    );

    let cuda_row = (!cfg!(target_os = "macos")).then(|| {
        render_path_config_row(
            "cuda-path",
            i18n.t("settings-compute-cuda-path-label"),
            env.cuda_path_effective
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            env.cuda_path_is_manual,
            state.settings.cuda_path.is_some(),
            i18n.t("settings-compute-path-not-found"),
            i18n,
            palette,
            cx.listener(|this, _, _, cx| this.on_paste_cuda_path(cx)),
            cx.listener(|this, _, _, cx| this.on_clear_cuda_path(cx)),
        )
    });

    div()
        .w_full()
        .rounded(px(18.0))
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border_subtle)
        .shadow_sm()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .px(px(20.0))
                .py(px(14.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(typo::SECTION_TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_primary)
                        .child(i18n.t("settings-compute-title")),
                )
                .child(render_secondary_button(
                    "btn-recheck-compute",
                    i18n.t("settings-compute-recheck"),
                    None,
                    palette,
                    cx.listener(|this, _, _, cx| this.on_recheck_compute_env(cx)),
                )),
        )
        .child(
            div()
                .w_full()
                .px(px(20.0))
                .py(px(12.0))
                .border_t_1()
                .border_color(palette.border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(typo::UI))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.fg_primary)
                                .child(gpu_label),
                        )
                        .child(
                            div()
                                .text_size(px(typo::CAPTION))
                                .text_color(palette.fg_secondary)
                                .child(device_detail),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .child(render_status_pill(gpu_badge, gpu_color, palette)),
                ),
        )
        .child(render_runtime_row(
            i18n.t("settings-compute-asr-runtime"),
            asr_badge,
            asr_color,
            palette,
        ))
        .child(render_runtime_row(
            i18n.t("settings-compute-llm-runtime"),
            llm_badge,
            llm_color,
            palette,
        ))
        .child(
            div()
                .w_full()
                .px(px(20.0))
                .py(px(12.0))
                .border_t_1()
                .border_color(palette.border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(typo::UI))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.fg_primary)
                        .child(i18n.t("settings-compute-mode-label")),
                )
                .child(mode_segmented),
        )
        .child(llama_row)
        .when_some(cuda_row, |el, row| el.child(row))
}

fn format_runtime_pill(
    status: Option<&ModelLoadStatus>,
    is_loading: bool,
    i18n: &I18n,
    palette: VoxPalette,
) -> (String, gpui_kit::Hsla) {
    if is_loading {
        return (i18n.t("status-model-loading"), palette.warning);
    }
    let Some(st) = status else {
        return (i18n.t("settings-compute-not-loaded"), palette.fg_muted);
    };
    if !st.loaded {
        return (i18n.t("status-model-unloaded"), palette.warning);
    }
    let label = st
        .runtime_label
        .clone()
        .unwrap_or_else(|| format!("{:?}", st.backend));
    let color = match st.backend {
        ComputeBackend::Metal | ComputeBackend::Cuda | ComputeBackend::Vulkan => palette.success,
        ComputeBackend::Cpu if label.contains("Fallback") => palette.warning,
        ComputeBackend::Cpu => palette.fg_secondary,
    };
    (label, color)
}

fn render_runtime_row(
    label: String,
    badge: String,
    color: gpui_kit::Hsla,
    palette: VoxPalette,
) -> impl IntoElement {
    div()
        .w_full()
        .px(px(20.0))
        .py(px(11.0))
        .border_t_1()
        .border_color(palette.border_subtle)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .text_size(px(typo::UI))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.fg_primary)
                .child(label),
        )
        .child(
            div()
                .flex_shrink_0()
                .child(render_status_pill(badge, color, palette)),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_path_config_row(
    id: &str,
    label: String,
    effective_path: Option<String>,
    is_manual: bool,
    has_manual_setting: bool,
    empty_hint: String,
    i18n: &I18n,
    palette: VoxPalette,
    on_paste: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    on_reset: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    let (source_label, source_color) = if is_manual {
        (i18n.t("settings-compute-source-manual"), palette.accent)
    } else if effective_path.is_some() {
        (i18n.t("settings-compute-source-auto"), palette.success)
    } else {
        (i18n.t("settings-compute-source-missing"), palette.fg_muted)
    };
    let path_text = effective_path.unwrap_or(empty_hint);

    div()
        .w_full()
        .px(px(20.0))
        .py(px(12.0))
        .border_t_1()
        .border_color(palette.border_subtle)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(typo::UI))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.fg_primary)
                                .child(label),
                        )
                        .child(render_status_pill(source_label, source_color, palette)),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .truncate()
                        .text_size(px(typo::CAPTION))
                        .text_color(palette.fg_secondary)
                        .child(path_text),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(render_secondary_button(
                    SharedString::from(format!("btn-paste-{id}")),
                    i18n.t("settings-compute-btn-paste"),
                    None,
                    palette,
                    on_paste,
                ))
                .when(has_manual_setting, |el| {
                    el.child(render_secondary_button(
                        SharedString::from(format!("btn-reset-{id}")),
                        i18n.t("settings-compute-btn-reset"),
                        None,
                        palette,
                        on_reset,
                    ))
                }),
        )
}
