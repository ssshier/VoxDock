use crate::app_shell::WorkbenchShell;
use crate::components::{render_lucide_icon, render_status_pill};
use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use gpui_kit::{Context, FontWeight, Hsla, IntoElement, SharedString, div, img, prelude::*, px, rgb, svg};
use vox_i18n::I18n;
use vox_os::{PermissionState, PermissionTarget};

pub fn render_welcome_step(i18n: &I18n, palette: VoxPalette) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(18.0))
        .child(
            div()
                .w(px(64.0))
                .h(px(64.0))
                .rounded(px(18.0))
                .bg(rgb(0xFFFFFF))
                .border_1()
                .border_color(palette.border_subtle)
                .shadow_md()
                .flex()
                .items_center()
                .justify_center()
                .child(img("voxdock/mark-color.png").size(px(40.0))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(typo::PAGE_TITLE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.fg_primary)
                        .child(i18n.t("onboarding-welcome-title")),
                )
                .child(
                    div()
                        .max_w(px(500.0))
                        .text_center()
                        .text_size(px(typo::BODY))
                        .text_color(palette.fg_secondary)
                        .child(i18n.t("onboarding-welcome-subtitle")),
                ),
        )
        .child(
            div()
                .w_full()
                .pt(px(4.0))
                .flex()
                .gap(px(12.0))
                .child(feature_tile(
                    "icons/shield.svg",
                    i18n.t("onboarding-feature-offline-title"),
                    i18n.t("onboarding-feature-offline-desc"),
                    palette.card_blue,
                    palette,
                ))
                .child(feature_tile(
                    "icons/zap.svg",
                    i18n.t("onboarding-feature-hotkey-title"),
                    i18n.t("onboarding-feature-hotkey-desc"),
                    palette.card_indigo,
                    palette,
                ))
                .child(feature_tile(
                    "icons/sparkles.svg",
                    i18n.t("onboarding-feature-polish-title"),
                    i18n.t("onboarding-feature-polish-desc"),
                    palette.card_coral,
                    palette,
                )),
        )
}

fn feature_tile(
    icon: &'static str,
    title: String,
    desc: String,
    bg: Hsla,
    palette: VoxPalette,
) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .p(px(16.0))
        .rounded(px(18.0))
        .bg(bg)
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .w(px(32.0))
                .h(px(32.0))
                .rounded_full()
                .bg(palette.card_badge_bg)
                .flex()
                .items_center()
                .justify_center()
                .child(render_lucide_icon(icon, 16.0, palette.card_on_color)),
        )
        .child(
            div()
                .text_size(px(typo::UI))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.card_on_color)
                .child(title),
        )
        .child(
            div()
                .text_size(px(typo::CAPTION))
                .line_height(px(17.0))
                .text_color(palette.card_on_color_muted)
                .child(desc),
        )
}

pub fn render_permissions_step(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let rows = [
        (
            "onb-perm-mic",
            i18n.t("settings-perm-mic"),
            state.permissions.microphone,
            PermissionTarget::Microphone,
        ),
        (
            "onb-perm-ax",
            i18n.t("settings-perm-ax"),
            state.permissions.accessibility,
            PermissionTarget::Accessibility,
        ),
        (
            "onb-perm-input",
            i18n.t("settings-perm-input"),
            state.permissions.input_monitoring,
            PermissionTarget::InputMonitoring,
        ),
    ];

    let mut perm_list = div()
        .w_full()
        .rounded(px(16.0))
        .bg(palette.bg_canvas)
        .border_1()
        .border_color(palette.border_subtle)
        .flex()
        .flex_col();

    for (idx, (id, label, status, target)) in rows.into_iter().enumerate() {
        let (badge_label, color) = match status {
            PermissionState::Granted => (i18n.t("settings-perm-granted"), palette.success),
            PermissionState::Missing => (i18n.t("settings-perm-missing"), palette.warning),
            PermissionState::NotApplicable => (i18n.t("settings-perm-na"), palette.fg_muted),
        };
        perm_list = perm_list.child(
            div()
                .w_full()
                .px(px(14.0))
                .py(px(12.0))
                .when(idx > 0, |el| el.border_t_1().border_color(palette.border_subtle))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(typo::UI))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.fg_primary)
                        .child(label),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(render_status_pill(badge_label, color, palette))
                        .when(status == PermissionState::Missing, |el| {
                            el.child(
                                div()
                                    .id(SharedString::from(format!("req-{id}")))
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
                                    .child(i18n.t("onboarding-perm-request")),
                            )
                        })
                        .when(status == PermissionState::Granted, |el| {
                            el.child(
                                div()
                                    .id(SharedString::from(format!("open-{id}")))
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .bg(palette.bg_surface)
                                    .border_1()
                                    .border_color(palette.border_subtle)
                                    .hover(|s| s.bg(palette.bg_hover))
                                    .text_size(px(typo::CAPTION))
                                    .text_color(palette.fg_secondary)
                                    .on_click(cx.listener(move |this, _, _, _| {
                                        this.on_open_permission_settings(target);
                                    }))
                                    .child(i18n.t("settings-perm-manage")),
                            )
                        }),
                ),
        );
    }

    let drag_card = div()
        .w_full()
        .p(px(16.0))
        .rounded(px(16.0))
        .bg(palette.bg_elevated)
        .border_1()
        .border_color(palette.accent_border)
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(typo::UI))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_primary)
                        .child(i18n.t("onboarding-perm-drag-title")),
                )
                .child(
                    div()
                        .id("btn-onb-recheck")
                        .h(px(26.0))
                        .px(px(10.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .bg(palette.bg_surface)
                        .border_1()
                        .border_color(palette.border_subtle)
                        .text_size(px(typo::CAPTION))
                        .text_color(palette.fg_secondary)
                        .on_click(cx.listener(|this, _, _, cx| this.on_recheck_permissions(cx)))
                        .child(i18n.t("settings-perm-recheck")),
                ),
        )
        .child(
            div()
                .text_size(px(typo::META))
                .text_color(palette.fg_secondary)
                .child(i18n.t("onboarding-perm-drag-desc")),
        )
        .child(render_drag_diagram(i18n, palette, cx))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .id("btn-onb-open-both")
                        .h(px(32.0))
                        .px(px(14.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .cursor_pointer()
                        .bg(palette.accent_fill)
                        .text_size(px(typo::CAPTION))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_accent)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.on_open_drag_permission_setup(PermissionTarget::Accessibility, cx);
                        }))
                        .child(render_lucide_icon(
                            "icons/folder-open.svg",
                            13.0,
                            palette.on_accent,
                        ))
                        .child(i18n.t("onboarding-perm-btn-open-both")),
                )
                .child(
                    div()
                        .id("btn-onb-reveal-finder")
                        .h(px(32.0))
                        .px(px(14.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .bg(palette.bg_surface)
                        .border_1()
                        .border_color(palette.border_default)
                        .hover(|s| s.bg(palette.bg_hover))
                        .text_size(px(typo::CAPTION))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.fg_primary)
                        .on_click(cx.listener(|this, _, _, cx| this.on_reveal_app_in_finder(cx)))
                        .child(i18n.t("onboarding-perm-btn-reveal")),
                ),
        );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(step_header(
            i18n.t("onboarding-perm-title"),
            i18n.t("onboarding-perm-subtitle"),
            palette,
        ))
        .child(perm_list)
        .child(drag_card)
}

fn render_drag_diagram(
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    div()
        .w_full()
        .p(px(12.0))
        .rounded(px(12.0))
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border_subtle)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .child(
            div()
                .id("onb-drag-source-chip")
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(12.0))
                .bg(palette.bg_active)
                .border_1()
                .border_color(palette.accent_border)
                .flex()
                .items_center()
                .gap(px(8.0))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.on_reveal_app_in_finder(cx)))
                .child(
                    svg()
                        .path("voxdock/mark.svg")
                        .size(px(16.0))
                        .text_color(palette.accent),
                )
                .child(
                    div()
                        .text_size(px(typo::CAPTION))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.accent)
                        .child(i18n.t("onboarding-perm-drag-source")),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .child(
                    div()
                        .text_size(px(typo::CAPTION))
                        .text_color(palette.fg_muted)
                        .child(i18n.t("onboarding-perm-drag-arrow")),
                )
                .child(render_lucide_icon(
                    "icons/arrow-right.svg",
                    14.0,
                    palette.accent,
                )),
        )
        .child(
            div()
                .id("onb-drag-target-chip")
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(12.0))
                .bg(palette.control_track)
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, _| {
                    this.on_open_permission_settings(PermissionTarget::Accessibility);
                }))
                .child(render_lucide_icon(
                    "icons/shield.svg",
                    14.0,
                    palette.fg_secondary,
                ))
                .child(
                    div()
                        .text_size(px(typo::CAPTION))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.fg_primary)
                        .child(i18n.t("onboarding-perm-drag-target")),
                ),
        )
}

pub(super) fn step_header(title: String, subtitle: String, palette: VoxPalette) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .text_size(px(typo::PAGE_TITLE))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.fg_primary)
                .child(title),
        )
        .child(
            div()
                .text_size(px(typo::META))
                .text_color(palette.fg_secondary)
                .child(subtitle),
        )
}
