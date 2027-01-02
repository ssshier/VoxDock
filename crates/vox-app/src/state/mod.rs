use std::collections::HashMap;
use std::path::{Path, PathBuf};
use vox_core::{
    AppSettings, DictationMode, DictationStats, HotwordEntry, LevelMeter, PolishResult,
    ThemePreference,
};
use vox_engine::dictation::DictationState;
use vox_engine::paths::{WeightsInspection, inspect_weights_dir, resolve_asr_weights_dir};
use vox_engine::polish::{LlmWeightsInspection, inspect_llm_weights_dir};
use vox_engine::{EngineEvent, ModelLoadStatus};
use vox_models::compute_probe::ComputeEnvironment;
use vox_models::downloader::DownloadProgress;
use vox_models::hardware::HardwareProfile;
use vox_os::{PlatformPermissions, default_permission_inspector};
use vox_store::DictationRecord;

pub const WAVEFORM_BARS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavSection {
    Dictation,
    Dictionary,
    Models,
    Settings,
}

impl NavSection {
    pub const ALL: [Self; 4] = [
        Self::Dictation,
        Self::Dictionary,
        Self::Models,
        Self::Settings,
    ];

    pub const fn title_key(self) -> &'static str {
        match self {
            Self::Dictation => "nav-dictation",
            Self::Dictionary => "nav-dictionary",
            Self::Models => "nav-models",
            Self::Settings => "nav-settings",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnboardingStep {
    Welcome,
    Permissions,
    Models,
    Polish,
    Ready,
}

impl OnboardingStep {
    pub const ALL: [Self; 5] = [
        Self::Welcome,
        Self::Permissions,
        Self::Models,
        Self::Polish,
        Self::Ready,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::Welcome => 0,
            Self::Permissions => 1,
            Self::Models => 2,
            Self::Polish => 3,
            Self::Ready => 4,
        }
    }

    pub const fn title_key(self) -> &'static str {
        match self {
            Self::Welcome => "onboarding-step-welcome",
            Self::Permissions => "onboarding-step-permissions",
            Self::Models => "onboarding-step-models",
            Self::Polish => "onboarding-step-polish",
            Self::Ready => "onboarding-step-ready",
        }
    }

    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Welcome => Some(Self::Permissions),
            Self::Permissions => Some(Self::Models),
            Self::Models => Some(Self::Polish),
            Self::Polish => Some(Self::Ready),
            Self::Ready => None,
        }
    }

    pub const fn prev(self) -> Option<Self> {
        match self {
            Self::Welcome => None,
            Self::Permissions => Some(Self::Welcome),
            Self::Models => Some(Self::Permissions),
            Self::Polish => Some(Self::Models),
            Self::Ready => Some(Self::Polish),
        }
    }
}

#[derive(Debug, Clone)]
pub struct WorkbenchState {
    pub active_section: NavSection,
    pub settings: AppSettings,
    pub data_dir: PathBuf,
    pub hardware: HardwareProfile,
    pub compute_env: ComputeEnvironment,
    pub permissions: PlatformPermissions,
    pub dictation_state: DictationState,
    pub waveform_bars: Vec<f32>,
    pub recording_elapsed_ms: u64,
    pub latest_text: Option<String>,
    pub last_elapsed_ms: Option<u64>,
    pub last_error: Option<String>,
    pub is_loading_asr: bool,
    pub active_downloads: HashMap<String, DownloadProgress>,
    pub asr_model_status: Option<ModelLoadStatus>,
    pub llm_model_status: Option<ModelLoadStatus>,
    pub weights_inspection: Option<WeightsInspection>,
    pub history: Vec<DictationRecord>,
    pub hotkey_registered: bool,
    pub tray_active: bool,
    pub hotwords: Vec<HotwordEntry>,
    pub orb_visible: bool,
    pub last_polish: Option<PolishResult>,
    pub llm_inspection: Option<LlmWeightsInspection>,
    pub show_onboarding: bool,
    pub onboarding_step: OnboardingStep,
}

impl WorkbenchState {
    pub fn new() -> Self {
        let data_dir = vox_engine::paths::default_data_dir();
        let settings = AppSettings::default();
        Self::with_initial(settings, data_dir, Vec::new())
    }

    pub fn with_initial(
        settings: AppSettings,
        data_dir: PathBuf,
        history: Vec<DictationRecord>,
    ) -> Self {
        let weights_inspection = compute_weights_inspection(&settings, &data_dir);
        let compute_env = ComputeEnvironment::probe(
            settings.llama_server_path.as_deref(),
            settings.cuda_path.as_deref(),
        );
        let show_onboarding = !settings.onboarding_completed;
        let mut st = Self {
            active_section: NavSection::Dictation,
            settings,
            data_dir,
            hardware: HardwareProfile::detect(),
            compute_env,
            permissions: default_permission_inspector().inspect(),
            dictation_state: DictationState::Idle,
            waveform_bars: vec![0.12; WAVEFORM_BARS],
            recording_elapsed_ms: 0,
            latest_text: history.first().map(|r| r.text.clone()),
            last_elapsed_ms: None,
            last_error: None,
            is_loading_asr: false,
            active_downloads: HashMap::new(),
            asr_model_status: None,
            llm_model_status: None,
            weights_inspection,
            history,
            hotkey_registered: false,
            tray_active: false,
            hotwords: Vec::new(),
            orb_visible: false,
            last_polish: None,
            llm_inspection: None,
            show_onboarding,
            onboarding_step: OnboardingStep::Welcome,
        };
        st.refresh_llm_inspection();
        st
    }

    pub fn select_section(&mut self, section: NavSection) {
        self.active_section = section;
    }

    pub fn toggle_theme(&mut self) {
        self.settings.theme = match self.settings.theme {
            ThemePreference::Dark | ThemePreference::System => ThemePreference::Light,
            ThemePreference::Light => ThemePreference::Dark,
        };
    }

    pub fn toggle_locale(&mut self) {
        self.settings.locale = if self.settings.locale.starts_with("en") {
            "zh-CN".to_string()
        } else {
            "en-US".to_string()
        };
    }

    pub fn set_dictation_mode(&mut self, mode: DictationMode) {
        self.settings.dictation_mode = mode;
    }

    pub fn toggle_auto_paste(&mut self) {
        self.settings.auto_paste_enabled = !self.settings.auto_paste_enabled;
    }

    pub fn refresh_permissions(&mut self) {
        self.permissions = default_permission_inspector().inspect();
    }

    pub fn refresh_compute_env(&mut self) {
        self.compute_env = ComputeEnvironment::probe(
            self.settings.llama_server_path.as_deref(),
            self.settings.cuda_path.as_deref(),
        );
    }

    pub fn refresh_weights_inspection(&mut self) {
        self.weights_inspection = compute_weights_inspection(&self.settings, &self.data_dir);
        self.refresh_llm_inspection();
    }

    pub fn refresh_llm_inspection(&mut self) {
        let dir = vox_engine::paths::resolve_llm_weights_dir(&self.settings, &self.data_dir);
        self.llm_inspection = dir.map(|p| inspect_llm_weights_dir(Path::new(&p)));
    }

    pub fn download_progress(&self, model_id: &str) -> Option<&DownloadProgress> {
        self.active_downloads.get(model_id)
    }

    pub fn is_downloading(&self, model_id: &str) -> bool {
        self.active_downloads.contains_key(model_id)
    }

    pub fn dictation_stats(&self) -> DictationStats {
        DictationStats::from_records(
            self.history
                .iter()
                .map(|r| (r.text.as_str(), r.duration_ms)),
        )
    }

    /// Pure state reducer for engine events (returns `true` if history should be refreshed).
    pub fn apply_engine_event(&mut self, event: EngineEvent) -> bool {
        match event {
            EngineEvent::DictationStateChanged(next) => {
                self.dictation_state = next;
                if next == DictationState::Listening {
                    self.last_error = None;
                    self.recording_elapsed_ms = 0;
                    self.waveform_bars = vec![0.15; WAVEFORM_BARS];
                } else if next == DictationState::Idle {
                    self.waveform_bars = vec![0.12; WAVEFORM_BARS];
                }
                false
            }
            EngineEvent::AudioLevel { meter, elapsed_ms } => {
                self.recording_elapsed_ms = elapsed_ms;
                self.push_meter_sample(meter);
                false
            }
            EngineEvent::DictationCompleted {
                text, elapsed_ms, ..
            } => {
                self.latest_text = Some(text);
                self.last_elapsed_ms = Some(elapsed_ms);
                self.last_error = None;
                true
            }
            EngineEvent::DictationError { message } => {
                self.last_error = Some(message);
                false
            }
            EngineEvent::ModelStatusChanged(status) => {
                if let Some(ref detail) = status.detail {
                    self.last_error = Some(detail.clone());
                } else if status.loaded {
                    self.last_error = None;
                }
                match status.kind {
                    vox_core::ModelKind::Asr => {
                        self.is_loading_asr = false;
                        self.asr_model_status = Some(status);
                    }
                    vox_core::ModelKind::Llm => {
                        self.llm_model_status = Some(status);
                    }
                }
                false
            }
            EngineEvent::ModelDownloadProgress(progress) => {
                self.active_downloads
                    .insert(progress.model_id.clone(), progress);
                false
            }
            EngineEvent::ModelDownloadFinished {
                model_id,
                target_dir,
                error,
            } => {
                self.active_downloads.remove(&model_id);
                if let Some(err) = error {
                    self.last_error = Some(err);
                } else if let Some(dir) = target_dir {
                    let dir_str = dir.to_string_lossy().into_owned();
                    let kind = vox_models::manifest::ModelManifest::bundled()
                        .ok()
                        .and_then(|m| m.find(&model_id).map(|s| s.kind));
                    match kind {
                        Some(vox_core::ModelKind::Llm)
                            if self.settings.active_llm_model == model_id =>
                        {
                            self.settings.llm_weights_dir = Some(dir_str);
                            self.refresh_llm_inspection();
                        }
                        Some(vox_core::ModelKind::Asr)
                            if self.settings.active_asr_model == model_id =>
                        {
                            self.settings.asr_weights_dir = Some(dir_str);
                            self.refresh_weights_inspection();
                        }
                        _ => {}
                    }
                    self.last_error = None;
                }
                false
            }
            EngineEvent::WorkerRestarted => {
                self.asr_model_status = None;
                self.llm_model_status = None;
                false
            }
            EngineEvent::PolishCompleted { result } => {
                self.latest_text = Some(result.polished_text.clone());
                self.last_polish = Some(result);
                self.last_error = None;
                false
            }
        }
    }

    pub fn push_meter_sample(&mut self, meter: LevelMeter) {
        if self.waveform_bars.len() >= WAVEFORM_BARS {
            self.waveform_bars.remove(0);
        }
        let boosted = (meter.rms * 4.2 + meter.peak * 0.45).clamp(0.12, 1.0);
        self.waveform_bars.push(boosted);
    }

    pub fn is_overlay_active(&self) -> bool {
        !matches!(self.dictation_state, DictationState::Idle)
    }
}

fn compute_weights_inspection(settings: &AppSettings, data_dir: &Path) -> Option<WeightsInspection> {
    resolve_asr_weights_dir(settings, data_dir).map(|p| inspect_weights_dir(Path::new(&p)))
}

impl Default for WorkbenchState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reducer_tracks_listening_waveform_and_completion() {
        let mut state = WorkbenchState::new();
        assert!(!state.is_overlay_active());

        state.apply_engine_event(EngineEvent::DictationStateChanged(
            DictationState::Listening,
        ));
        assert!(state.is_overlay_active());

        state.apply_engine_event(EngineEvent::AudioLevel {
            meter: LevelMeter {
                rms: 0.2,
                peak: 0.5,
                speech_detected: true,
            },
            elapsed_ms: 420,
        });
        assert_eq!(state.recording_elapsed_ms, 420);
        assert_eq!(state.waveform_bars.len(), WAVEFORM_BARS);
        assert!(*state.waveform_bars.last().unwrap() > 0.5);

        let needs_history_reload = state.apply_engine_event(EngineEvent::DictationCompleted {
            text: "你好世界".into(),
            elapsed_ms: 180,
            model_id: "tinyasr-zh".into(),
            injected: true,
        });
        assert!(needs_history_reload);
        assert_eq!(state.latest_text.as_deref(), Some("你好世界"));
    }

    #[test]
    fn reducer_tracks_concurrent_model_downloads_independently() {
        let mut state = WorkbenchState::new();
        state.apply_engine_event(EngineEvent::ModelDownloadProgress(DownloadProgress {
            model_id: "qwen3-asr-0.6b".into(),
            file_name: "Qwen3-ASR-0.6B-Q8_0.gguf".into(),
            downloaded_bytes: 50,
            total_bytes: Some(100),
            ratio: 0.5,
        }));
        state.apply_engine_event(EngineEvent::ModelDownloadProgress(DownloadProgress {
            model_id: "voxdock-polish-qwen3-0.6b".into(),
            file_name: "voxdock-polish-qwen3-0.6b-Q6_K.gguf".into(),
            downloaded_bytes: 25,
            total_bytes: Some(100),
            ratio: 0.25,
        }));
        assert!(state.is_downloading("qwen3-asr-0.6b"));
        assert!(state.is_downloading("voxdock-polish-qwen3-0.6b"));
        assert_eq!(state.download_progress("qwen3-asr-0.6b").unwrap().ratio, 0.5);
        assert_eq!(
            state
                .download_progress("voxdock-polish-qwen3-0.6b")
                .unwrap()
                .ratio,
            0.25
        );

        // Finishing one model must keep the other concurrent download intact and must NOT
        // silently switch the active default ASR/LLM model.
        state.settings.active_asr_model = "qwen3-asr-1.7b".into();
        state.settings.active_llm_model = "voxdock-polish-qwen3-1.7b".into();
        state.settings.polish.enabled = false;
        state.apply_engine_event(EngineEvent::ModelDownloadFinished {
            model_id: "qwen3-asr-0.6b".into(),
            target_dir: Some(PathBuf::from("/tmp/qwen3-asr-0.6b")),
            error: None,
        });
        assert!(!state.is_downloading("qwen3-asr-0.6b"));
        assert!(state.is_downloading("voxdock-polish-qwen3-0.6b"));
        assert_eq!(state.settings.active_asr_model, "qwen3-asr-1.7b");
        assert_eq!(
            state
                .download_progress("voxdock-polish-qwen3-0.6b")
                .unwrap()
                .ratio,
            0.25
        );

        state.apply_engine_event(EngineEvent::ModelDownloadFinished {
            model_id: "voxdock-polish-qwen3-0.6b".into(),
            target_dir: Some(PathBuf::from("/tmp/voxdock-polish-qwen3-0.6b")),
            error: None,
        });
        assert!(!state.is_downloading("voxdock-polish-qwen3-0.6b"));
        assert_eq!(state.settings.active_llm_model, "voxdock-polish-qwen3-1.7b");
        assert!(!state.settings.polish.enabled);

        state.apply_engine_event(EngineEvent::ModelDownloadFinished {
            model_id: "tinyasr-zh".into(),
            target_dir: None,
            error: Some("network reset".into()),
        });
        assert_eq!(state.last_error.as_deref(), Some("network reset"));
    }
}
