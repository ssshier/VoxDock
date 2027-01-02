mod history;
pub mod hotwords;
pub mod polish_bar;
pub mod polish_diff;
pub mod stats;

use crate::app_shell::WorkbenchShell;
use crate::components::{render_native_switch, render_status_pill};
use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use gpui_kit::{Context, FontWeight, SharedString, div, prelude::*, px};
use vox_core::DictationMode;
use vox_engine::dictation::DictationState;
use vox_i18n::I18n;
use vox_os::format_hotkey_cap;

const HOTKEY_PRESETS: &[(&str, &str)] = &[
    ("hk-alt-space", "Alt+Space"),
    ("hk-ctrl-space", "Ctrl+Space"),
    ("hk-f8", "F8"),
];

pub fn render_dictation_view(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let is_listening = state.dictation_state == DictationState::Listening;
    let is_busy = !matches!(state.dictation_state, DictationState::Idle);
    let active_cap = format_hotkey_cap(&state.settings.dictation_hotkey);

    let primary_btn_label = if is_listening {
        i18n.t("dictation-btn-stop")
    } else {
        format!("{}  {active_cap}", i18n.t("dictation-btn-start"))
    };

    let mut hotkey_chips = div().flex().flex_wrap().items_center().gap(px(6.0));
    for &(id, shortcut) in HOTKEY_PRESETS {
        let active = state
            .settings
            .dictation_hotkey
            .eq_ignore_ascii_case(shortcut);
        let owned = shortcut.to_string();
        hotkey_chips = hotkey_chips.child(
            div()
                .id(SharedString::from(id))
                .h(px(26.0))
                .px(px(10.0))
                .rounded(px(7.0))
                .border_1()
                .border_color(if active {
                    palette.accent_border
                } else {
                    palette.border_default
                })
                .flex()
                .items_center()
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
                    this.on_rebind_hotkey(&owned, cx);
                }))
                .child(format_hotkey_cap(shortcut)),
        );
    }

    let mode_segmented = div()
        .p(px(3.0))
        .rounded(px(10.0))
        .bg(palette.control_track)
        .border_1()
        .border_color(palette.border_subtle)
        .flex()
        .items_center()
        .gap(px(2.0))
        .child(render_mode_option(
            "mode-ptt",
            i18n.t("dictation-mode-ptt"),
            state.settings.dictation_mode == DictationMode::PushToTalk,
            DictationMode::PushToTalk,
            palette,
            cx,
        ))
        .child(render_mode_option(
            "mode-toggle",
            i18n.t("dictation-mode-toggle"),
            state.settings.dictation_mode == DictationMode::Toggle,
            DictationMode::Toggle,
            palette,
            cx,
        ));

    let action_row = div()
        .py(px(2.0))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .id("btn-dictation-primary")
                .h(px(38.0))
                .px(px(20.0))
                .rounded(px(10.0))
                .shadow_sm()
                .flex()
                .items_center()
                .cursor_pointer()
                .bg(if is_listening {
                    palette.recording
                } else {
                    palette.accent_fill
                })
                .text_size(px(typo::UI))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.on_accent)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.on_toggle_dictation(cx);
                }))
                .child(primary_btn_label),
        )
        .when(is_busy, |el| {
            el.child(
                div()
                    .id("btn-dictation-cancel")
                    .h(px(38.0))
                    .px(px(14.0))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(palette.border_default)
                    .shadow_sm()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .bg(palette.bg_surface)
                    .hover(|s| s.bg(palette.bg_elevated))
                    .text_size(px(typo::UI))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.fg_primary)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.on_cancel_dictation(cx);
                    }))
                    .child(format!("{} (Esc)", i18n.t("dictation-btn-cancel"))),
            )
        });

    let hotkey_pill = if state.hotkey_registered {
        render_status_pill(i18n.t("dictation-hotkey-active"), palette.success, palette)
    } else {
        render_status_pill(
            i18n.t("dictation-hotkey-inactive"),
            palette.warning,
            palette,
        )
    };

    let control_card = div()
        .w_full()
        .h_full()
        .p(px(20.0))
        .rounded(px(18.0))
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border_subtle)
        .shadow_sm()
        .flex()
        .flex_col()
        .justify_between()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(typo::SECTION_TITLE))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.fg_primary)
                                .child(i18n.t("dictation-hotkey-label")),
                        )
                        .child(hotkey_pill),
                )
                .child(mode_segmented),
        )
        .child(action_row)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(hotkey_chips)
                .child(render_native_switch(
                    "toggle-auto-paste",
                    state.settings.auto_paste_enabled,
                    Some(i18n.t("dictation-auto-paste")),
                    palette,
                    cx.listener(|this, _, _, cx| {
                        this.on_toggle_auto_paste(cx);
                    }),
                )),
        );

    let controls_row = div()
        .w_full()
        .min_w_0()
        .flex()
        .items_stretch()
        .gap(px(16.0))
        .child(div().flex_1().min_w_0().flex().child(control_card))
        .child(
            div()
                .w(px(340.0))
                .flex_shrink_0()
                .flex()
                .child(polish_bar::render_app_polish_card(state, i18n, palette, cx)),
        );

    let mut page = div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(stats::render_app_stats_strip(state, i18n, palette))
        .child(controls_row);

    if let Some(ref err) = state.last_error {
        page = page.child(
            div()
                .w_full()
                .p(px(14.0))
                .rounded(px(12.0))
                .bg(palette.bg_surface)
                .border_1()
                .border_color(palette.danger)
                .text_size(px(typo::META))
                .text_color(palette.recording)
                .child(err.clone()),
        );
    }

    if let Some(diff_card) = polish_diff::render_polish_diff_card(state, i18n, palette, cx) {
        page = page.child(diff_card);
    }

    page.child(history::render_history_card(state, i18n, palette, cx))
}

fn render_mode_option(
    id: &'static str,
    label: String,
    active: bool,
    mode: DictationMode,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    div()
        .id(id)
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
            this.on_set_dictation_mode(mode, cx);
        }))
        .child(label)
}
