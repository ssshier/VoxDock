use crate::app_shell::WorkbenchShell;
use crate::overlay::floating_orb::{FloatingOrbWindow, OrbSnapshot, floating_orb_window_options};
use crate::overlay::{
    OVERLAY_CMD_CANCEL, OVERLAY_CMD_NONE, OVERLAY_CMD_STOP, OverlayCapsuleWindow, OverlaySnapshot,
    overlay_window_options,
};
use crate::runtime::DesktopRuntime;
use gpui_kit::{AppContext, Context};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use vox_engine::dictation::DictationState;
use vox_os::{SystemTrayHost, TrayAction};

impl WorkbenchShell {
    pub(crate) fn poll_live_events(&mut self, cx: &mut Context<Self>) {
        let mut dirty = false;

        match self.overlay_cmd.swap(OVERLAY_CMD_NONE, Ordering::AcqRel) {
            OVERLAY_CMD_STOP => {
                vox_os::resign_popup_key_focus();
                self.on_toggle_dictation(cx);
                dirty = true;
            }
            OVERLAY_CMD_CANCEL => {
                vox_os::resign_popup_key_focus();
                self.on_cancel_dictation(cx);
                dirty = true;
            }
            _ => {}
        }

        if self.orb_trigger_flag.swap(false, Ordering::AcqRel) {
            vox_os::resign_popup_key_focus();
            self.on_toggle_dictation(cx);
            dirty = true;
        }

        if let Some(ref hk) = self.hotkeys {
            for ev in hk.drain_workflow_events() {
                vox_os::capture_foreground_window();
                if let Some(ref rt) = self.runtime {
                    rt.dispatch_hotkey(ev.trigger);
                }
                dirty = true;
            }
        }

        let tray_actions = self
            .tray
            .as_ref()
            .map(SystemTrayHost::drain_actions)
            .unwrap_or_default();
        for action in tray_actions {
            match action {
                TrayAction::ShowWorkbench => {
                    cx.activate(true);
                    cx.foreground_executor()
                        .spawn(async {
                            vox_os::show_main_window();
                        })
                        .detach();
                }
                TrayAction::ToggleDictation => self.on_toggle_dictation(cx),
                TrayAction::SwitchMode(mode) => self.on_set_dictation_mode(mode, cx),
                TrayAction::Quit => {
                    self.request_quit(cx);
                    return;
                }
            }
            dirty = true;
        }

        if let Some(until) = self.overlay_flash_until
            && Instant::now() >= until
        {
            self.overlay_flash_until = None;
            dirty = true;
        }

        let should_poll_perms = (self.state.show_onboarding
            && self.state.onboarding_step == crate::state::OnboardingStep::Permissions)
            || self.state.active_section == crate::state::NavSection::Settings;
        if should_poll_perms && self.last_perm_poll.elapsed() >= Duration::from_secs(1) {
            self.last_perm_poll = Instant::now();
            let before = self.state.permissions.clone();
            self.state.refresh_permissions();
            if self.state.permissions != before {
                dirty = true;
            }
        }

        let events = self
            .runtime
            .as_mut()
            .map(DesktopRuntime::drain_events)
            .unwrap_or_default();
        let mut reload_history = false;
        let mut llm_download_succeeded = false;
        for ev in events {
            if matches!(ev, vox_engine::EngineEvent::DictationCompleted { .. }) {
                self.overlay_flash_until = Some(Instant::now() + Duration::from_millis(650));
            }
            if let vox_engine::EngineEvent::ModelDownloadFinished {
                ref model_id,
                target_dir: Some(_),
                error: None,
            } = ev
                && self.state.settings.polish.enabled
                && self.state.settings.active_llm_model == *model_id
                && vox_models::manifest::ModelManifest::bundled()
                    .ok()
                    .and_then(|m| m.find(model_id).map(|s| s.kind))
                    == Some(vox_core::ModelKind::Llm)
            {
                llm_download_succeeded = true;
            }
            if self.state.apply_engine_event(ev) {
                reload_history = true;
            }
            dirty = true;
        }

        if llm_download_succeeded && let Some(ref rt) = self.runtime {
            rt.reload_active_llm();
        }

        if reload_history && let Some(ref rt) = self.runtime {
            self.state.history = rt.list_history(20);
        }

        if dirty {
            self.sync_overlay_window(cx);
            self.sync_floating_orb_window(cx);
            if let Some(ref tray) = self.tray {
                tray.set_tooltip(&self.current_status_label());
            }
            cx.notify();
        } else {
            self.tick_active_animations(cx);
        }
    }

    pub(crate) fn is_animating_overlay(&self) -> bool {
        self.should_show_overlay() || (self.state.orb_visible && self.state.is_overlay_active())
    }

    fn tick_active_animations(&mut self, cx: &mut Context<Self>) {
        if self.should_show_overlay()
            && let Some(handle) = self.overlay_window
        {
            let _ = handle.update(cx, |view, _, cx| {
                view.tick_animation();
                cx.notify();
            });
        }
        if self.state.orb_visible
            && self.state.is_overlay_active()
            && let Some(handle) = self.orb_window
        {
            let _ = handle.update(cx, |view, _, cx| {
                view.tick_animation();
                cx.notify();
            });
        }
    }

    pub(crate) fn current_status_label(&self) -> String {
        match self.state.dictation_state {
            DictationState::Idle => self.i18n.t("status-ready"),
            DictationState::Listening => self.i18n.t("status-listening"),
            DictationState::Transcribing => {
                if self.state.settings.polish.enabled {
                    self.i18n.t("status-polishing")
                } else {
                    self.i18n.t("status-transcribing")
                }
            }
            DictationState::Injecting => self.i18n.t("status-injecting"),
        }
    }

    pub(crate) fn should_show_overlay(&self) -> bool {
        self.state.is_overlay_active() || self.overlay_flash_until.is_some()
    }

    pub(crate) fn build_overlay_snapshot(&self) -> OverlaySnapshot {
        OverlaySnapshot {
            state: self.state.dictation_state,
            is_completed_flash: self.overlay_flash_until.is_some(),
            levels: self.state.waveform_bars.clone(),
        }
    }

    pub(crate) fn sync_overlay_window(&mut self, cx: &mut Context<Self>) {
        if self.should_show_overlay() {
            let snapshot = self.build_overlay_snapshot();

            if let Some(handle) = self.overlay_window {
                let updated = handle.update(cx, |view, _, cx| {
                    view.update_snapshot(snapshot.clone());
                    cx.notify();
                });
                if updated.is_ok() {
                    return;
                }
                self.overlay_window = None;
            }

            if self.overlay_opening {
                return;
            }
            self.overlay_opening = true;
            vox_os::capture_foreground_window();
            let display_bounds = cx.primary_display().map(|d| d.bounds());
            let opts = overlay_window_options(display_bounds);
            let cmd = Arc::clone(&self.overlay_cmd);
            let open_task = cx.open_window(opts, |_, cx| {
                cx.new(|_| OverlayCapsuleWindow::new(snapshot, cmd))
            });
            cx.spawn(async move |this, cx| {
                let res = open_task.await;
                let mut should_style = false;
                let _ = this.update(cx, |shell, cx| {
                    shell.overlay_opening = false;
                    if let Ok(handle) = res {
                        if shell.should_show_overlay() {
                            shell.overlay_window = Some(handle);
                            should_style = true;
                        } else {
                            vox_os::resign_popup_key_focus();
                            let _ = handle.update(cx, |_, window, _| {
                                window.remove_window();
                            });
                        }
                    }
                });
                if should_style {
                    vox_os::apply_borderless_popup_chrome();
                }
            })
            .detach();
        } else if let Some(handle) = self.overlay_window.take() {
            vox_os::resign_popup_key_focus();
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
    }

    pub(crate) fn sync_floating_orb_window(&mut self, cx: &mut Context<Self>) {
        let snapshot = OrbSnapshot {
            state: self.state.dictation_state,
            levels: self.state.waveform_bars.clone(),
        };
        if self.state.orb_visible {
            if let Some(handle) = self.orb_window {
                let updated = handle.update(cx, |view, _, cx| {
                    view.update_snapshot(snapshot.clone());
                    cx.notify();
                });
                if updated.is_ok() {
                    return;
                }
                self.orb_window = None;
            }
            if self.orb_opening {
                return;
            }
            self.orb_opening = true;
            vox_os::capture_foreground_window();
            let opts = floating_orb_window_options(cx.primary_display().map(|d| d.bounds()));
            let flag = Arc::clone(&self.orb_trigger_flag);
            let open_task = cx.open_window(opts, move |_, cx| {
                cx.new(|_| FloatingOrbWindow::new(snapshot, flag))
            });
            cx.spawn(async move |this, cx| {
                let res = open_task.await;
                let mut should_style = false;
                let _ = this.update(cx, |shell, cx| {
                    shell.orb_opening = false;
                    if let Ok(handle) = res {
                        if shell.state.orb_visible {
                            shell.orb_window = Some(handle);
                            should_style = true;
                        } else {
                            let _ = handle.update(cx, |_, window, _| window.remove_window());
                        }
                    }
                });
                if should_style {
                    vox_os::apply_borderless_popup_chrome();
                }
            })
            .detach();
        } else if let Some(handle) = self.orb_window.take() {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
    }
}
