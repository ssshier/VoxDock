mod perm_helper;
mod step_polish;
mod steps_intro;
mod steps_setup;

use crate::app_shell::WorkbenchShell;
use crate::state::{OnboardingStep, WorkbenchState};
use crate::theme::{VoxPalette, typo};
use gpui_kit::{Context, FontWeight, IntoElement, MouseButton, SharedString, div, prelude::*, px};
use vox_i18n::I18n;

/// Native macOS Tahoe floating setup sheet covering Welcome, Drag-to-Add Permissions,
/// Offline Model Download, and Quick Start — skippable at any step.
pub fn render_onboarding_overlay(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let step = state.onboarding_step;
    let body = match step {
        OnboardingStep::Welcome => {
            steps_intro::render_welcome_step(i18n, palette).into_any_element()
        }
        OnboardingStep::Permissions => {
            steps_intro::render_permissions_step(state, i18n, palette, cx).into_any_element()
        }
        OnboardingStep::Models => {
            steps_setup::render_models_step(state, i18n, palette, cx).into_any_element()
        }
        OnboardingStep::Polish => {
            step_polish::render_polish_step(state, i18n, palette, cx).into_any_element()
        }
        OnboardingStep::Ready => {
            steps_setup::render_ready_step(state, i18n, palette, cx).into_any_element()
        }
    };

    let primary_label = match step {
        OnboardingStep::Welcome => i18n.t("onboarding-btn-start"),
        OnboardingStep::Ready => i18n.t("onboarding-btn-finish"),
        _ => i18n.t("onboarding-btn-next"),
    };

    let mut stepper = div().flex().items_center().gap(px(6.0));
    for candidate in OnboardingStep::ALL {
        let active = candidate == step;
        let done = candidate.index() < step.index();
        let pill_id = SharedString::from(format!("onb-step-{}", candidate.index()));
        stepper = stepper.child(
            div()
                .id(pill_id)
                .h(px(26.0))
                .px(px(10.0))
                .rounded_full()
                .flex()
                .items_center()
                .gap(px(5.0))
                .cursor_pointer()
                .bg(if active {
                    palette.bg_active
                } else {
                    palette.control_track
                })
                .border_1()
                .border_color(if active {
                    palette.accent_border
                } else {
                    palette.border_subtle
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.on_onboarding_step(candidate, cx);
                }))
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded_full()
                        .bg(if active {
                            palette.accent
                        } else if done {
                            palette.success
                        } else {
                            palette.fg_muted
                        }),
                )
                .child(
                    div()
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
                        .child(i18n.t(candidate.title_key())),
                ),
        );
    }

    let header = div()
        .w_full()
        .px(px(24.0))
        .pt(px(20.0))
        .pb(px(14.0))
        .border_b_1()
        .border_color(palette.border_subtle)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(stepper)
        .child(
            div()
                .id("btn-onb-skip-top")
                .h(px(28.0))
                .px(px(12.0))
                .rounded_full()
                .flex()
                .items_center()
                .cursor_pointer()
                .bg(palette.control_track)
                .hover(|s| s.bg(palette.bg_hover))
                .text_size(px(typo::CAPTION))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.fg_secondary)
                .on_click(cx.listener(|this, _, _, cx| this.on_skip_onboarding(cx)))
                .child(i18n.t("onboarding-btn-skip")),
        );

    let footer = div()
        .w_full()
        .px(px(24.0))
        .py(px(16.0))
        .border_t_1()
        .border_color(palette.border_subtle)
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .id("btn-onb-skip-footer")
                .h(px(32.0))
                .px(px(12.0))
                .rounded_full()
                .flex()
                .items_center()
                .cursor_pointer()
                .hover(|s| s.bg(palette.bg_hover))
                .text_size(px(typo::UI))
                .text_color(palette.fg_secondary)
                .on_click(cx.listener(|this, _, _, cx| this.on_skip_onboarding(cx)))
                .child(i18n.t("onboarding-btn-skip")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .when(step.prev().is_some(), |el| {
                    el.child(
                        div()
                            .id("btn-onb-prev")
                            .h(px(34.0))
                            .px(px(16.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .bg(palette.control_track)
                            .border_1()
                            .border_color(palette.border_subtle)
                            .hover(|s| s.bg(palette.bg_elevated))
                            .text_size(px(typo::UI))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.fg_primary)
                            .on_click(cx.listener(|this, _, _, cx| this.on_onboarding_prev(cx)))
                            .child(i18n.t("onboarding-btn-prev")),
                    )
                })
                .child(
                    div()
                        .id("btn-onb-next")
                        .h(px(34.0))
                        .px(px(20.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .bg(palette.accent_fill)
                        .text_size(px(typo::UI))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_accent)
                        .on_click(cx.listener(|this, _, _, cx| this.on_onboarding_next(cx)))
                        .child(primary_label),
                ),
        );

    div()
        .id("onboarding-backdrop")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_scroll(|_, _, cx| cx.stop_propagation())
        .bg(palette.backdrop)
        .flex()
        .items_center()
        .justify_center()
        .p(px(28.0))
        .child(
            div()
                .w(px(680.0))
                .max_w_full()
                .max_h_full()
                .rounded(px(22.0))
                .bg(palette.bg_surface)
                .border_1()
                .border_color(palette.glass_border)
                .shadow_lg()
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(header)
                .child(
                    div()
                        .id("onboarding-body-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .px(px(28.0))
                        .py(px(22.0))
                        .child(body),
                )
                .child(footer),
        )
}
