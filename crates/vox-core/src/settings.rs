use crate::error::{VoxError, VoxErrorKind, VoxResult};
use crate::model::{ComputeBackend, VramPolicy};
use crate::polish::{PolishOptions, PolishTone};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontScale {
    Compact,
    #[default]
    Standard,
    Comfortable,
}

impl FontScale {
    pub const fn multiplier(self) -> f32 {
        match self {
            Self::Compact => 0.92,
            Self::Standard => 1.0,
            Self::Comfortable => 1.12,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationMode {
    #[default]
    PushToTalk,
    Toggle,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InjectionStrategy {
    #[default]
    ClipboardSnapshot,
    KeystrokeSimulate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRule {
    pub app_id: String,
    pub strategy: InjectionStrategy,
    #[serde(default = "default_restore_delay")]
    pub restore_delay_ms: u64,
    #[serde(default)]
    pub tone: Option<PolishTone>,
}

fn default_restore_delay() -> u64 {
    150
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub theme: ThemePreference,
    #[serde(default)]
    pub font_scale: FontScale,
    #[serde(default = "default_locale")]
    pub locale: String,
    #[serde(default)]
    pub dictation_mode: DictationMode,
    #[serde(default = "default_dictation_hotkey")]
    pub dictation_hotkey: String,
    #[serde(default = "default_translate_hotkey")]
    pub translate_hotkey: String,
    #[serde(default = "default_edit_hotkey")]
    pub edit_hotkey: String,
    #[serde(default = "default_true")]
    pub shake_mouse_enabled: bool,
    #[serde(default = "default_asr_model")]
    pub active_asr_model: String,
    #[serde(default)]
    pub preferred_backend: Option<ComputeBackend>,
    #[serde(default)]
    pub llama_server_path: Option<String>,
    #[serde(default)]
    pub cuda_path: Option<String>,
    #[serde(default)]
    pub vram_policy: VramPolicy,
    #[serde(default = "default_history_days")]
    pub history_retention_days: u32,
    #[serde(default)]
    pub asr_weights_dir: Option<String>,
    #[serde(default = "default_true")]
    pub auto_paste_enabled: bool,
    #[serde(default = "default_restore_delay")]
    pub paste_restore_delay_ms: u64,
    #[serde(default = "default_llm_model")]
    pub active_llm_model: String,
    #[serde(default)]
    pub llm_weights_dir: Option<String>,
    #[serde(default)]
    pub polish: PolishOptions,
    #[serde(default)]
    pub onboarding_completed: bool,
}

impl AppSettings {
    pub fn load_from_file(path: &Path) -> VoxResult<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)
            .map_err(|err| VoxError::new(VoxErrorKind::Io, format!("read settings: {err}")))?;
        let mut settings: Self = serde_json::from_str(&raw).map_err(|err| {
            VoxError::new(VoxErrorKind::InvalidInput, format!("parse settings: {err}"))
        })?;
        // Keep TinyASR and Qwen3-ASR (0.6B / 1.7B); migrate removed rule/stock LLM ids to custom polish slots.
        if !settings.active_asr_model.starts_with("tinyasr-")
            && !settings.active_asr_model.starts_with("qwen3-asr-")
        {
            settings.active_asr_model = default_asr_model();
            settings.asr_weights_dir = None;
        }
        if settings.active_llm_model == "qwen3-1.7b-polish" {
            settings.active_llm_model = "voxdock-polish-qwen3-1.7b".to_string();
            settings.llm_weights_dir = None;
        } else if settings.active_llm_model != "voxdock-polish-qwen3-0.6b"
            && settings.active_llm_model != "voxdock-polish-qwen3-1.7b"
        {
            settings.active_llm_model = default_llm_model();
            settings.llm_weights_dir = None;
        }
        Ok(settings)
    }

    pub fn save_to_file(&self, path: &Path) -> VoxResult<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                VoxError::new(VoxErrorKind::Io, format!("create settings dir: {err}"))
            })?;
        }
        let encoded = serde_json::to_string_pretty(self).map_err(|err| {
            VoxError::new(
                VoxErrorKind::InvalidInput,
                format!("serialize settings: {err}"),
            )
        })?;
        fs::write(path, encoded)
            .map_err(|err| VoxError::new(VoxErrorKind::Io, format!("write settings: {err}")))
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::Dark,
            font_scale: FontScale::Standard,
            locale: default_locale(),
            dictation_mode: DictationMode::PushToTalk,
            dictation_hotkey: default_dictation_hotkey(),
            translate_hotkey: default_translate_hotkey(),
            edit_hotkey: default_edit_hotkey(),
            shake_mouse_enabled: true,
            active_asr_model: default_asr_model(),
            preferred_backend: None,
            llama_server_path: None,
            cuda_path: None,
            vram_policy: VramPolicy::default(),
            history_retention_days: default_history_days(),
            asr_weights_dir: None,
            auto_paste_enabled: true,
            paste_restore_delay_ms: default_restore_delay(),
            active_llm_model: default_llm_model(),
            llm_weights_dir: None,
            polish: PolishOptions::default(),
            onboarding_completed: false,
        }
    }
}

fn default_llm_model() -> String {
    "voxdock-polish-qwen3-0.6b".to_string()
}

fn default_locale() -> String {
    "zh-CN".to_string()
}

fn default_dictation_hotkey() -> String {
    "Alt+Space".to_string()
}

fn default_translate_hotkey() -> String {
    "Alt+Shift+Space".to_string()
}

fn default_edit_hotkey() -> String {
    "Alt+E".to_string()
}

fn default_asr_model() -> String {
    "tinyasr-zh".to_string()
}

fn default_history_days() -> u32 {
    30
}

fn default_true() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_deserializes_legacy_json_with_defaults() {
        let legacy = r#"{"theme":"light","dictation_hotkey":"Ctrl+Space","active_tts_model":"qwen3-tts-0.6b"}"#;
        let parsed: AppSettings = serde_json::from_str(legacy).unwrap();
        assert_eq!(parsed.theme, ThemePreference::Light);
        assert_eq!(parsed.dictation_hotkey, "Ctrl+Space");
        assert_eq!(parsed.active_asr_model, "tinyasr-zh");
        assert!(parsed.auto_paste_enabled);
        assert_eq!(parsed.paste_restore_delay_ms, 150);
        assert_eq!(parsed.asr_weights_dir, None);
    }

    #[test]
    fn settings_round_trips_to_disk() {
        let dir = std::env::temp_dir().join(format!("voxdock-settings-{}", uuid::Uuid::new_v4()));
        let path = dir.join("settings.json");
        let original = AppSettings {
            asr_weights_dir: Some("/tmp/tinyasr-zh".into()),
            auto_paste_enabled: false,
            dictation_mode: DictationMode::Toggle,
            ..AppSettings::default()
        };
        original.save_to_file(&path).unwrap();
        let loaded = AppSettings::load_from_file(&path).unwrap();
        assert_eq!(loaded, original);
        let _ = fs::remove_dir_all(&dir);
    }
}
