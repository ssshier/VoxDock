use crate::actions::{apply_startup_env_overrides, build_tray_labels};
use crate::overlay::floating_orb::FloatingOrbWindow;
use crate::overlay::{OVERLAY_CMD_NONE, OverlayCapsuleWindow};
use crate::runtime::DesktopRuntime;
use crate::state::{NavSection, WorkbenchState};
use crate::theme::VoxPalette;
use gpui_kit::{
    Context, FocusHandle, Render, ScrollHandle, Subscription, Window, WindowHandle, div, point,
    prelude::*, px,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8};
use std::time::{Duration, Instant};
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
    pub(crate) last_perm_poll: Instant,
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
            last_perm_poll: Instant::now(),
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

    fn render_content(
        &self,
        palette: VoxPalette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
            .flex()
            .flex_col()
            .bg(palette.bg_canvas)
            .child(self.render_main_toolbar(palette, window, cx))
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
                    .pt(px(6.0))
                    .pb(px(32.0))
                    .child(content_body),
            )
    }
}

impl Render for WorkbenchShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = VoxPalette::for_preference(self.state.settings.theme);
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .track_focus(&self.focus_handle)
            .flex()
            .flex_row()
            .bg(palette.bg_canvas)
            .on_key_down(cx.listener(|this, event, _, cx| {
                this.handle_key_down(event, cx);
            }))
            .child(self.render_sidebar(palette, cx))
            .child(self.render_content(palette, window, cx))
            .when(self.state.show_onboarding, |el| {
                el.child(crate::views::onboarding::render_onboarding_overlay(
                    &self.state,
                    &self.i18n,
                    palette,
                    cx,
                ))
            })
    }
}
