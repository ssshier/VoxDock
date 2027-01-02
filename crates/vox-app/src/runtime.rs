use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::broadcast;
use vox_core::{AppSettings, HotwordEntry, VoxResult};
use vox_engine::dictation::{
    CpalRecorderFactory, DictationEvent, DictationState, LiveDictationController,
};
use vox_engine::{EngineEvent, VoxEngine};
use vox_os::{ClipboardBackend, HotkeyTrigger, SystemClipboard, default_paste_simulator};
use vox_store::DictationRecord;

/// Background async engine runtime owned by the desktop shell so `render()` stays strictly
/// non-blocking (UDF discipline).
pub struct DesktopRuntime {
    rt: Runtime,
    engine: Arc<VoxEngine>,
    controller: Arc<LiveDictationController>,
    events: broadcast::Receiver<EngineEvent>,
    shut_down: AtomicBool,
}

impl DesktopRuntime {
    pub fn start() -> VoxResult<Self> {
        let rt = Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("vox-engine-rt")
            .enable_all()
            .build()
            .map_err(|err| {
                vox_core::VoxError::new(
                    vox_core::VoxErrorKind::Io,
                    format!("failed to create engine runtime: {err}"),
                )
            })?;

        let engine = Arc::new(VoxEngine::open_default()?);
        let events = engine.subscribe();
        let clipboard: Arc<dyn ClipboardBackend> = Arc::new(SystemClipboard);
        let paster = Arc::from(default_paste_simulator());
        let controller = Arc::new(LiveDictationController::new(
            Arc::clone(&engine),
            Arc::new(CpalRecorderFactory),
            clipboard,
            paster,
        ));

        Ok(Self {
            rt,
            engine,
            controller,
            events,
            shut_down: AtomicBool::new(false),
        })
    }

    pub fn settings(&self) -> AppSettings {
        self.engine.settings()
    }

    pub fn data_dir(&self) -> PathBuf {
        self.engine.data_dir().clone()
    }

    pub fn update_settings(&self, next: AppSettings) -> VoxResult<()> {
        self.engine.update_settings(next)?;
        self.controller.sync_mode();
        Ok(())
    }

    pub fn dispatch_hotkey(&self, trigger: HotkeyTrigger) {
        let ev = match trigger {
            HotkeyTrigger::Pressed => DictationEvent::HotkeyPressed,
            HotkeyTrigger::Released => DictationEvent::HotkeyReleased,
        };
        let _guard = self.rt.enter();
        self.controller.handle_event(ev);
    }

    /// Manual start/stop trigger for Workbench buttons and System Tray menu items.
    pub fn toggle_dictation_manual(&self) {
        let _guard = self.rt.enter();
        match self.controller.current_state() {
            DictationState::Idle => self.controller.handle_event(DictationEvent::HotkeyPressed),
            DictationState::Listening => match self.engine.settings().dictation_mode {
                vox_core::DictationMode::PushToTalk => {
                    self.controller.handle_event(DictationEvent::HotkeyReleased);
                }
                vox_core::DictationMode::Toggle => {
                    self.controller.handle_event(DictationEvent::HotkeyPressed);
                }
            },
            DictationState::Transcribing | DictationState::Injecting => {
                self.controller.handle_event(DictationEvent::Cancel);
            }
        }
    }

    pub fn cancel_dictation(&self) {
        let _guard = self.rt.enter();
        self.controller.handle_event(DictationEvent::Cancel);
    }

    pub fn reload_active_asr(&self) {
        let engine = Arc::clone(&self.engine);
        self.rt.spawn(async move {
            if let Err(err) = engine.reload_active_asr().await {
                tracing::warn!("ASR model reload failed: {}", err.message);
            }
        });
    }

    pub fn download_model(&self, model_id: String) {
        let engine = Arc::clone(&self.engine);
        self.rt.spawn(async move {
            if let Err(err) = engine.download_model(&model_id).await {
                tracing::warn!("model download failed for {model_id}: {}", err.message);
            }
        });
    }

    pub fn ping_worker(&self) {
        let engine = Arc::clone(&self.engine);
        self.rt.spawn(async move {
            if let Err(err) = engine.ping_worker().await {
                tracing::warn!("worker ping failed: {}", err.message);
            }
        });
    }

    pub fn list_history(&self, limit: usize) -> Vec<DictationRecord> {
        self.engine.list_history(limit).unwrap_or_default()
    }

    pub fn delete_history(&self, id: &str) -> bool {
        self.engine.delete_history(id).unwrap_or(false)
    }

    pub fn copy_to_clipboard(&self, text: &str) -> VoxResult<()> {
        SystemClipboard.write_text(text)
    }

    pub fn read_clipboard_text(&self) -> Option<String> {
        SystemClipboard.read_text().ok().flatten()
    }

    pub fn drain_events(&mut self) -> Vec<EngineEvent> {
        let mut out = Vec::new();
        loop {
            match self.events.try_recv() {
                Ok(ev) => out.push(ev),
                Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
        out
    }

    pub fn list_hotwords(&self) -> Vec<HotwordEntry> {
        self.engine.list_hotwords().unwrap_or_default()
    }

    pub fn upsert_hotword(&self, entry: &HotwordEntry) -> VoxResult<()> {
        self.engine.upsert_hotword(entry)
    }

    pub fn delete_hotword(&self, id: &str) -> bool {
        self.engine.delete_hotword(id).unwrap_or(false)
    }

    pub fn reload_active_llm(&self) {
        let engine = Arc::clone(&self.engine);
        self.rt.spawn(async move {
            if let Err(err) = engine.reload_active_llm().await {
                tracing::warn!("local LLM reload failed: {}", err.message);
            }
        });
    }

    pub fn restart_worker_and_reload(&self) {
        let engine = Arc::clone(&self.engine);
        self.rt.spawn(async move {
            if let Err(err) = engine.restart_worker_and_reload().await {
                tracing::warn!("worker restart & reload failed: {}", err.message);
            }
        });
    }

    /// Idempotent, bounded-time graceful shutdown: stops audio capture and terminates
    /// the isolated inference worker without hanging.
    pub fn shutdown(&mut self) {
        if self.shut_down.swap(true, Ordering::AcqRel) {
            return;
        }
        {
            let _guard = self.rt.enter();
            self.controller.handle_event(DictationEvent::Cancel);
        }
        let engine = Arc::clone(&self.engine);
        self.rt.block_on(async move {
            let _ = tokio::time::timeout(Duration::from_millis(1200), engine.shutdown()).await;
        });
    }
}

impl Drop for DesktopRuntime {
    fn drop(&mut self) {
        self.shutdown();
    }
}
