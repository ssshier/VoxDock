use crate::backends::{create_asr_backend, create_llm_backend};
use std::collections::HashSet;
use uuid::Uuid;
use vox_core::{IpcEnvelope, ModelKind, WorkerRequest, WorkerResponse};
use vox_models::ModelRegistry;

pub struct WorkerRouter {
    registry: ModelRegistry,
    cancelled: HashSet<Uuid>,
}

impl WorkerRouter {
    pub fn new() -> Self {
        Self {
            registry: ModelRegistry::new(),
            cancelled: HashSet::new(),
        }
    }

    pub async fn handle(&mut self, env: IpcEnvelope<WorkerRequest>) -> IpcEnvelope<WorkerResponse> {
        let req_id = env.request_id;
        let payload = match env.payload {
            WorkerRequest::Ping => WorkerResponse::Pong {
                worker_version: env!("CARGO_PKG_VERSION").to_string(),
                loaded_models: self.registry.loaded_model_ids(),
            },
            WorkerRequest::LoadModel {
                model_id,
                kind,
                backend,
                weights_dir,
            } => self.handle_load(&model_id, kind, backend, weights_dir).await,
            WorkerRequest::UnloadModel { model_id } => {
                self.registry.unload(&model_id);
                WorkerResponse::ModelUnloaded { model_id }
            }
            WorkerRequest::Transcribe { request, audio } => {
                match self.registry.get_asr(&request.model_id) {
                    Ok(engine) => match engine.transcribe(&audio, &request).await {
                        Ok(result) => WorkerResponse::Transcribed { result },
                        Err(error) => WorkerResponse::Error { error },
                    },
                    Err(error) => WorkerResponse::Error { error },
                }
            }
            WorkerRequest::Cancel { target_request_id } => {
                self.cancelled.insert(target_request_id);
                WorkerResponse::Cancelled { target_request_id }
            }
            WorkerRequest::PolishText { request } => match self.registry.get_llm(&request.model_id)
            {
                Ok(engine) => match engine.polish(&request).await {
                    Ok(result) => WorkerResponse::Polished { result },
                    Err(error) => WorkerResponse::Error { error },
                },
                Err(error) => WorkerResponse::Error { error },
            },
        };

        IpcEnvelope::with_id(req_id, payload)
    }

    async fn handle_load(
        &mut self,
        model_id: &str,
        kind: ModelKind,
        compute: vox_core::ComputeBackend,
        weights_dir: Option<String>,
    ) -> WorkerResponse {
        let model_id_owned = model_id.to_string();
        match kind {
            ModelKind::Asr => {
                let id_for_task = model_id_owned.clone();
                let res = tokio::task::spawn_blocking(move || {
                    create_asr_backend(&id_for_task, compute, weights_dir.as_deref())
                })
                .await;
                match res {
                    Ok(Ok(backend)) => {
                        let vram_mb = backend.spec().min_vram_mb;
                        let effective_backend = Some(backend.effective_compute());
                        let runtime_label = Some(backend.runtime_label());
                        self.registry.register_asr(backend);
                        WorkerResponse::ModelLoaded {
                            model_id: model_id_owned,
                            vram_mb,
                            effective_backend,
                            runtime_label,
                        }
                    }
                    Ok(Err(error)) => WorkerResponse::Error { error },
                    Err(err) => WorkerResponse::Error {
                        error: vox_core::VoxError::new(
                            vox_core::VoxErrorKind::WorkerCrashed,
                            format!("model load task panicked: {err}"),
                        ),
                    },
                }
            }
            ModelKind::Llm => {
                let id_for_task = model_id_owned.clone();
                let res = tokio::task::spawn_blocking(move || {
                    create_llm_backend(&id_for_task, compute, weights_dir.as_deref())
                })
                .await;
                match res {
                    Ok(Ok(backend)) => {
                        let vram_mb = backend.spec().min_vram_mb;
                        let effective_backend = Some(backend.effective_compute());
                        let runtime_label = Some(backend.runtime_label());
                        self.registry.register_llm(backend);
                        WorkerResponse::ModelLoaded {
                            model_id: model_id_owned,
                            vram_mb,
                            effective_backend,
                            runtime_label,
                        }
                    }
                    Ok(Err(error)) => WorkerResponse::Error { error },
                    Err(err) => WorkerResponse::Error {
                        error: vox_core::VoxError::new(
                            vox_core::VoxErrorKind::WorkerCrashed,
                            format!("LLM load task panicked: {err}"),
                        ),
                    },
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::{AsrRequest, AudioFormat, ComputeBackend, PcmBuffer};

    #[tokio::test]
    async fn mock_backend_handles_asr_and_rejects_uninstalled_llm() {
        let mut router = WorkerRouter::new();

        let load_asr = router
            .handle(IpcEnvelope::new(WorkerRequest::LoadModel {
                model_id: "mock-asr".into(),
                kind: ModelKind::Asr,
                backend: ComputeBackend::Cpu,
                weights_dir: None,
            }))
            .await;
        assert!(matches!(load_asr.payload, WorkerResponse::ModelLoaded { .. }));

        let audio = PcmBuffer {
            format: AudioFormat::ASR_16K_MONO,
            samples: vec![0.1; 1600],
        };
        let asr_resp = router
            .handle(IpcEnvelope::new(WorkerRequest::Transcribe {
                request: AsrRequest {
                    model_id: "mock-asr".into(),
                    language: Some("zh".into()),
                    hotwords: vec![],
                    timestamps: false,
                },
                audio,
            }))
            .await;
        assert!(matches!(asr_resp.payload, WorkerResponse::Transcribed { .. }));

        let load_llm = router
            .handle(IpcEnvelope::new(WorkerRequest::LoadModel {
                model_id: "voxdock-polish-qwen3-0.6b".into(),
                kind: ModelKind::Llm,
                backend: ComputeBackend::Cpu,
                weights_dir: None,
            }))
            .await;
        assert!(matches!(load_llm.payload, WorkerResponse::Error { .. }));
    }
}
