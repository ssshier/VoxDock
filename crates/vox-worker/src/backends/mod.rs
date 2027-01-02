pub mod llama_server;
pub mod local_llm;
pub mod mock;
pub mod polish_prompt;
pub mod qwen3_asr;
pub mod qwen3_asr_llama;
pub mod sidecar;
pub mod tinyasr;

use std::sync::Arc;
use vox_core::{ComputeBackend, VoxError, VoxErrorKind, VoxResult};
use vox_models::{AsrBackend, LlmPolisherBackend};

pub fn create_llm_backend(
    model_id: &str,
    compute: ComputeBackend,
    weights_dir: Option<&str>,
) -> VoxResult<Arc<dyn LlmPolisherBackend>> {
    Ok(Arc::new(local_llm::LocalLlmBackend::load(
        model_id,
        compute,
        weights_dir,
    )?))
}

pub fn create_asr_backend(
    model_id: &str,
    compute: ComputeBackend,
    weights_dir: Option<&str>,
) -> VoxResult<Arc<dyn AsrBackend>> {
    if model_id == "mock-asr" {
        return Ok(Arc::new(mock::MockAsrBackend::new()));
    }
    if model_id.starts_with("tinyasr-") {
        return Ok(Arc::new(tinyasr::TinyAsrBackend::load(
            model_id,
            compute,
            weights_dir,
        )?));
    }
    if model_id.starts_with("qwen3-asr-") {
        return Ok(Arc::new(qwen3_asr::Qwen3AsrBackend::load(
            model_id,
            compute,
            weights_dir,
        )?));
    }
    Err(VoxError::new(
        VoxErrorKind::ModelNotInstalled,
        format!("unsupported ASR model id: {model_id}"),
    ))
}
