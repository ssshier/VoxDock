use crate::app_shell::WorkbenchShell;
use crate::state::OnboardingStep;
use gpui_kit::Context;
use vox_os::{
    PermissionTarget, open_drag_permission_setup, request_permission, reveal_app_in_finder,
};

impl WorkbenchShell {
    pub fn on_open_onboarding(&mut self, cx: &mut Context<Self>) {
        self.state.refresh_permissions();
        self.state.refresh_weights_inspection();
        self.state.onboarding_step = OnboardingStep::Welcome;
        self.state.show_onboarding = true;
        cx.notify();
    }

    pub fn on_skip_onboarding(&mut self, cx: &mut Context<Self>) {
        self.state.show_onboarding = false;
        if !self.state.settings.onboarding_completed {
            self.state.settings.onboarding_completed = true;
            self.persist_settings();
        }
        cx.notify();
    }

    pub fn on_onboarding_step(&mut self, step: OnboardingStep, cx: &mut Context<Self>) {
        if step == OnboardingStep::Permissions {
            self.state.refresh_permissions();
        } else if matches!(step, OnboardingStep::Models | OnboardingStep::Polish) {
            self.state.refresh_weights_inspection();
        }
        self.state.onboarding_step = step;
        cx.notify();
    }

    pub fn on_onboarding_next(&mut self, cx: &mut Context<Self>) {
        match self.state.onboarding_step.next() {
            Some(next) => self.on_onboarding_step(next, cx),
            None => self.on_skip_onboarding(cx),
        }
    }

    pub fn on_onboarding_prev(&mut self, cx: &mut Context<Self>) {
        if let Some(prev) = self.state.onboarding_step.prev() {
            self.on_onboarding_step(prev, cx);
        }
    }

    pub fn on_request_permission(&mut self, target: PermissionTarget, cx: &mut Context<Self>) {
        if let Err(err) = request_permission(target) {
            self.state.last_error = Some(err.message);
        }
        self.state.refresh_permissions();
        cx.notify();
    }

    pub fn on_reveal_app_in_finder(&mut self, cx: &mut Context<Self>) {
        if let Err(err) = reveal_app_in_finder() {
            self.state.last_error = Some(err.message);
            cx.notify();
        }
    }

    pub fn on_open_drag_permission_setup(
        &mut self,
        target: PermissionTarget,
        cx: &mut Context<Self>,
    ) {
        if let Err(err) = open_drag_permission_setup(target) {
            self.state.last_error = Some(err.message);
            cx.notify();
        }
    }
}
