use crate::app_shell::WorkbenchShell;
use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use gpui_kit::{Context, FontWeight, SharedString, div, prelude::*, px};
use vox_i18n::I18n;

pub fn render_hotwords_card(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    let card = div()
        .p(px(20.0))
        .rounded(px(18.0))
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border_subtle)
        .shadow_sm()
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
                        .text_size(px(typo::SECTION_TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.fg_primary)
                        .child(i18n.t("hotwords-title")),
                )
                .child(
                    div()
                        .id("btn-hotword-add-clipboard")
                        .h(px(30.0))
                        .px(px(14.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .bg(palette.accent_fill)
                        .text_size(px(typo::CAPTION))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_accent)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.on_add_hotword_from_clipboard(cx);
                        }))
                        .child(i18n.t("hotwords-btn-add-clipboard")),
                ),
        )
        .child(
            div()
                .text_size(px(typo::META))
                .text_color(palette.fg_secondary)
                .child(i18n.t("hotwords-hint")),
        );

    if state.hotwords.is_empty() {
        return card.child(
            div()
                .text_size(px(typo::META))
                .text_color(palette.fg_muted)
                .child(i18n.t("hotwords-empty")),
        );
    }

    let mut chips = div().flex().flex_wrap().gap(px(6.0));
    for entry in &state.hotwords {
        let del_id = entry.id.clone();
        let chip_id = SharedString::from(format!("hw-del-{}", entry.id));
        chips = chips.child(
            div()
                .h(px(26.0))
                .px(px(10.0))
                .rounded_full()
                .bg(palette.control_track)
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(typo::CAPTION))
                        .text_color(palette.fg_primary)
                        .child(entry.phrase.clone()),
                )
                .child(
                    div()
                        .id(chip_id)
                        .cursor_pointer()
                        .text_size(px(typo::CAPTION))
                        .text_color(palette.fg_muted)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.on_delete_hotword(&del_id, cx);
                        }))
                        .child("×"),
                ),
        );
    }

    card.child(chips)
}
