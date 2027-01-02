use async_trait::async_trait;
use vox_core::{
    AsrCapabilities, AsrRequest, AsrResult, ModelKind, ModelSpec, PcmBuffer, Quantization,
    TranscriptSegment, VoxResult,
};
use vox_models::AsrBackend;

pub struct MockAsrBackend {
    spec: ModelSpec,
}

impl MockAsrBackend {
    pub fn new() -> Self {
        Self {
            spec: ModelSpec {
                id: "mock-asr".into(),
                display_name: "Mock ASR".into(),
                engine_family: "mock".into(),
                kind: ModelKind::Asr,
                quantization: Quantization::Int8,
                precision: None,
                min_vram_mb: 0,
                disk_size_mb: 0,
                hf_repo: None,
                languages: vec!["zh".into(), "en".into()],
                files: vec![],
            },
        }
    }
}

#[async_trait]
impl AsrBackend for MockAsrBackend {
    fn spec(&self) -> &ModelSpec {
        &self.spec
    }

    fn capabilities(&self) -> AsrCapabilities {
        AsrCapabilities {
            streaming: true,
            word_timestamps: true,
            language_detect: true,
            hotwords: true,
        }
    }

    async fn transcribe(&self, audio: &PcmBuffer, req: &AsrRequest) -> VoxResult<AsrResult> {
        let dur = audio.duration_ms();
        let text = format!("[mock-asr {}ms]", dur);
        Ok(AsrResult {
            text: text.clone(),
            detected_language: req.language.clone().or_else(|| Some("zh".into())),
            segments: vec![TranscriptSegment {
                start_ms: 0,
                end_ms: dur,
                text,
            }],
            elapsed_ms: 1,
        })
    }
}
