use crate::components::render_lucide_icon;
use crate::state::WorkbenchState;
use crate::theme::{VoxPalette, typo};
use gpui_kit::{FontWeight, Hsla, div, prelude::*, px};
use vox_i18n::I18n;

/// Shortcuts-inspired vibrant squircle KPI tiles showing speaking speed (WPM),
/// estimated time saved, and total dictated units.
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
        .gap(px(14.0))
        .child(stat_card(
            "icons/zap.svg",
            i18n.t("app-stat-wpm"),
            wpm_val,
            palette.card_blue,
            palette,
        ))
        .child(stat_card(
            "icons/clock.svg",
            i18n.t("app-stat-saved"),
            saved_val,
            palette.card_coral,
            palette,
        ))
        .child(stat_card(
            "icons/file-text.svg",
            i18n.t("app-stat-words"),
            words_val,
            palette.card_slate,
            palette,
        ))
}

fn stat_card(
    icon_path: &'static str,
    label: String,
    value: String,
    bg_color: Hsla,
    palette: VoxPalette,
) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .p(px(16.0))
        .rounded(px(18.0))
        .bg(bg_color)
        .shadow_sm()
        .flex()
        .flex_col()
        .justify_between()
        .gap(px(14.0))
        .child(
            div()
                .w(px(30.0))
                .h(px(30.0))
                .rounded_full()
                .bg(palette.card_badge_bg)
                .flex()
                .items_center()
                .justify_center()
                .child(render_lucide_icon(icon_path, 15.0, palette.card_on_color)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(typo::HERO_VALUE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.card_on_color)
                        .child(value),
                )
                .child(
                    div()
                        .text_size(px(typo::CAPTION))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.card_on_color_muted)
                        .child(label),
                ),
        )
}

pub fn short_asr_name(model_id: &str) -> String {
    match model_id {
        "qwen3-asr-0.6b" => "Qwen3 ASR 0.6B".to_string(),
        "qwen3-asr-1.7b" => "Qwen3 ASR 1.7B".to_string(),
        other if other.starts_with("tinyasr") => "TinyASR".to_string(),
        other => other.to_string(),
    }
}

pub fn short_llm_name(model_id: &str) -> &'static str {
    match model_id {
        "voxdock-polish-qwen3-1.7b" | "qwen3-1.7b-polish" => "VoxDock Polish 1.7B",
        _ => "VoxDock Polish 0.6B",
    }
}
