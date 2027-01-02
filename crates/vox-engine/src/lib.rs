pub mod dictation;
pub mod models;
pub mod paths;
pub mod polish;
pub mod rules;
pub mod supervisor;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use supervisor::WorkerSupervisor;
use tokio::sync::broadcast;
use vox_audio::vad::{VadConfig, trim_silence};
use vox_core::{
    AppSettings, AsrRequest, AsrResult, ComputeBackend, LevelMeter, ModelKind, PcmBuffer,
    PolishResult, VoxError, VoxErrorKind, VoxResult, WorkerRequest, WorkerResponse,
};
use vox_models::downloader::DownloadProgress;
use vox_os::{ClipboardBackend, ClipboardGuard, PasteSimulator};
use vox_store::{DictationRecord, VoxStore};

#[derive(Debug, Clone)]
pub struct VoxEngineConfig {
    pub worker_binary: PathBuf,
    pub data_dir: PathBuf,
    pub settings: AppSettings,
}

impl VoxEngineConfig {
    pub fn from_defaults() -> Self {
        let data_dir = paths::default_data_dir();
        let settings_path = paths::settings_file_path(&data_dir);
        let settings = AppSettings::load_from_file(&settings_path).unwrap_or_default();
        Self {
            worker_binary: paths::resolve_worker_binary(),
            data_dir,
            settings,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelLoadStatus {
    pub kind: ModelKind,
    pub model_id: String,
    pub loaded: bool,
    pub backend: ComputeBackend,
    pub runtime_label: Option<String>,
    pub weights_dir: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    DictationStateChanged(dictation::DictationState),
    AudioLevel { meter: LevelMeter, elapsed_ms: u64 },
    DictationCompleted {
        text: String,
        elapsed_ms: u64,
        model_id: String,
        injected: bool,
    },
    DictationError { message: String },
    ModelStatusChanged(ModelLoadStatus),
    ModelDownloadProgress(DownloadProgress),
    ModelDownloadFinished {
        model_id: String,
        target_dir: Option<PathBuf>,
        error: Option<String>,
    },
    WorkerRestarted,
    PolishCompleted {
        result: PolishResult,
    },
}

pub struct VoxEngine {
    /// Dedicated worker for TinyASR & Local LLM correction.
    pub(crate) supervisor: WorkerSupervisor,
    store: Arc<Mutex<VoxStore>>,
    pub(crate) data_dir: PathBuf,
    settings: Mutex<AppSettings>,
    pub(crate) loaded_asr: Mutex<Option<(String, Option<String>)>>,
    pub(crate) loaded_llm: Mutex<Option<(String, Option<String>)>>,
    pub(crate) in_flight_downloads: Mutex<HashSet<String>>,
    pub(crate) events: broadcast::Sender<EngineEvent>,
}

impl VoxEngine {
    pub fn new(config: VoxEngineConfig, store: VoxStore) -> Self {
        let (events, _) = broadcast::channel(512);
        let supervisor = WorkerSupervisor::new(config.worker_binary);
        supervisor.set_runtime_env(
            config.settings.llama_server_path.clone(),
            config.settings.cuda_path.clone(),
        );
        Self {
            supervisor,
            store: Arc::new(Mutex::new(store)),
            data_dir: config.data_dir,
            settings: Mutex::new(config.settings),
            loaded_asr: Mutex::new(None),
            loaded_llm: Mutex::new(None),
            in_flight_downloads: Mutex::new(HashSet::new()),
            events,
        }
    }

    pub fn open_default() -> VoxResult<Self> {
        let config = VoxEngineConfig::from_defaults();
        let db_path = paths::database_file_path(&config.data_dir);
        let store = VoxStore::open(&db_path)?;
        Ok(Self::new(config, store))
    }

    pub fn subscribe(&self) -> broadcast::Receiver<EngineEvent> {
        self.events.subscribe()
    }

    pub(crate) fn emit(&self, event: EngineEvent) {
        let _ = self.events.send(event);
    }

    pub fn data_dir(&self) -> &PathBuf {
        &self.data_dir
    }

    pub fn settings(&self) -> AppSettings {
        self.settings
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn update_settings(&self, next: AppSettings) -> VoxResult<()> {
        let settings_path = paths::settings_file_path(&self.data_dir);
        next.save_to_file(&settings_path)?;
        self.supervisor
            .set_runtime_env(next.llama_server_path.clone(), next.cuda_path.clone());
        if let Ok(mut guard) = self.settings.lock() {
            *guard = next;
        }
        Ok(())
    }

    /// Atomically updates and persists settings under the settings lock so concurrent
    /// downloads finishing at the same time never overwrite each other's active model fields.
    /// Skips disk I/O when `mutate` returns `false` (no settings changed).
    pub(crate) fn mutate_settings(
        &self,
        mutate: impl FnOnce(&mut AppSettings) -> bool,
    ) -> VoxResult<bool> {
        let settings_path = paths::settings_file_path(&self.data_dir);
        let mut guard = self
            .settings
            .lock()
            .map_err(|_| VoxError::new(VoxErrorKind::Io, "settings mutex poisoned"))?;
        if !mutate(&mut guard) {
            return Ok(false);
        }
        guard.save_to_file(&settings_path)?;
        self.supervisor
            .set_runtime_env(guard.llama_server_path.clone(), guard.cuda_path.clone());
        Ok(true)
    }

    /// Restarts `vox-worker` so updated compute backend or runtime path settings take effect,
    /// then reloads the active ASR (and LLM if polish is enabled).
    pub async fn restart_worker_and_reload(&self) -> VoxResult<()> {
        self.clear_loaded_models();
        self.supervisor.shutdown().await;
        self.emit(EngineEvent::WorkerRestarted);
        let asr_res = self.reload_active_asr().await;
        if self.settings().polish.enabled {
            let _ = self.reload_active_llm().await;
        }
        asr_res
    }

    pub async fn ping_worker(&self) -> VoxResult<WorkerResponse> {
        self.supervisor.send(WorkerRequest::Ping).await
    }

    /// Runs the full offline dictation pipeline with default zero-delay restore (used by tests).
    pub async fn process_dictation_audio(
        &self,
        model_id: &str,
        raw_16k_audio: PcmBuffer,
        clipboard: &dyn ClipboardBackend,
        paster: &dyn PasteSimulator,
    ) -> VoxResult<AsrResult> {
        self.process_dictation_audio_with_options(model_id, raw_16k_audio, clipboard, paster, true, 0)
            .await
    }

    pub async fn process_dictation_audio_with_options(
        &self,
        model_id: &str,
        raw_16k_audio: PcmBuffer,
        clipboard: &dyn ClipboardBackend,
        paster: &dyn PasteSimulator,
        auto_paste: bool,
        restore_delay_ms: u64,
    ) -> VoxResult<AsrResult> {
        let raw_samples = raw_16k_audio.samples.len();
        let (peak, rms) = audio_stats(&raw_16k_audio.samples);
        let trimmed = trim_silence(&raw_16k_audio, VadConfig::default());
        tracing::info!(
            "dictation audio captured: model={}, raw_samples={}, trimmed_samples={}, peak={:.4}, rms={:.4}",
            model_id,
            raw_samples,
            trimmed.samples.len(),
            peak,
            rms
        );
        if trimmed.samples.is_empty() {
            if raw_samples == 0 || peak < 1e-6 {
                let msg = "未采集到麦克风声音（音频全静音），请检查系统麦克风权限或默认输入设备"
                    .to_string();
                tracing::warn!("{msg}");
                self.emit(EngineEvent::DictationError { message: msg });
            } else {
                tracing::info!("dictation audio below VAD threshold, ignoring");
            }
            return Ok(AsrResult {
                text: String::new(),
                detected_language: None,
                segments: vec![],
                elapsed_ms: 0,
            });
        }

        let duration_ms = trimmed.duration_ms();
        let hotwords: Vec<String> = self
            .list_hotwords()
            .unwrap_or_default()
            .into_iter()
            .map(|h| h.phrase)
            .collect();
        let resp = self
            .supervisor
            .send(WorkerRequest::Transcribe {
                request: AsrRequest {
                    model_id: model_id.to_string(),
                    language: None,
                    hotwords,
                    timestamps: false,
                },
                audio: trimmed,
            })
            .await?;

        let mut result = match resp {
            WorkerResponse::Transcribed { result } => result,
            WorkerResponse::Error { error } => return Err(error),
            other => {
                return Err(VoxError::new(
                    VoxErrorKind::WorkerCrashed,
                    format!("unexpected worker response: {other:?}"),
                ));
            }
        };
        tracing::info!(
            "ASR completed: model={}, text_chars={}, elapsed_ms={}, auto_paste={}",
            model_id,
            result.text.chars().count(),
            result.elapsed_ms,
            auto_paste
        );

        if !result.text.trim().is_empty() {
            let cur_settings = self.settings();
            if cur_settings.polish.enabled {
                let selected = (cur_settings.polish.workflow
                    == vox_core::VoiceWorkflowMode::EditSelection)
                    .then(|| clipboard.read_text().ok().flatten())
                    .flatten();
                if let Ok(polished) = self.polish_text(result.text.clone(), selected).await
                    && !polished.polished_text.trim().is_empty()
                {
                    result.text = polished.polished_text;
                }
            }
            let mut injected = false;
            if auto_paste {
                let guard = ClipboardGuard::new(clipboard, paster, restore_delay_ms);
                guard.inject_text(&result.text)?;
                injected = true;
            }
            if let Ok(store) = self.store.lock() {
                let _ = store.insert_dictation(&result.text, model_id, duration_ms);
            }
            self.emit(EngineEvent::DictationCompleted {
                text: result.text.clone(),
                elapsed_ms: result.elapsed_ms,
                model_id: model_id.to_string(),
                injected,
            });
        }

        Ok(result)
    }

    pub fn list_history(&self, limit: usize) -> VoxResult<Vec<DictationRecord>> {
        let store = self
            .store
            .lock()
            .map_err(|_| VoxError::new(VoxErrorKind::Io, "store mutex poisoned"))?;
        store.list_dictation_history(limit)
    }

    pub fn delete_history(&self, id: &str) -> VoxResult<bool> {
        let store = self
            .store
            .lock()
            .map_err(|_| VoxError::new(VoxErrorKind::Io, "store mutex poisoned"))?;
        store.delete_dictation(id)
    }

    pub fn store(&self) -> &Arc<Mutex<VoxStore>> {
        &self.store
    }

    /// Forces termination of the worker process (used for shutdown or crash-recovery tests).
    pub async fn kill_worker_for_test(&self) {
        self.clear_loaded_models();
        self.supervisor.shutdown().await;
    }

    pub async fn shutdown(&self) {
        self.clear_loaded_models();
        self.supervisor.shutdown().await;
    }

    fn clear_loaded_models(&self) {
        if let Ok(mut guard) = self.loaded_asr.lock() {
            *guard = None;
        }
        if let Ok(mut guard) = self.loaded_llm.lock() {
            *guard = None;
        }
    }
}

fn audio_stats(samples: &[f32]) -> (f32, f32) {
    if samples.is_empty() {
        return (0.0, 0.0);
    }
    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;
    for &s in samples {
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        sum_sq += (s as f64) * (s as f64);
    }
    let rms = (sum_sq / samples.len() as f64).sqrt() as f32;
    (peak, rms)
}
