use crate::app_shell::WorkbenchShell;
use crate::components::render_status_pill;
use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use gpui_kit::{Context, FontWeight, SharedString, div, prelude::*, px};
use vox_i18n::I18n;
use vox_os::{PermissionState, PermissionTarget};

pub fn render_settings_view(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(render_permissions_card(state, i18n, palette, cx))
        .child(render_runtime_card(state, i18n, palette, cx))
}

fn render_runtime_card(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    div()
        .p(px(18.0))
        .rounded(px(12.0))
        .bg(palette.bg_surface)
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
            div()
                .id("btn-toggle-floating-orb")
                .h(px(28.0))
                .px(px(12.0))
                .rounded_full()
                .flex()
                .items_center()
                .cursor_pointer()
                .bg(if state.orb_visible {
                    palette.accent_fill
                } else {
                    palette.control_track
                })
                .text_size(px(typo::CAPTION))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if state.orb_visible {
                    palette.on_accent
                } else {
                    palette.fg_primary
                })
                .on_click(cx.listener(|this, _, _, cx| this.on_toggle_floating_orb(cx)))
                .child(i18n.t("settings-floating-orb")),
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

    let mut list = div().flex().flex_col().gap(px(8.0));
    for (id, label, status, target) in rows {
        let (badge_label, color) = match status {
            PermissionState::Granted => (i18n.t("settings-perm-granted"), palette.success),
            PermissionState::Missing => (i18n.t("settings-perm-missing"), palette.warning),
            PermissionState::NotApplicable => (i18n.t("settings-perm-na"), palette.fg_muted),
        };
        list = list.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(typo::UI))
                        .text_color(palette.fg_primary)
                        .child(label),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(render_status_pill(badge_label, color, palette))
                        .when(status == PermissionState::Missing, |el| {
                            el.child(
                                div()
                                    .id(SharedString::from(format!("open-{id}")))
                                    .h(px(26.0))
                                    .px(px(8.0))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .bg(palette.control_track)
                                    .hover(|s| s.bg(palette.bg_elevated))
                                    .text_size(px(typo::CAPTION))
                                    .text_color(palette.fg_primary)
                                    .on_click(cx.listener(move |this, _, _, _| {
                                        this.on_open_permission_settings(target);
                                    }))
                                    .child(i18n.t("settings-perm-open")),
                            )
                        }),
                ),
        );
    }

    div()
        .p(px(18.0))
        .rounded(px(12.0))
        .bg(palette.bg_surface)
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(typo::SECTION_TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_primary)
                        .child(i18n.t("settings-perm-title")),
                )
                .child(
                    div()
                        .id("btn-recheck-perms")
                        .h(px(26.0))
                        .px(px(10.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .bg(palette.control_track)
                        .hover(|s| s.bg(palette.bg_elevated))
                        .text_size(px(typo::CAPTION))
                        .text_color(palette.fg_primary)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.on_recheck_permissions(cx);
                        }))
                        .child(i18n.t("settings-perm-recheck")),
                ),
        )
        .child(list)
}
