pub mod compute_probe;
pub mod downloader;
mod downloader_extra;
pub mod hardware;
pub mod lifecycle;
pub mod manifest;
pub mod tokenizer;
mod windows_shim;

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
    fn effective_compute(&self) -> vox_core::ComputeBackend {
        vox_core::ComputeBackend::Cpu
    }
    fn runtime_label(&self) -> String {
        self.spec().engine_family.clone()
    }
    async fn transcribe(&self, audio: &PcmBuffer, req: &AsrRequest) -> VoxResult<AsrResult>;
}

#[async_trait]
pub trait LlmPolisherBackend: Send + Sync {
    fn spec(&self) -> &ModelSpec;
    fn effective_compute(&self) -> vox_core::ComputeBackend {
        vox_core::ComputeBackend::Cpu
    }
    fn runtime_label(&self) -> String {
        self.spec().engine_family.clone()
    }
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
        // Keep a single active ASR runtime so switching models immediately drops any previous
        // llama-server sidecar and frees VRAM/RAM.
        self.asr.clear();
        self.asr.insert(backend.spec().id.clone(), backend);
    }

    pub fn register_llm(&mut self, backend: Arc<dyn LlmPolisherBackend>) {
        // Keep a single active LLM runtime so switching polish models immediately drops any
        // previous llama-server sidecar and frees VRAM/RAM.
        self.llms.clear();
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

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::{AsrCapabilities, AsrResult, ModelKind, Quantization};

    struct StubAsr(ModelSpec);

    #[async_trait]
    impl AsrBackend for StubAsr {
        fn spec(&self) -> &ModelSpec {
            &self.0
        }
        fn capabilities(&self) -> AsrCapabilities {
            AsrCapabilities {
                streaming: false,
                word_timestamps: false,
                language_detect: false,
                hotwords: false,
            }
        }
        async fn transcribe(&self, _audio: &PcmBuffer, _req: &AsrRequest) -> VoxResult<AsrResult> {
            unreachable!()
        }
    }

    #[test]
    fn registering_new_asr_evicts_previous_runtime() {
        let make = |id: &str| {
            Arc::new(StubAsr(ModelSpec {
                id: id.into(),
                display_name: id.into(),
                engine_family: "test".into(),
                kind: ModelKind::Asr,
                quantization: Quantization::Int8,
                precision: None,
                min_vram_mb: 128,
                disk_size_mb: 128,
                hf_repo: None,
                languages: vec!["zh".into()],
                files: vec![],
            })) as Arc<dyn AsrBackend>
        };
        let mut reg = ModelRegistry::new();
        reg.register_asr(make("asr-a"));
        assert_eq!(reg.loaded_model_ids(), vec!["asr-a"]);
        reg.register_asr(make("asr-b"));
        assert_eq!(reg.loaded_model_ids(), vec!["asr-b"]);
        assert!(reg.get_asr("asr-a").is_err());
    }
}
