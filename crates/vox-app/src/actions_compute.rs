use crate::app_shell::WorkbenchShell;
use gpui_kit::Context;
use std::path::Path;
use vox_core::ComputeBackend;
use vox_models::compute_probe::{normalize_cuda_dir_candidate, normalize_llama_binary_candidate};

impl WorkbenchShell {
    pub fn on_set_preferred_backend(
        &mut self,
        backend: Option<ComputeBackend>,
        cx: &mut Context<Self>,
    ) {
        if self.state.settings.preferred_backend == backend {
            return;
        }
        self.state.settings.preferred_backend = backend;
        self.state.last_error = None;
        self.persist_settings();
        if let Some(ref rt) = self.runtime {
            self.state.is_loading_asr = true;
            rt.restart_worker_and_reload();
        }
        cx.notify();
    }

    pub fn on_paste_llama_server_path(&mut self, cx: &mut Context<Self>) {
        let raw = self
            .runtime
            .as_ref()
            .and_then(|rt| rt.read_clipboard_text())
            .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
            .unwrap_or_default();
        if raw.is_empty() {
            self.state.last_error =
                Some("剪贴板为空，请先复制 llama-server 路径或所在目录".into());
            cx.notify();
            return;
        }
        let Some(resolved) = normalize_llama_binary_candidate(Path::new(&raw)) else {
            self.state.last_error = Some(format!(
                "未在路径中找到 llama-server 可执行文件：{raw}"
            ));
            cx.notify();
            return;
        };
        self.state.settings.llama_server_path = Some(resolved.to_string_lossy().into_owned());
        self.state.last_error = None;
        self.state.refresh_compute_env();
        self.persist_settings();
        if let Some(ref rt) = self.runtime {
            self.state.is_loading_asr = true;
            rt.restart_worker_and_reload();
        }
        cx.notify();
    }

    pub fn on_clear_llama_server_path(&mut self, cx: &mut Context<Self>) {
        self.state.settings.llama_server_path = None;
        self.state.last_error = None;
        self.state.refresh_compute_env();
        self.persist_settings();
        if let Some(ref rt) = self.runtime {
            self.state.is_loading_asr = true;
            rt.restart_worker_and_reload();
        }
        cx.notify();
    }

    pub fn on_paste_cuda_path(&mut self, cx: &mut Context<Self>) {
        let raw = self
            .runtime
            .as_ref()
            .and_then(|rt| rt.read_clipboard_text())
            .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
            .unwrap_or_default();
        if raw.is_empty() {
            self.state.last_error =
                Some("剪贴板为空，请先复制 CUDA 目录路径（如 CUDA\\v12.6\\bin）".into());
            cx.notify();
            return;
        }
        let Some(resolved) = normalize_cuda_dir_candidate(Path::new(&raw)) else {
            self.state.last_error = Some(format!("CUDA 目录不存在：{raw}"));
            cx.notify();
            return;
        };
        self.state.settings.cuda_path = Some(resolved.to_string_lossy().into_owned());
        self.state.last_error = None;
        self.state.refresh_compute_env();
        self.persist_settings();
        if let Some(ref rt) = self.runtime {
            self.state.is_loading_asr = true;
            rt.restart_worker_and_reload();
        }
        cx.notify();
    }

    pub fn on_clear_cuda_path(&mut self, cx: &mut Context<Self>) {
        self.state.settings.cuda_path = None;
        self.state.last_error = None;
        self.state.refresh_compute_env();
        self.persist_settings();
        if let Some(ref rt) = self.runtime {
            self.state.is_loading_asr = true;
            rt.restart_worker_and_reload();
        }
        cx.notify();
    }

    pub fn on_recheck_compute_env(&mut self, cx: &mut Context<Self>) {
        self.state.refresh_compute_env();
        cx.notify();
    }
}
