use crate::actions::{apply_startup_env_overrides, build_tray_labels};
use crate::components::{render_brand_mark, render_nav_icon, render_theme_icon};
use crate::overlay::floating_orb::FloatingOrbWindow;
use crate::overlay::{OVERLAY_CMD_NONE, OverlayCapsuleWindow};
use crate::runtime::DesktopRuntime;
use crate::state::{NavSection, WorkbenchState};
use crate::theme::{VoxPalette, typo};
use gpui_kit::{
    Context, FocusHandle, FontWeight, Render, ScrollHandle, Subscription, Window, WindowHandle,
    div, point, prelude::*, px,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8};
use std::time::{Duration, Instant};
use vox_engine::dictation::DictationState;
use vox_i18n::{I18n, Locale};
use vox_os::{SystemHotkeyManager, SystemTrayHost};

pub struct WorkbenchShell {
    pub(crate) state: WorkbenchState,
    pub(crate) i18n: I18n,
    pub(crate) runtime: Option<DesktopRuntime>,
    pub(crate) hotkeys: Option<SystemHotkeyManager>,
    pub(crate) tray: Option<SystemTrayHost>,
    pub(crate) overlay_window: Option<WindowHandle<OverlayCapsuleWindow>>,
    pub(crate) overlay_opening: bool,
    pub(crate) overlay_flash_until: Option<Instant>,
    pub(crate) overlay_cmd: Arc<AtomicU8>,
    pub(crate) orb_window: Option<WindowHandle<FloatingOrbWindow>>,
    pub(crate) orb_opening: bool,
    pub(crate) orb_trigger_flag: Arc<AtomicBool>,
    pub(crate) scroll_handle: ScrollHandle,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) is_quitting: Arc<AtomicBool>,
    pub(crate) _quit_subscription: Subscription,
}

impl WorkbenchShell {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self::new_with_quit_flag(Arc::new(AtomicBool::new(false)), cx)
    }

    pub fn new_with_quit_flag(is_quitting: Arc<AtomicBool>, cx: &mut Context<Self>) -> Self {
        let mut runtime = match DesktopRuntime::start() {
            Ok(rt) => Some(rt),
            Err(err) => {
                tracing::error!("failed to start DesktopRuntime: {}", err.message);
                None
            }
        };

        let mut state = match &mut runtime {
            Some(rt) => {
                let mut settings = rt.settings();
                let mut normalized = false;
                if settings.polish.workflow != vox_core::VoiceWorkflowMode::Dictate
                    || settings.polish.tone != vox_core::PolishTone::Clean
                    || !settings.polish.remove_fillers
                    || !settings.polish.self_correction
                    || !settings.polish.auto_format
                {
                    settings.polish.workflow = vox_core::VoiceWorkflowMode::Dictate;
                    settings.polish.tone = vox_core::PolishTone::Clean;
                    settings.polish.remove_fillers = true;
                    settings.polish.self_correction = true;
                    settings.polish.auto_format = true;
                    normalized = true;
                }
                if normalized {
                    let _ = rt.update_settings(settings.clone());
                }
                let data_dir = rt.data_dir();
                let history = rt.list_history(20);
                let mut st = WorkbenchState::with_initial(settings, data_dir, history);
                st.hotwords = rt.list_hotwords();
                st
            }
            None => WorkbenchState::new(),
        };
        apply_startup_env_overrides(&mut state);
        let i18n = I18n::new(Locale::parse(&state.settings.locale));

        let hotkeys = match SystemHotkeyManager::new() {
            Ok(mut mgr) => {
                match mgr.rebind(&state.settings.dictation_hotkey) {
                    Ok(_) => state.hotkey_registered = true,
                    Err(err) => {
                        tracing::warn!("global hotkey bind failed: {}", err.message);
                        state.last_error = Some(err.message);
                    }
                }
                Some(mgr)
            }
            Err(err) => {
                tracing::warn!("global hotkey manager unavailable: {}", err.message);
                None
            }
        };

        let tray = match SystemTrayHost::new(&build_tray_labels(&i18n)) {
            Ok(host) => {
                state.tray_active = true;
                Some(host)
            }
            Err(err) => {
                tracing::warn!("system tray unavailable: {}", err.message);
                None
            }
        };

        let skip_preload = std::env::var("VOXDOCK_SKIP_AUTO_PRELOAD")
            .map(|v| v.trim() == "1" || v.trim().eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        if let Some(ref rt) = runtime {
            if !skip_preload
                && state
                    .weights_inspection
                    .as_ref()
                    .is_some_and(|w| w.is_ready())
            {
                state.is_loading_asr = true;
                rt.reload_active_asr();
            } else {
                rt.ping_worker();
            }
        }

        let scroll_handle = ScrollHandle::new();
        if let Ok(raw_y) = std::env::var("VOXDOCK_INITIAL_SCROLL_Y")
            && let Ok(y) = raw_y.trim().parse::<f32>()
        {
            scroll_handle.set_offset(point(px(0.0), px(-y.abs())));
        }

        let quit_subscription = cx.on_app_quit(|shell, cx| {
            shell.prepare_for_quit(cx);
            async {}
        });

        let mut shell = Self {
            state,
            i18n,
            runtime,
            hotkeys,
            tray,
            overlay_window: None,
            overlay_opening: false,
            overlay_flash_until: None,
            overlay_cmd: Arc::new(AtomicU8::new(OVERLAY_CMD_NONE)),
            orb_window: None,
            orb_opening: false,
            orb_trigger_flag: Arc::new(AtomicBool::new(false)),
            scroll_handle,
            focus_handle: cx.focus_handle(),
            is_quitting,
            _quit_subscription: quit_subscription,
        };
        if shell.state.orb_visible {
            shell.sync_floating_orb_window(cx);
        }

        cx.spawn(async move |this, cx| {
            let mut tick_ms = 40u64;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(tick_ms))
                    .await;
                let next = this.update(cx, |shell, cx| {
                    shell.poll_live_events(cx);
                    if shell.is_animating_overlay() { 16 } else { 40 }
                });
                match next {
                    Ok(ms) => tick_ms = ms,
                    Err(_) => break,
                }
            }
        })
        .detach();

        shell
    }

    fn render_top_header(&self, palette: VoxPalette, cx: &mut Context<Self>) -> impl IntoElement {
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
        let status_pill_text = format!(
            "{} · {} | {}",
            self.i18n.t(status_key),
            self.state.settings.active_asr_model,
            llm_label
        );
        let locale_short = if self.state.settings.locale.starts_with("en") {
            "EN"
        } else {
            "中文"
        };

        #[cfg(target_os = "macos")]
        let header_left_pad = px(80.0);
        #[cfg(not(target_os = "macos"))]
        let header_left_pad = px(16.0);

        div()
            .w_full()
            .h(px(42.0))
            .flex_shrink_0()
            .pl(header_left_pad)
            .pr(px(14.0))
            .bg(palette.bg_sidebar)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .id("header-brand-home")
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.select_section(NavSection::Dictation);
                                cx.notify();
                            }))
                            .child(render_brand_mark(palette))
                            .child(
                                div()
                                    .text_size(px(typo::BODY))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.fg_primary)
                                    .child(self.i18n.t("app-name")),
                            ),
                    )
                    .child(
                        div()
                            .id("header-status-pill")
                            .h(px(24.0))
                            .px(px(10.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .bg(palette.bg_surface)
                            .hover(|s| s.bg(palette.bg_elevated))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.select_section(NavSection::Models);
                                cx.notify();
                            }))
                            .child(div().w(px(7.0)).h(px(7.0)).rounded_full().bg(status_dot))
                            .child(
                                div()
                                    .text_size(px(typo::CAPTION))
                                    .text_color(palette.fg_secondary)
                                    .child(status_pill_text),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .id("header-locale-pill")
                            .h(px(28.0))
                            .px(px(8.0))
                            .rounded(px(7.0))
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(palette.bg_hover))
                            .text_size(px(typo::CAPTION))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.fg_secondary)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.on_toggle_locale(cx);
                            }))
                            .child(crate::components::render_lucide_icon(
                                "icons/globe.svg",
                                14.0,
                                palette.fg_secondary,
                            ))
                            .child(locale_short),
                    )
                    .child(
                        div()
                            .id("header-theme-toggle")
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded(px(7.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(palette.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.on_toggle_theme(cx);
                            }))
                            .child(render_theme_icon(
                                self.state.settings.theme,
                                palette.fg_secondary,
                            )),
                    ),
            )
    }

    fn render_icon_rail(&self, palette: VoxPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut top_nav = div().flex().flex_col().items_center().gap(px(8.0));
        for section in NavSection::ALL {
            if section == NavSection::Settings {
                continue;
            }
            top_nav = top_nav.child(self.render_rail_button(section, palette, cx));
        }

        div()
            .w(px(60.0))
            .flex_shrink_0()
            .h_full()
            .pt(px(12.0))
            .bg(palette.bg_sidebar)
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .child(top_nav)
            .child(self.render_rail_button(NavSection::Settings, palette, cx))
    }

    fn render_rail_button(
        &self,
        section: NavSection,
        palette: VoxPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.state.active_section == section;
        let icon_color = if active {
            palette.accent
        } else {
            palette.fg_secondary
        };
        div()
            .id(section.title_key())
            .w(px(40.0))
            .h(px(40.0))
            .rounded(px(10.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(if active {
                palette.bg_active
            } else {
                palette.bg_sidebar
            })
            .hover(|s| s.bg(palette.bg_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.select_section(section);
                this.scroll_handle.set_offset(point(px(0.0), px(0.0)));
                cx.notify();
            }))
            .child(render_nav_icon(section, icon_color))
    }

    fn render_content(&self, palette: VoxPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let heading_key = match self.state.active_section {
            NavSection::Dictation => "dictation-title",
            NavSection::Dictionary => "nav-dictionary",
            NavSection::Models => "models-title",
            NavSection::Settings => "settings-title",
        };
        let content_body = match self.state.active_section {
            NavSection::Dictation => {
                crate::views::dictation::render_dictation_view(&self.state, &self.i18n, palette, cx)
                    .into_any_element()
            }
            NavSection::Dictionary => crate::views::dictation::hotwords::render_hotwords_card(
                &self.state,
                &self.i18n,
                palette,
                cx,
            )
            .into_any_element(),
            NavSection::Models => {
                crate::views::models::render_models_view(&self.state, &self.i18n, palette, cx)
                    .into_any_element()
            }
            NavSection::Settings => {
                crate::views::settings::render_settings_view(&self.state, &self.i18n, palette, cx)
                    .into_any_element()
            }
        };

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .overflow_hidden()
            .rounded(px(14.0))
            .flex()
            .flex_col()
            .bg(palette.bg_canvas)
            .child(
                div()
                    .id("workbench-scroll-area")
                    .flex_1()
                    .w_full()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll_handle)
                    .px(px(28.0))
                    .pt(px(22.0))
                    .pb(px(28.0))
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(16.0))
                            .child(
                                div()
                                    .text_size(px(typo::PAGE_TITLE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.fg_primary)
                                    .child(self.i18n.t(heading_key)),
                            )
                            .child(content_body),
                    ),
            )
    }
}

impl Render for WorkbenchShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = VoxPalette::for_preference(self.state.settings.theme);
        div()
            .size_full()
            .overflow_hidden()
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .bg(palette.bg_sidebar)
            .on_key_down(cx.listener(|this, event, _, cx| {
                this.handle_key_down(event, cx);
            }))
            .child(self.render_top_header(palette, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .pr(px(12.0))
                    .pb(px(12.0))
                    .bg(palette.bg_sidebar)
                    .flex()
                    .flex_row()
                    .overflow_hidden()
                    .child(self.render_icon_rail(palette, cx))
                    .child(self.render_content(palette, cx)),
            )
    }
}
