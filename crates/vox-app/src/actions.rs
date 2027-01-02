use crate::app_shell::WorkbenchShell;
use crate::state::{NavSection, WorkbenchState};
use gpui_kit::{Context, KeyDownEvent};
use vox_core::{DictationMode, ThemePreference};
use vox_i18n::{I18n, Locale};
use vox_os::{PermissionTarget, TrayLabels, open_permission_settings};

pub(crate) fn apply_startup_env_overrides(state: &mut WorkbenchState) {
    if let Ok(sec) = std::env::var("VOXDOCK_INITIAL_SECTION") {
        match sec.trim().to_ascii_lowercase().as_str() {
            "dictation" | "home" => state.select_section(NavSection::Dictation),
            "dictionary" | "hotwords" => state.select_section(NavSection::Dictionary),
            "models" | "model" => state.select_section(NavSection::Models),
            "settings" => state.select_section(NavSection::Settings),
            _ => {}
        }
    }
    if let Ok(theme) = std::env::var("VOXDOCK_INITIAL_THEME") {
        match theme.trim().to_ascii_lowercase().as_str() {
            "light" => state.settings.theme = ThemePreference::Light,
            "dark" => state.settings.theme = ThemePreference::Dark,
            _ => {}
        }
    }
    if std::env::var("VOXDOCK_INITIAL_ORB")
        .map(|v| v.trim() == "1" || v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        state.orb_visible = true;
    }
    if std::env::var("VOXDOCK_SHOW_ONBOARDING")
        .map(|v| v.trim() == "1" || v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        state.show_onboarding = true;
    }
    if std::env::var("VOXDOCK_SKIP_ONBOARDING")
        .map(|v| v.trim() == "1" || v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        state.show_onboarding = false;
    }
}

pub(crate) fn build_tray_labels(i18n: &I18n) -> TrayLabels {
    TrayLabels {
        tooltip: i18n.t("app-name"),
        show_workbench: i18n.t("tray-show-workbench"),
        toggle_dictation: i18n.t("tray-toggle-dictation"),
        mode_ptt: i18n.t("dictation-mode-ptt"),
        mode_toggle: i18n.t("dictation-mode-toggle"),
        quit: i18n.t("tray-quit"),
    }
}

impl WorkbenchShell {
    pub(crate) fn handle_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            if self.state.show_onboarding {
                self.on_skip_onboarding(cx);
                return;
            }
            if self.state.is_overlay_active() {
                self.on_cancel_dictation(cx);
                return;
            }
        }
        let primary_mod = event.keystroke.modifiers.platform || event.keystroke.modifiers.control;
        if primary_mod {
            if key.eq_ignore_ascii_case("q") {
                self.request_quit(cx);
                return;
            }
            if key.eq_ignore_ascii_case("w") {
                cx.foreground_executor()
                    .spawn(async {
                        vox_os::hide_main_window();
                    })
                    .detach();
                return;
            }
            if self.state.show_onboarding {
                return;
            }
            let section = match key {
                "1" => Some(NavSection::Dictation),
                "2" => Some(NavSection::Dictionary),
                "3" => Some(NavSection::Models),
                "4" | "," => Some(NavSection::Settings),
                _ => None,
            };
            if let Some(sec) = section {
                self.state.select_section(sec);
                cx.notify();
            }
        }
    }

    pub(crate) fn persist_settings(&mut self) {
        if let Some(ref rt) = self.runtime
            && let Err(err) = rt.update_settings(self.state.settings.clone())
        {
            self.state.last_error = Some(err.message);
        }
    }

    pub fn on_toggle_dictation(&mut self, cx: &mut Context<Self>) {
        if let Some(ref rt) = self.runtime {
            rt.toggle_dictation_manual();
        }
        cx.notify();
    }

    pub fn on_cancel_dictation(&mut self, cx: &mut Context<Self>) {
        if let Some(ref rt) = self.runtime {
            rt.cancel_dictation();
        }
        cx.notify();
    }

    pub fn on_set_dictation_mode(&mut self, mode: DictationMode, cx: &mut Context<Self>) {
        self.state.set_dictation_mode(mode);
        self.persist_settings();
        cx.notify();
    }

    pub fn on_toggle_auto_paste(&mut self, cx: &mut Context<Self>) {
        self.state.toggle_auto_paste();
        self.persist_settings();
        cx.notify();
    }

    pub fn on_rebind_hotkey(&mut self, shortcut: &str, cx: &mut Context<Self>) {
        if let Some(ref mut hk) = self.hotkeys {
            match hk.rebind(shortcut) {
                Ok(_) => {
                    self.state.hotkey_registered = true;
                    self.state.settings.dictation_hotkey = shortcut.to_string();
                    self.state.last_error = None;
                    self.persist_settings();
                }
                Err(err) => {
                    self.state.last_error = Some(err.message);
                }
            }
        } else {
            self.state.settings.dictation_hotkey = shortcut.to_string();
            self.persist_settings();
        }
        cx.notify();
    }

    pub fn on_copy_text(&mut self, text: &str) {
        if let Some(ref rt) = self.runtime {
            let _ = rt.copy_to_clipboard(text);
        }
    }

    pub fn on_delete_history(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(ref rt) = self.runtime
            && rt.delete_history(id)
        {
            self.state.history = rt.list_history(20);
        }
        cx.notify();
    }

    pub fn on_recheck_permissions(&mut self, cx: &mut Context<Self>) {
        self.state.refresh_permissions();
        cx.notify();
    }

    pub fn on_open_permission_settings(&mut self, target: PermissionTarget) {
        if let Err(err) = open_permission_settings(target) {
            self.state.last_error = Some(err.message);
        }
    }

    pub fn on_select_asr_model(&mut self, model_id: &str, cx: &mut Context<Self>) {
        self.state.settings.active_asr_model = model_id.to_string();
        self.state.settings.asr_weights_dir = if model_id == "mock-asr" {
            None
        } else {
            Some(
                vox_engine::paths::default_model_dir(&self.state.data_dir, model_id)
                    .to_string_lossy()
                    .into_owned(),
            )
        };
        self.persist_settings();
        self.state.refresh_weights_inspection();
        if let Some(ref rt) = self.runtime {
            self.state.is_loading_asr = true;
            rt.reload_active_asr();
        }
        cx.notify();
    }

    pub fn on_reload_active_asr(&mut self, cx: &mut Context<Self>) {
        self.state.refresh_weights_inspection();
        if let Some(ref rt) = self.runtime {
            self.state.is_loading_asr = true;
            rt.reload_active_asr();
        }
        cx.notify();
    }

    pub fn on_download_model(&mut self, model_id: &str, cx: &mut Context<Self>) {
        if self.state.is_downloading(model_id) {
            return;
        }
        if let Some(ref rt) = self.runtime {
            self.state.last_error = None;
            self.state.active_downloads.insert(
                model_id.to_string(),
                vox_models::downloader::DownloadProgress {
                    model_id: model_id.to_string(),
                    file_name: String::new(),
                    downloaded_bytes: 0,
                    total_bytes: None,
                    ratio: 0.0,
                },
            );
            rt.download_model(model_id.to_string());
        }
        cx.notify();
    }

    pub fn on_toggle_locale(&mut self, cx: &mut Context<Self>) {
        self.state.toggle_locale();
        self.i18n = I18n::new(Locale::parse(&self.state.settings.locale));
        self.persist_settings();
        cx.notify();
    }

    pub fn on_toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.state.toggle_theme();
        self.persist_settings();
        cx.notify();
    }

    /// Cleans up floating windows, system tray, global hotkeys, audio streams,
    /// and isolated worker subprocesses before terminating the desktop process.
    pub fn prepare_for_quit(&mut self, cx: &mut Context<Self>) {
        self.is_quitting
            .store(true, std::sync::atomic::Ordering::Release);
        if let Some(handle) = self.overlay_window.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
        if let Some(handle) = self.orb_window.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
        self.tray = None;
        self.hotkeys = None;
        if let Some(ref mut rt) = self.runtime {
            rt.shutdown();
        }
    }

    pub fn request_quit(&mut self, cx: &mut Context<Self>) {
        self.prepare_for_quit(cx);
        cx.quit();
    }
}
