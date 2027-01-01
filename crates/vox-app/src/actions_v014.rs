use crate::app_shell::WorkbenchShell;
use gpui_kit::Context;

impl WorkbenchShell {
    pub fn on_toggle_polish_enabled(&mut self, cx: &mut Context<Self>) {
        self.state.settings.polish.enabled = !self.state.settings.polish.enabled;
        if !self.state.settings.polish.enabled {
            self.state.last_polish = None;
        }
        self.persist_settings();
        if self.state.settings.polish.enabled
            && let Some(ref rt) = self.runtime
        {
            rt.reload_active_llm();
        }
        cx.notify();
    }

    pub fn on_select_llm_model(&mut self, model_id: &str, cx: &mut Context<Self>) {
        self.state.settings.active_llm_model = model_id.to_string();
        self.state.settings.llm_weights_dir = Some(
            vox_engine::paths::default_model_dir(&self.state.data_dir, model_id)
                .to_string_lossy()
                .into_owned(),
        );
        self.state.refresh_llm_inspection();
        self.persist_settings();
        if self.state.settings.polish.enabled
            && let Some(ref rt) = self.runtime
        {
            rt.reload_active_llm();
        }
        cx.notify();
    }
}
