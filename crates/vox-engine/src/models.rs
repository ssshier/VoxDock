use crate::{EngineEvent, ModelLoadStatus, VoxEngine, paths};
use std::path::PathBuf;
use vox_core::{
    ComputeBackend, ModelKind, VoxError, VoxErrorKind, VoxResult, WorkerRequest, WorkerResponse,
};
use vox_models::downloader::download_hf_model;
use vox_models::hardware::HardwareProfile;
use vox_models::manifest::ModelManifest;

impl VoxEngine {
    pub async fn load_model(
        &self,
        model_id: &str,
        kind: ModelKind,
        backend: ComputeBackend,
        weights_dir: Option<String>,
    ) -> VoxResult<WorkerResponse> {
        let resp = self
            .supervisor
            .send(WorkerRequest::LoadModel {
                model_id: model_id.to_string(),
                kind,
                backend,
                weights_dir: weights_dir.clone(),
            })
            .await?;

        match &resp {
            WorkerResponse::ModelLoaded {
                effective_backend,
                runtime_label,
                ..
            } => {
                if kind == ModelKind::Asr
                    && let Ok(mut guard) = self.loaded_asr.lock()
                {
                    *guard = Some((model_id.to_string(), weights_dir.clone()));
                } else if kind == ModelKind::Llm
                    && let Ok(mut guard) = self.loaded_llm.lock()
                {
                    *guard = Some((model_id.to_string(), weights_dir.clone()));
                }
                self.emit(EngineEvent::ModelStatusChanged(ModelLoadStatus {
                    kind,
                    model_id: model_id.to_string(),
                    loaded: true,
                    backend: effective_backend.unwrap_or(backend),
                    runtime_label: runtime_label.clone(),
                    weights_dir,
                    detail: None,
                }));
                Ok(resp)
            }
            WorkerResponse::Error { error } => {
                self.emit(EngineEvent::ModelStatusChanged(ModelLoadStatus {
                    kind,
                    model_id: model_id.to_string(),
                    loaded: false,
                    backend,
                    runtime_label: None,
                    weights_dir,
                    detail: Some(error.message.clone()),
                }));
                Err(error.clone())
            }
            other => Err(VoxError::new(
                VoxErrorKind::WorkerCrashed,
                format!("unexpected LoadModel response: {other:?}"),
            )),
        }
    }

    /// Ensures the currently configured TinyASR model is loaded in the worker.
    pub async fn ensure_active_asr_loaded(&self) -> VoxResult<()> {
        let settings = self.settings();
        let model_id = settings.active_asr_model.clone();
        let weights_dir = if model_id == "mock-asr" {
            None
        } else {
            paths::resolve_asr_weights_dir(&settings, &self.data_dir)
        };

        if let Ok(guard) = self.loaded_asr.lock()
            && let Some((loaded_id, loaded_dir)) = guard.as_ref()
            && loaded_id == &model_id
            && loaded_dir == &weights_dir
        {
            return Ok(());
        }

        let backend = settings
            .preferred_backend
            .unwrap_or_else(|| HardwareProfile::detect().preferred_backend);
        self.load_model(&model_id, ModelKind::Asr, backend, weights_dir)
            .await?;
        Ok(())
    }

    /// Forces reloading the active ASR model (e.g., after the user updates `asr_weights_dir`).
    pub async fn reload_active_asr(&self) -> VoxResult<()> {
        if let Ok(mut guard) = self.loaded_asr.lock() {
            *guard = None;
        }
        self.ensure_active_asr_loaded().await
    }

    /// Explicitly user-initiated Model Hub download into `<data_dir>/models/<model_id>`
    /// (default `~/.VoxDock/models/<model_id>`).
    pub async fn download_model(&self, model_id: &str) -> VoxResult<PathBuf> {
        let manifest = ModelManifest::bundled()?;
        let spec = manifest.find(model_id).cloned().ok_or_else(|| {
            VoxError::new(
                VoxErrorKind::InvalidInput,
                format!("unknown model id in manifest: {model_id}"),
            )
        })?;
        let models_root = paths::default_models_root(&self.data_dir);
        let events = self.events.clone();
        let spec_for_task = spec.clone();

        let outcome = tokio::task::spawn_blocking(move || {
            download_hf_model(&spec_for_task, &models_root, |progress| {
                let _ = events.send(EngineEvent::ModelDownloadProgress(progress));
            })
        })
        .await
        .map_err(|err| {
            VoxError::new(
                VoxErrorKind::WorkerCrashed,
                format!("model download task panicked: {err}"),
            )
        })?;

        match outcome {
            Ok(done) => {
                if spec.kind == ModelKind::Asr {
                    let mut next = self.settings();
                    next.active_asr_model = spec.id.clone();
                    next.asr_weights_dir = Some(done.target_dir.to_string_lossy().into_owned());
                    let _ = self.update_settings(next);
                } else if spec.kind == ModelKind::Llm {
                    let mut next = self.settings();
                    next.active_llm_model = spec.id.clone();
                    next.llm_weights_dir = Some(done.target_dir.to_string_lossy().into_owned());
                    let _ = self.update_settings(next);
                }
                self.emit(EngineEvent::ModelDownloadFinished {
                    model_id: spec.id.clone(),
                    target_dir: Some(done.target_dir.clone()),
                    error: None,
                });
                if spec.kind == ModelKind::Asr {
                    let _ = self.reload_active_asr().await;
                } else if spec.kind == ModelKind::Llm
                    && let Ok(mut guard) = self.loaded_llm.lock()
                {
                    *guard = None;
                }
                Ok(done.target_dir)
            }
            Err(err) => {
                self.emit(EngineEvent::ModelDownloadFinished {
                    model_id: spec.id,
                    target_dir: None,
                    error: Some(err.message.clone()),
                });
                Err(err)
            }
        }
    }
}
