use std::path::{Path, PathBuf};
use vox_core::AppSettings;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeightsInspection {
    pub path: PathBuf,
    pub exists: bool,
    pub has_tzf: bool,
    pub has_vad: bool,
    pub has_config: bool,
    pub has_tokenizer: bool,
    pub has_safetensors: bool,
    pub has_gguf_model: bool,
    pub has_mmproj_gguf: bool,
}

impl WeightsInspection {
    pub fn is_ready(&self) -> bool {
        if !self.exists {
            return false;
        }
        let tinyasr_ready = self.has_tzf && self.has_vad;
        let qwen_asr_safetensors_ready =
            self.has_config && self.has_tokenizer && self.has_safetensors;
        let qwen_asr_gguf_ready = self.has_gguf_model && self.has_mmproj_gguf;
        tinyasr_ready || qwen_asr_safetensors_ready || qwen_asr_gguf_ready
    }
}

/// Default VoxDock data/config directory: `~/.VoxDock` (overridable via `VOXDOCK_DATA_DIR`).
pub fn default_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("VOXDOCK_DATA_DIR") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    dirs::home_dir()
        .map(|h| h.join(".VoxDock"))
        .unwrap_or_else(|| PathBuf::from(".VoxDock"))
}

pub fn settings_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

pub fn database_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join("voxdock.db")
}

pub fn default_models_root(data_dir: &Path) -> PathBuf {
    data_dir.join("models")
}

/// Returns the precision-qualified folder name for a model ID (e.g. `qwen3-asr-0.6b-q8_0`).
pub fn model_dir_name(model_id: &str) -> String {
    static BUNDLED_MANIFEST: std::sync::OnceLock<Option<vox_models::manifest::ModelManifest>> =
        std::sync::OnceLock::new();
    BUNDLED_MANIFEST
        .get_or_init(|| vox_models::manifest::ModelManifest::bundled().ok())
        .as_ref()
        .and_then(|m| m.find(model_id).map(|spec| spec.dir_name()))
        .unwrap_or_else(|| model_id.to_string())
}

pub fn default_model_dir(data_dir: &Path, model_id: &str) -> PathBuf {
    default_models_root(data_dir).join(model_dir_name(model_id))
}

/// Resolves the `vox-worker` binary path across dev and bundled desktop layouts.
pub fn resolve_worker_binary() -> PathBuf {
    if let Ok(custom) = std::env::var("VOXDOCK_WORKER_BIN") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let bin_name = if cfg!(windows) {
        "vox-worker.exe"
    } else {
        "vox-worker"
    };
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(bin_name);
        if sibling.exists() {
            return sibling;
        }
    }
    let local_debug = PathBuf::from("target").join("debug").join(bin_name);
    if local_debug.exists() {
        return local_debug;
    }
    PathBuf::from(bin_name)
}

/// Resolves the effective local weights directory for the active ASR model (TinyASR or Qwen3-ASR).
/// Priority: `VOXDOCK_ASR_WEIGHTS_DIR` env -> `settings.asr_weights_dir` ->
/// `~/.VoxDock/models/<model_id>-<precision>` -> `./models/<model_id>-<precision>`.
pub fn resolve_asr_weights_dir(settings: &AppSettings, data_dir: &Path) -> Option<String> {
    resolve_managed_weights_dir(
        "VOXDOCK_ASR_WEIGHTS_DIR",
        settings.asr_weights_dir.as_deref(),
        &settings.active_asr_model,
        data_dir,
    )
}

/// Resolves the effective local weights directory for the active polish LLM model.
/// Priority: `VOXDOCK_LLM_WEIGHTS_DIR` env -> `settings.llm_weights_dir` ->
/// `~/.VoxDock/models/<model_id>-<precision>` -> `./models/<model_id>-<precision>`.
pub fn resolve_llm_weights_dir(settings: &AppSettings, data_dir: &Path) -> Option<String> {
    resolve_managed_weights_dir(
        "VOXDOCK_LLM_WEIGHTS_DIR",
        settings.llm_weights_dir.as_deref(),
        &settings.active_llm_model,
        data_dir,
    )
}

fn resolve_managed_weights_dir(
    env_key: &str,
    configured: Option<&str>,
    model_id: &str,
    data_dir: &Path,
) -> Option<String> {
    if let Ok(env_dir) = std::env::var(env_key) {
        let trimmed = env_dir.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let expected_dir = model_dir_name(model_id);
    let default_root = default_models_root(data_dir);
    if let Some(configured) = configured {
        let trimmed = configured.trim();
        if !trimmed.is_empty() {
            let candidate = Path::new(trimmed);
            let is_other_managed_model = candidate.parent() == Some(default_root.as_path())
                && candidate
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n != expected_dir);
            if !is_other_managed_model {
                return Some(trimmed.to_string());
            }
        }
    }
    let data_candidate = default_root.join(&expected_dir);
    if data_candidate.exists() {
        return Some(data_candidate.to_string_lossy().into_owned());
    }
    let cwd_candidate = PathBuf::from("models").join(&expected_dir);
    if cwd_candidate.exists() {
        return Some(cwd_candidate.to_string_lossy().into_owned());
    }
    None
}

pub fn inspect_weights_dir(path: &Path) -> WeightsInspection {
    let exists = path.is_dir();
    let mut has_tzf = false;
    let mut has_vad = false;
    let mut has_config = false;
    let mut has_tokenizer = false;
    let mut has_safetensors = false;
    let mut has_gguf_model = false;
    let mut has_mmproj_gguf = false;
    if exists && let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                let lower = name.to_ascii_lowercase();
                if lower.ends_with(".tzf") || lower.ends_with(".tzf.gz") {
                    has_tzf = true;
                }
                if lower.contains("silero_vad")
                    && (lower.ends_with(".onnx") || lower.ends_with(".onnx.gz"))
                {
                    has_vad = true;
                }
                if lower == "config.json" {
                    has_config = true;
                }
                if lower == "tokenizer.json" {
                    has_tokenizer = true;
                }
                if lower.ends_with(".safetensors") {
                    has_safetensors = true;
                }
                if lower.ends_with(".gguf") {
                    if lower.contains("mmproj") {
                        has_mmproj_gguf = true;
                    } else {
                        has_gguf_model = true;
                    }
                }
            }
        }
    }
    if !has_tokenizer && exists {
        has_tokenizer = vox_models::tokenizer::has_tokenizer_files(path);
    }
    WeightsInspection {
        path: path.to_path_buf(),
        exists,
        has_tzf,
        has_vad,
        has_config,
        has_tokenizer,
        has_safetensors,
        has_gguf_model,
        has_mmproj_gguf,
    }
}

pub fn is_model_installed(path: &Path, kind: vox_core::ModelKind) -> bool {
    match kind {
        vox_core::ModelKind::Llm => crate::polish::inspect_llm_weights_dir(path).is_ready(),
        vox_core::ModelKind::Asr => inspect_weights_dir(path).is_ready(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn inspects_tinyasr_and_qwen3_asr_weights_directory_completeness() {
        let dir = tempdir().unwrap();
        let partial = inspect_weights_dir(dir.path());
        assert!(partial.exists);
        assert!(!partial.is_ready());

        fs::write(dir.path().join("model.tzf"), "stub").unwrap();
        fs::write(dir.path().join("silero_vad.onnx"), "stub").unwrap();
        assert!(inspect_weights_dir(dir.path()).is_ready());

        let qwen_dir = tempdir().unwrap();
        fs::write(qwen_dir.path().join("config.json"), "{}").unwrap();
        fs::write(qwen_dir.path().join("tokenizer.json"), "{}").unwrap();
        fs::write(qwen_dir.path().join("model.safetensors"), "stub").unwrap();
        assert!(inspect_weights_dir(qwen_dir.path()).is_ready());

        let gguf_dir = tempdir().unwrap();
        fs::write(gguf_dir.path().join("Qwen3-ASR-0.6B.Q4_K_M.gguf"), "stub").unwrap();
        assert!(!inspect_weights_dir(gguf_dir.path()).is_ready());
        fs::write(
            gguf_dir.path().join("Qwen3-ASR-0.6B.mmproj-Q8_0.gguf"),
            "stub",
        )
        .unwrap();
        assert!(inspect_weights_dir(gguf_dir.path()).is_ready());
    }

    #[test]
    fn default_paths_use_dot_voxdock_and_precision_qualified_models_subdir() {
        let base = dirs::home_dir().unwrap().join(".VoxDock");
        assert_eq!(default_models_root(&base), base.join("models"));
        assert_eq!(
            default_model_dir(&base, "tinyasr-zh"),
            base.join("models").join("tinyasr-zh-int4")
        );
        assert_eq!(
            default_model_dir(&base, "qwen3-asr-0.6b"),
            base.join("models").join("qwen3-asr-0.6b-q8_0")
        );
        assert_eq!(
            default_model_dir(&base, "voxdock-polish-qwen3-0.6b"),
            base.join("models").join("voxdock-polish-qwen3-0.6b-q6_k")
        );
    }

    #[test]
    fn switches_managed_weights_dir_when_active_model_changes() {
        let root = tempdir().unwrap();
        let old_asr = root.path().join("models").join("tinyasr-zh-int4");
        let new_asr = root.path().join("models").join("qwen3-asr-1.7b-q8_0");
        fs::create_dir_all(&old_asr).unwrap();
        fs::create_dir_all(&new_asr).unwrap();

        let settings = AppSettings {
            active_asr_model: "qwen3-asr-1.7b".into(),
            asr_weights_dir: Some(old_asr.to_string_lossy().into_owned()),
            ..AppSettings::default()
        };
        let resolved = resolve_asr_weights_dir(&settings, root.path());
        assert_eq!(resolved, Some(new_asr.to_string_lossy().into_owned()));
    }
}
