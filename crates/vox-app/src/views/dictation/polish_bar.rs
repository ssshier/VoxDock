use crate::app_shell::WorkbenchShell;
use crate::components::render_status_pill;
use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use crate::views::dictation::stats::short_llm_name;
use gpui_kit::{Context, FontWeight, SharedString, div, prelude::*, px};
use vox_i18n::I18n;

const QUICK_LLM_IDS: &[&str] = &["qwen3-0.6b-polish", "qwen3-1.7b-polish"];

pub fn render_app_polish_card(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let enabled = state.settings.polish.enabled;

    let master_toggle = div()
        .id("pl-enabled")
        .h(px(28.0))
        .px(px(12.0))
        .rounded_full()
        .flex()
        .items_center()
        .cursor_pointer()
        .bg(if enabled {
            palette.bg_active
        } else {
            palette.control_track
        })
        .text_size(px(typo::CAPTION))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if enabled {
            palette.accent
        } else {
            palette.fg_secondary
        })
        .on_click(cx.listener(|this, _, _, cx| this.on_toggle_polish_enabled(cx)))
        .child(if enabled {
            i18n.t("polish-state-on")
        } else {
            i18n.t("polish-state-off")
        });

    let mut llm_chips = div().flex().flex_wrap().items_center().gap(px(8.0));
    for &id in QUICK_LLM_IDS {
        let active = state.settings.active_llm_model == id;
        let owned = id.to_string();
        let chip_id = SharedString::from(format!("quick-llm-{id}"));
        llm_chips = llm_chips.child(
            div()
                .id(chip_id)
                .h(px(28.0))
                .px(px(12.0))
                .rounded_full()
                .flex()
                .items_center()
                .cursor_pointer()
                .bg(if active {
                    palette.bg_active
                } else {
                    palette.control_track
                })
                .hover(|s| {
                    s.bg(if active {
                        palette.bg_active
                    } else {
                        palette.bg_elevated
                    })
                })
                .text_size(px(typo::CAPTION))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active {
                    palette.accent
                } else {
                    palette.fg_secondary
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.on_select_llm_model(&owned, cx);
                }))
                .child(short_llm_name(id)),
        );
    }

    let mut card = div()
        .w_full()
        .h_full()
        .min_w_0()
        .p(px(18.0))
        .rounded(px(12.0))
        .bg(palette.bg_surface)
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
                        .text_size(px(typo::SECTION_TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_primary)
                        .child(i18n.t("app-stat-polisher")),
                )
                .child(master_toggle),
        );

    if enabled {
        card = card.child(llm_chips);
    } else {
        card = card.child(
            div()
                .text_size(px(typo::META))
                .text_color(palette.fg_muted)
                .child(i18n.t("polish-off-hint")),
        );
    }

    card
}

pub fn render_polish_diff_card(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> Option<impl IntoElement> {
    let latest = state.latest_text.as_ref()?;
    let copy_text = latest.clone();
    let badge = if let Some(ref p) = state.last_polish {
        format!("{} · {} ms", short_llm_name(&p.model_id), p.elapsed_ms)
    } else {
        state
            .last_elapsed_ms
            .map(|ms| format!("{ms} ms"))
            .unwrap_or_else(|| state.settings.active_asr_model.clone())
    };
    let raw_diff = state
        .last_polish
        .as_ref()
        .filter(|p| p.raw_text.trim() != p.polished_text.trim())
        .map(|p| p.raw_text.clone());

    let mut card = div()
        .p(px(16.0))
        .rounded(px(12.0))
        .bg(palette.bg_surface)
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(typo::CAPTION))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.fg_secondary)
                                .child(if state.last_polish.is_some() {
                                    i18n.t("polish-after-label")
                                } else {
                                    i18n.t("polish-raw-output-label")
                                }),
                        )
                        .child(render_status_pill(badge, palette.accent, palette)),
                )
                .child(
                    div()
                        .id("btn-copy-latest")
                        .h(px(26.0))
                        .px(px(10.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .bg(palette.control_track)
                        .hover(|s| s.bg(palette.bg_elevated))
                        .text_size(px(typo::CAPTION))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.fg_primary)
                        .on_click(cx.listener(move |this, _, _, _| {
                            this.on_copy_text(&copy_text);
                        }))
                        .child(i18n.t("dictation-btn-copy")),
                ),
        )
        .child(
            div()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(palette.bg_canvas)
                .text_size(px(typo::BODY))
                .text_color(palette.fg_primary)
                .child(latest.clone()),
        );

    if let Some(raw) = raw_diff {
        card = card.child(
            div()
                .text_size(px(typo::CAPTION))
                .text_color(palette.fg_muted)
                .child(format!("{}: {raw}", i18n.t("polish-raw-label"))),
        );
    }

    Some(card)
}
