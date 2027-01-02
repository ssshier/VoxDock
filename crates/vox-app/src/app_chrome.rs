use crate::app_shell::WorkbenchShell;
use crate::components::{render_lucide_icon, render_nav_icon, render_theme_icon};
use crate::state::NavSection;
use crate::theme::{VoxPalette, typo};
use gpui_kit::{
    Context, FontWeight, IntoElement, Window, WindowControlArea, div, point, prelude::*, px,
};
use vox_engine::dictation::DictationState;

impl WorkbenchShell {
    pub(crate) fn render_sidebar(
        &self,
        palette: VoxPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let stats = self.state.dictation_stats();

        let onboarding_btn = div()
            .id("sidebar-open-onboarding")
            .w(px(30.0))
            .h(px(30.0))
            .rounded_full()
            .bg(palette.glass_bg)
            .border_1()
            .border_color(palette.glass_border)
            .shadow_sm()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(palette.bg_surface))
            .on_click(cx.listener(|this, _, _, cx| this.on_open_onboarding(cx)))
            .child(render_lucide_icon(
                "icons/sparkles.svg",
                14.0,
                palette.accent,
            ));

        #[cfg(target_os = "macos")]
        let sidebar_top = div()
            .w_full()
            .h(px(52.0))
            .pl(px(78.0))
            .pr(px(14.0))
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(onboarding_btn);

        #[cfg(not(target_os = "macos"))]
        let sidebar_top = div()
            .w_full()
            .h(px(52.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(crate::components::render_brand_mark(palette))
                    .child(
                        div()
                            .text_size(px(typo::UI))
                            .line_height(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.fg_primary)
                            .child("VoxDock"),
                    ),
            )
            .child(onboarding_btn);

        let summary_card = div()
            .id("sidebar-summary-card")
            .w_full()
            .p(px(14.0))
            .rounded(px(18.0))
            .bg(palette.card_indigo)
            .shadow_sm()
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.select_section(NavSection::Dictation);
                cx.notify();
            }))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(typo::CAPTION))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.card_on_color)
                            .child(self.i18n.t("sidebar-analysis-title")),
                    )
                    .child(render_lucide_icon(
                        "icons/mic.svg",
                        13.0,
                        palette.card_on_color_muted,
                    )),
            )
            .child(
                div()
                    .text_size(px(28.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.card_on_color)
                    .child(format!("{}", stats.total_words)),
            )
            .child(
                div()
                    .text_size(px(typo::CAPTION))
                    .text_color(palette.card_on_color_muted)
                    .child(format!(
                        "{} · {}",
                        self.i18n.t("sidebar-analysis-unit"),
                        self.i18n.t("sidebar-analysis-sub")
                    )),
            );

        let workspace_group = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .px(px(10.0))
                    .pb(px(2.0))
                    .text_size(px(typo::CAPTION))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.fg_muted)
                    .child(self.i18n.t("sidebar-section-workspace")),
            )
            .child(self.render_sidebar_item(
                NavSection::Dictation,
                Some(self.state.history.len()),
                palette,
                cx,
            ))
            .child(self.render_sidebar_item(
                NavSection::Dictionary,
                Some(self.state.hotwords.len()),
                palette,
                cx,
            ));

        let config_group = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .px(px(10.0))
                    .pb(px(2.0))
                    .text_size(px(typo::CAPTION))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.fg_muted)
                    .child(self.i18n.t("sidebar-section-config")),
            )
            .child(self.render_sidebar_item(NavSection::Models, None, palette, cx))
            .child(self.render_sidebar_item(NavSection::Settings, None, palette, cx));

        div()
            .w(px(228.0))
            .flex_shrink_0()
            .h_full()
            .bg(palette.bg_sidebar)
            .border_r_1()
            .border_color(palette.border_subtle)
            .flex()
            .flex_col()
            .child(sidebar_top)
            .child(
                div()
                    .flex_1()
                    .px(px(12.0))
                    .pt(px(0.0))
                    .pb(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(summary_card)
                    .child(workspace_group)
                    .child(config_group),
            )
    }

    fn render_sidebar_item(
        &self,
        section: NavSection,
        count: Option<usize>,
        palette: VoxPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.state.active_section == section;
        div()
            .id(section.title_key())
            .w_full()
            .h(px(34.0))
            .px(px(10.0))
            .rounded(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .cursor_pointer()
            .bg(if active {
                palette.bg_sidebar_active
            } else {
                palette.bg_sidebar
            })
            .hover(|s| {
                s.bg(if active {
                    palette.bg_sidebar_active
                } else {
                    palette.bg_hover
                })
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.select_section(section);
                this.scroll_handle.set_offset(point(px(0.0), px(0.0)));
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .min_w_0()
                    .child(render_nav_icon(section, palette.accent))
                    .child(
                        div()
                            .text_size(px(typo::UI))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(palette.fg_primary)
                            .child(self.i18n.t(section.title_key())),
                    ),
            )
            .when_some(count, |el, n| {
                el.child(
                    div()
                        .text_size(px(typo::CAPTION))
                        .text_color(palette.fg_muted)
                        .child(format!("{n}")),
                )
            })
    }

    pub(crate) fn render_main_toolbar(
        &self,
        palette: VoxPalette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        #[cfg(target_os = "macos")]
        let _ = window;

        let heading_key = match self.state.active_section {
            NavSection::Dictation => "dictation-title",
            NavSection::Dictionary => "nav-dictionary",
            NavSection::Models => "models-title",
            NavSection::Settings => "settings-title",
        };
        let (status_dot, status_key) = match self.state.dictation_state {
            DictationState::Listening => (palette.recording, "status-listening"),
            DictationState::Transcribing => (palette.accent, "status-transcribing"),
            DictationState::Injecting => (palette.accent, "status-injecting"),
            DictationState::Idle => (palette.success, "status-ready"),
        };
        let llm_label = if self.state.settings.polish.enabled {
            crate::views::dictation::stats::short_llm_name(&self.state.settings.active_llm_model)
        } else {
            "Raw"
        };
        let asr_label =
            crate::views::dictation::stats::short_asr_name(&self.state.settings.active_asr_model);
        let status_pill_text = format!(
            "{} · {} | {}",
            self.i18n.t(status_key),
            asr_label,
            llm_label
        );
        let locale_short = if self.state.settings.locale.starts_with("en") {
            "EN"
        } else {
            "中文"
        };

        let toolbar_pills = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .id("header-status-pill")
                    .h(px(30.0))
                    .px(px(12.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .bg(palette.glass_bg)
                    .border_1()
                    .border_color(palette.glass_border)
                    .shadow_sm()
                    .hover(|s| s.bg(palette.bg_surface))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.select_section(NavSection::Models);
                        cx.notify();
                    }))
                    .child(div().w(px(6.5)).h(px(6.5)).rounded_full().bg(status_dot))
                    .child(
                        div()
                            .text_size(px(typo::CAPTION))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.fg_secondary)
                            .child(status_pill_text),
                    ),
            )
            .child(
                div()
                    .id("header-locale-pill")
                    .h(px(30.0))
                    .px(px(10.0))
                    .rounded_full()
                    .bg(palette.glass_bg)
                    .border_1()
                    .border_color(palette.glass_border)
                    .shadow_sm()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(palette.bg_surface))
                    .text_size(px(typo::CAPTION))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.fg_primary)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.on_toggle_locale(cx);
                    }))
                    .child(render_lucide_icon(
                        "icons/globe.svg",
                        13.0,
                        palette.fg_secondary,
                    ))
                    .child(locale_short),
            )
            .child(
                div()
                    .id("header-theme-toggle")
                    .w(px(30.0))
                    .h(px(30.0))
                    .rounded_full()
                    .bg(palette.glass_bg)
                    .border_1()
                    .border_color(palette.glass_border)
                    .shadow_sm()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(palette.bg_surface))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.on_toggle_theme(cx);
                    }))
                    .child(render_theme_icon(
                        self.state.settings.theme,
                        palette.fg_primary,
                    )),
            );

        #[cfg(target_os = "macos")]
        let right_cluster = div().pr(px(28.0)).child(toolbar_pills);

        #[cfg(not(target_os = "macos"))]
        let right_cluster = div()
            .h_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(toolbar_pills)
            .child(div().w(px(1.0)).h(px(18.0)).bg(palette.border_subtle))
            .child(
                crate::components::window_controls::render_windows_caption_controls(
                    window.is_maximized(),
                    palette,
                ),
            );

        div()
            .w_full()
            .h(px(52.0))
            .flex_shrink_0()
            .pl(px(28.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .window_control_area(WindowControlArea::Drag)
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(typo::PAGE_TITLE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(palette.fg_primary)
                            .child(self.i18n.t(heading_key)),
                    ),
            )
            .child(right_cluster)
    }
}
