use crate::app_shell::WorkbenchShell;
use gpui_kit::Context;
use vox_core::HotwordEntry;

impl WorkbenchShell {
    pub fn on_add_hotword_from_clipboard(&mut self, cx: &mut Context<Self>) {
        let Some(ref rt) = self.runtime else {
            return;
        };
        let Some(raw) = rt.read_clipboard_text() else {
            return;
        };
        let phrase = raw.trim().to_string();
        if phrase.is_empty() {
            return;
        }
        let entry = HotwordEntry {
            id: uuid::Uuid::new_v4().to_string(),
            phrase,
            weight: 10,
            category: Some("custom".into()),
        };
        if let Err(err) = rt.upsert_hotword(&entry) {
            self.state.last_error = Some(err.message);
        } else {
            self.state.hotwords = rt.list_hotwords();
            self.state.last_error = None;
        }
        cx.notify();
    }

    pub fn on_delete_hotword(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(ref rt) = self.runtime
            && rt.delete_hotword(id)
        {
            self.state.hotwords = rt.list_hotwords();
            cx.notify();
        }
    }

    pub fn on_toggle_floating_orb(&mut self, cx: &mut Context<Self>) {
        self.state.orb_visible = !self.state.orb_visible;
        self.sync_floating_orb_window(cx);
        cx.notify();
    }
}
