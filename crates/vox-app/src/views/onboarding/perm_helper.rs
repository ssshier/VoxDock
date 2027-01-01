use crate::app_shell::WorkbenchShell;
#[cfg(target_os = "macos")]
use crate::components::render_lucide_icon;
use crate::theme::{VoxPalette, typo};
use gpui_kit::{Context, FontWeight, IntoElement, div, prelude::*, px};
use vox_i18n::I18n;
use vox_os::PermissionTarget;

#[cfg(target_os = "macos")]
pub(super) fn render_perm_helper_card(
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    div()
        .w_full()
        .p(px(16.0))
        .rounded(px(16.0))
        .bg(palette.bg_elevated)
        .border_1()
        .border_color(palette.accent_border)
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(perm_card_header(
            i18n.t("onboarding-perm-drag-title"),
            i18n,
            palette,
            cx,
        ))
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
        )
}

#[cfg(not(target_os = "macos"))]
pub(super) fn render_perm_helper_card(
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    div()
        .w_full()
        .p(px(16.0))
        .rounded(px(16.0))
        .bg(palette.bg_elevated)
        .border_1()
        .border_color(palette.border_subtle)
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(perm_card_header(
            i18n.t("onboarding-perm-win-title"),
            i18n,
            palette,
            cx,
        ))
        .child(
            div()
                .text_size(px(typo::META))
                .text_color(palette.fg_secondary)
                .child(i18n.t("onboarding-perm-win-desc")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .id("btn-onb-open-mic")
                        .h(px(32.0))
                        .px(px(14.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .bg(palette.accent_fill)
                        .text_size(px(typo::CAPTION))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_accent)
                        .on_click(cx.listener(|this, _, _, _| {
                            this.on_open_permission_settings(PermissionTarget::Microphone);
                        }))
                        .child(i18n.t("onboarding-perm-win-open-mic")),
                ),
        )
}

fn perm_card_header(
    title: String,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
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
                .child(title),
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
        )
}

#[cfg(target_os = "macos")]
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
                    gpui_kit::svg()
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
