use crate::{EngineEvent, VoxEngine};
use std::path::Path;
use vox_core::{
    ModelKind, PolishRequest, PolishResult, VoxError, VoxErrorKind, VoxResult, WorkerRequest,
    WorkerResponse,
};
use vox_models::hardware::HardwareProfile;

/// Lightweight inspection result for a local fine-tuned GGUF LLM directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmWeightsInspection {
    pub path: String,
    pub has_gguf: bool,
    pub has_tokenizer: bool,
}

impl LlmWeightsInspection {
    pub fn is_ready(&self) -> bool {
        self.has_gguf && self.has_tokenizer
    }
}

pub fn inspect_llm_weights_dir(dir: &Path) -> LlmWeightsInspection {
    let has_gguf = dir.is_dir()
        && std::fs::read_dir(dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| {
                e.path()
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("gguf"))
            });
    let has_tokenizer = dir.join("tokenizer.json").exists();
    LlmWeightsInspection {
        path: dir.to_string_lossy().into_owned(),
        has_gguf,
        has_tokenizer,
    }
}

impl VoxEngine {
    /// Ensures the active fine-tuned local LLM polisher is loaded in `vox-worker`.
    pub async fn ensure_active_llm_loaded(&self) -> VoxResult<String> {
        let settings = self.settings();
        let model_id = settings.active_llm_model.clone();
        let weights_dir = settings.llm_weights_dir.clone().or_else(|| {
            let candidate = self.data_dir.join("models").join(&model_id);
            candidate
                .exists()
                .then(|| candidate.to_string_lossy().into_owned())
        });

        if let Ok(guard) = self.loaded_llm.lock()
            && let Some((loaded_id, loaded_dir)) = guard.as_ref()
            && loaded_id == &model_id
            && loaded_dir == &weights_dir
        {
            return Ok(model_id);
        }

        let backend = settings
            .preferred_backend
            .unwrap_or_else(|| HardwareProfile::detect().preferred_backend);
        self.load_model(&model_id, ModelKind::Llm, backend, weights_dir)
            .await?;
        Ok(model_id)
    }

    pub async fn reload_active_llm(&self) -> VoxResult<String> {
        if let Ok(mut guard) = self.loaded_llm.lock() {
            *guard = None;
        }
        self.ensure_active_llm_loaded().await
    }

    /// Runs local fine-tuned LLM polish on `raw_text` via `vox-worker`.
    /// When disabled or when custom GGUF weights are not yet placed, returns raw ASR text as-is.
    pub async fn polish_text(
        &self,
        raw_text: String,
        selected_text: Option<String>,
    ) -> VoxResult<PolishResult> {
        let settings = self.settings();
        if !settings.polish.enabled {
            return Ok(PolishResult {
                polished_text: raw_text.clone(),
                raw_text,
                model_id: "disabled".to_string(),
                applied_edits: vec![],
                elapsed_ms: 0,
            });
        }
        let model_id = match self.ensure_active_llm_loaded().await {
            Ok(id) => id,
            Err(err) if err.kind == VoxErrorKind::ModelNotInstalled => {
                tracing::warn!(
                    "custom fine-tuned LLM `{}` not installed ({}); passing raw ASR text through",
                    settings.active_llm_model,
                    err.message
                );
                return Ok(PolishResult {
                    polished_text: raw_text.clone(),
                    raw_text,
                    model_id: "uninstalled".to_string(),
                    applied_edits: vec![],
                    elapsed_ms: 0,
                });
            }
            Err(err) => return Err(err),
        };

        let hotwords: Vec<String> = self
            .list_hotwords()
            .unwrap_or_default()
            .into_iter()
            .map(|h| h.phrase)
            .collect();

        let resp = self
            .supervisor
            .send(WorkerRequest::PolishText {
                request: PolishRequest {
                    model_id,
                    raw_text,
                    selected_text,
                    options: settings.polish,
                    hotwords,
                    app_context: None,
                },
            })
            .await?;

        match resp {
            WorkerResponse::Polished { result } => {
                self.emit(EngineEvent::PolishCompleted {
                    result: result.clone(),
                });
                Ok(result)
            }
            WorkerResponse::Error { error } => Err(error),
            other => Err(VoxError::new(
                VoxErrorKind::WorkerCrashed,
                format!("unexpected PolishText response: {other:?}"),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{VoxEngine, VoxEngineConfig};
    use std::path::PathBuf;
    use vox_core::AppSettings;
    use vox_store::VoxStore;

    #[tokio::test]
    async fn disabled_polish_bypasses_worker_and_returns_raw_text() {
        let mut settings = AppSettings::default();
        settings.polish.enabled = false;
        let engine = VoxEngine::new(
            VoxEngineConfig {
                worker_binary: PathBuf::from("/nonexistent/vox-worker"),
                data_dir: std::env::temp_dir(),
                settings,
            },
            VoxStore::open_in_memory().unwrap(),
        );
        let raw = "嗯，那个，原样保留不要改".to_string();
        let res = engine.polish_text(raw.clone(), None).await.unwrap();
        assert_eq!(res.polished_text, raw);
        assert_eq!(res.model_id, "disabled");
        assert!(res.applied_edits.is_empty());
    }
}
