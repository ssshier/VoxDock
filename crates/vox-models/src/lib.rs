pub mod downloader;
mod downloader_extra;
pub mod hardware;
pub mod lifecycle;
pub mod manifest;
pub mod tokenizer;

use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::Arc;
use vox_core::{
    AsrCapabilities, AsrRequest, AsrResult, ModelSpec, PcmBuffer, PolishRequest, PolishResult,
    VoxError, VoxErrorKind, VoxResult,
};

#[async_trait]
pub trait AsrBackend: Send + Sync {
    fn spec(&self) -> &ModelSpec;
    fn capabilities(&self) -> AsrCapabilities;
    async fn transcribe(&self, audio: &PcmBuffer, req: &AsrRequest) -> VoxResult<AsrResult>;
}

#[async_trait]
pub trait LlmPolisherBackend: Send + Sync {
    fn spec(&self) -> &ModelSpec;
    async fn polish(&self, req: &PolishRequest) -> VoxResult<PolishResult>;
}

#[derive(Default)]
pub struct ModelRegistry {
    asr: HashMap<String, Arc<dyn AsrBackend>>,
    llms: HashMap<String, Arc<dyn LlmPolisherBackend>>,
}

impl ModelRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_asr(&mut self, backend: Arc<dyn AsrBackend>) {
        self.asr.insert(backend.spec().id.clone(), backend);
    }

    pub fn register_llm(&mut self, backend: Arc<dyn LlmPolisherBackend>) {
        self.llms.insert(backend.spec().id.clone(), backend);
    }

    pub fn get_asr(&self, model_id: &str) -> VoxResult<Arc<dyn AsrBackend>> {
        self.asr.get(model_id).cloned().ok_or_else(|| {
            VoxError::new(
                VoxErrorKind::ModelNotInstalled,
                format!("ASR backend not loaded: {model_id}"),
            )
        })
    }

    pub fn get_llm(&self, model_id: &str) -> VoxResult<Arc<dyn LlmPolisherBackend>> {
        self.llms.get(model_id).cloned().ok_or_else(|| {
            VoxError::new(
                VoxErrorKind::ModelNotInstalled,
                format!("Local LLM backend not loaded: {model_id}"),
            )
        })
    }

    pub fn unload(&mut self, model_id: &str) -> bool {
        let a = self.asr.remove(model_id).is_some();
        let l = self.llms.remove(model_id).is_some();
        a || l
    }

    pub fn loaded_model_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.asr.keys().chain(self.llms.keys()).cloned().collect();
        ids.sort();
        ids.dedup();
        ids
    }
}
