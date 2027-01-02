mod compute;

use crate::app_shell::WorkbenchShell;
use crate::components::{render_native_switch, render_secondary_button, render_status_pill};
use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use compute::render_compute_card;
use gpui_kit::{Context, FontWeight, SharedString, div, prelude::*, px};
use vox_i18n::I18n;
use vox_os::{PermissionState, PermissionTarget};

pub fn render_settings_view(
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
        .gap(px(16.0));

    if let Some(ref err) = state.last_error {
        page = page.child(
            div()
                .w_full()
                .px(px(20.0))
                .py(px(14.0))
                .rounded(px(12.0))
                .bg(palette.bg_surface)
                .border_1()
                .border_color(palette.danger)
                .text_size(px(typo::META))
                .text_color(palette.recording)
                .child(err.clone()),
        );
    }

    page.child(render_compute_card(state, i18n, palette, cx))
        .child(render_permissions_card(state, i18n, palette, cx))
        .child(render_runtime_card(state, i18n, palette, cx))
        .child(render_onboarding_card(i18n, palette, cx))
}

fn render_onboarding_card(
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    div()
        .w_full()
        .px(px(20.0))
        .py(px(16.0))
        .rounded(px(18.0))
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border_subtle)
        .shadow_sm()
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
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(typo::SECTION_TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_primary)
                        .child(i18n.t("settings-onboarding-title")),
                )
                .child(
                    div()
                        .text_size(px(typo::META))
                        .text_color(palette.fg_secondary)
                        .child(i18n.t("settings-onboarding-hint")),
                ),
        )
        .child(
            div().flex_shrink_0().child(render_secondary_button(
                "btn-settings-reopen-onboarding",
                i18n.t("settings-onboarding-reopen"),
                Some("icons/sparkles.svg"),
                palette,
                cx.listener(|this, _, _, cx| this.on_open_onboarding(cx)),
            )),
        )
}

fn render_runtime_card(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    div()
        .w_full()
        .px(px(20.0))
        .py(px(16.0))
        .rounded(px(18.0))
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border_subtle)
        .shadow_sm()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .text_size(px(typo::SECTION_TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.fg_primary)
                .child(i18n.t("settings-runtime-title")),
        )
        .child(
            div().flex_shrink_0().child(render_native_switch(
                "btn-toggle-floating-orb",
                state.orb_visible,
                Some(i18n.t("settings-floating-orb")),
                palette,
                cx.listener(|this, _, _, cx| this.on_toggle_floating_orb(cx)),
            )),
        )
}

fn render_permissions_card(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let rows = [
        (
            "perm-mic",
            i18n.t("settings-perm-mic"),
            state.permissions.microphone,
            PermissionTarget::Microphone,
        ),
        (
            "perm-ax",
            i18n.t("settings-perm-ax"),
            state.permissions.accessibility,
            PermissionTarget::Accessibility,
        ),
        (
            "perm-input",
            i18n.t("settings-perm-input"),
            state.permissions.input_monitoring,
            PermissionTarget::InputMonitoring,
        ),
    ];

    let mut card = div()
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
                        .child(i18n.t("settings-perm-title")),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .when(cfg!(target_os = "macos"), |el| {
                            el.child(render_secondary_button(
                                "btn-settings-reveal-app",
                                i18n.t("onboarding-perm-btn-reveal"),
                                None,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    this.on_reveal_app_in_finder(cx);
                                }),
                            ))
                        })
                        .child(render_secondary_button(
                            "btn-recheck-perms",
                            i18n.t("settings-perm-recheck"),
                            None,
                            palette,
                            cx.listener(|this, _, _, cx| {
                                this.on_recheck_permissions(cx);
                            }),
                        )),
                ),
        );

    for (id, label, status, target) in rows {
        let (badge_label, color) = match status {
            PermissionState::Granted => (i18n.t("settings-perm-granted"), palette.success),
            PermissionState::Missing => (i18n.t("settings-perm-missing"), palette.warning),
            PermissionState::NotApplicable => (i18n.t("settings-perm-na"), palette.fg_muted),
        };
        card = card.child(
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
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(render_status_pill(badge_label, color, palette))
                        .when(status == PermissionState::Missing, |el| {
                            el.child(
                                div()
                                    .id(SharedString::from(format!("open-{id}")))
                                    .h(px(26.0))
                                    .px(px(11.0))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .bg(palette.accent_fill)
                                    .text_size(px(typo::CAPTION))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.on_accent)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.on_request_permission(target, cx);
                                    }))
                                    .child(i18n.t("settings-perm-open")),
                            )
                        })
                        .when(status == PermissionState::Granted, |el| {
                            el.child(render_secondary_button(
                                SharedString::from(format!("manage-{id}")),
                                i18n.t("settings-perm-manage"),
                                None,
                                palette,
                                cx.listener(move |this, _, _, _| {
                                    this.on_open_permission_settings(target);
                                }),
                            ))
                        }),
                ),
        );
    }

    card
}
