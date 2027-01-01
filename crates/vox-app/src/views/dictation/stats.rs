use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use gpui_kit::{FontWeight, div, prelude::*, px};
use vox_i18n::I18n;

/// Clean 3-column KPI strip showing speaking speed (WPM), estimated time saved,
/// and total dictated units.
pub fn render_app_stats_strip(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
) -> impl IntoElement {
    let stats = state.dictation_stats();
    let wpm_val = if stats.avg_wpm > 0 {
        format!("{} WPM", stats.avg_wpm)
    } else {
        "220 WPM".to_string()
    };
    let saved_val = format!("{} min", stats.estimated_saved_mins);
    let words_val = format!("{}", stats.total_words);

    div()
        .w_full()
        .flex()
        .flex_row()
        .gap(px(12.0))
        .child(stat_card(
            i18n.t("app-stat-wpm"),
            wpm_val,
            palette.accent,
            palette,
        ))
        .child(stat_card(
            i18n.t("app-stat-saved"),
            saved_val,
            palette.success,
            palette,
        ))
        .child(stat_card(
            i18n.t("app-stat-words"),
            words_val,
            palette.fg_primary,
            palette,
        ))
}

fn stat_card(
    label: String,
    value: String,
    value_color: gpui_kit::Hsla,
    palette: VoxPalette,
) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .p(px(16.0))
        .rounded(px(12.0))
        .bg(palette.bg_surface)
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(typo::CAPTION))
                .text_color(palette.fg_muted)
                .child(label),
        )
        .child(
            div()
                .text_size(px(typo::HERO_VALUE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(value_color)
                .child(value),
        )
}

pub fn short_llm_name(model_id: &str) -> &'static str {
    match model_id {
        "qwen3-1.7b-polish" => "Qwen3 1.7B 微调",
        _ => "Qwen3 0.6B 微调",
    }
}
