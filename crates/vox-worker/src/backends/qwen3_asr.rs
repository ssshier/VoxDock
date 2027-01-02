use crate::backends::qwen3_asr_llama::{LlamaServerAsrEngine, find_asr_gguf_pair};
use async_trait::async_trait;
use candle_core::Device;
use qwen3_asr::{AsrInference, TranscribeOptions};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use vox_core::{
    AsrCapabilities, AsrRequest, AsrResult, ComputeBackend, ModelSpec, PcmBuffer,
    TranscriptSegment, VoxError, VoxErrorKind, VoxResult,
};
use vox_models::{
    AsrBackend, manifest::ModelManifest,
    tokenizer::{ensure_qwen3_tokenizer_json, has_tokenizer_files},
};

enum Qwen3AsrRuntime {
    LlamaServer(Arc<Mutex<LlamaServerAsrEngine>>),
    Candle(Arc<AsrInference>),
}

pub struct Qwen3AsrBackend {
    spec: ModelSpec,
    compute: ComputeBackend,
    runtime_label: String,
    runtime: Qwen3AsrRuntime,
}

impl Qwen3AsrBackend {
    pub fn load(
        model_id: &str,
        compute: ComputeBackend,
        weights_dir: Option<&str>,
    ) -> VoxResult<Self> {
        let manifest = ModelManifest::bundled()?;
        let spec = manifest.find(model_id).cloned().ok_or_else(|| {
            VoxError::new(
                VoxErrorKind::ModelNotInstalled,
                format!("unknown Qwen3-ASR model: {model_id}"),
            )
        })?;
        let dir = weights_dir
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| {
                VoxError::new(
                    VoxErrorKind::ModelNotInstalled,
                    format!("weights directory not configured for {model_id}"),
                )
            })?;

        if let Some((model_gguf, mmproj_gguf)) = find_asr_gguf_pair(&dir) {
            let engine = LlamaServerAsrEngine::try_start(&model_gguf, &mmproj_gguf, compute)?;
            let effective_compute = engine.effective_compute();
            let runtime_label = engine.backend_label().to_string();
            tracing::info!(
                model_id = %model_id,
                requested = ?compute,
                effective = ?effective_compute,
                backend = %runtime_label,
                dir = %dir.display(),
                "loading Qwen3-ASR GGUF via llama-server"
            );
            return Ok(Self {
                spec,
                compute: effective_compute,
                runtime_label,
                runtime: Qwen3AsrRuntime::LlamaServer(Arc::new(Mutex::new(engine))),
            });
        }

        validate_weights_dir(&dir)?;
        ensure_qwen3_tokenizer_json(&dir)?;

        let (device, effective_compute) = resolve_device(compute);
        let runtime_label = format!("candle({effective_compute:?})");
        tracing::info!(
            model_id = %model_id,
            requested = ?compute,
            effective = ?effective_compute,
            dir = %dir.display(),
            "loading Qwen3-ASR local safetensors weights"
        );

        let engine = AsrInference::load(&dir, device).map_err(|err| {
            VoxError::new(
                VoxErrorKind::ModelNotInstalled,
                format!("failed to load Qwen3-ASR from {}: {err}", dir.display()),
            )
        })?;

        Ok(Self {
            spec,
            compute: effective_compute,
            runtime_label,
            runtime: Qwen3AsrRuntime::Candle(Arc::new(engine)),
        })
    }

    #[cfg(test)]
    pub fn effective_compute(&self) -> ComputeBackend {
        self.compute
    }
}

/// Verifies that a local Qwen3-ASR HuggingFace directory contains the required config,
/// tokenizer, and single or sharded safetensors weights before attempting to map tensors.
pub fn validate_weights_dir(dir: &Path) -> VoxResult<()> {
    if !dir.exists() || !dir.is_dir() {
        return Err(VoxError::new(
            VoxErrorKind::ModelNotInstalled,
            format!("Qwen3-ASR weights directory not found: {}", dir.display()),
        ));
    }

    let mut missing = Vec::new();
    if !dir.join("config.json").is_file() {
        missing.push("config.json");
    }
    if !has_tokenizer_files(dir) {
        missing.push("tokenizer.json (or vocab.json + merges.txt + tokenizer_config.json)");
    }
    let has_single_weights = dir.join("model.safetensors").is_file();
    let has_sharded_weights = dir.join("model.safetensors.index.json").is_file();
    if !has_single_weights && !has_sharded_weights {
        missing.push("model.safetensors (or model.safetensors.index.json)");
    }

    if !missing.is_empty() {
        return Err(VoxError::new(
            VoxErrorKind::ModelNotInstalled,
            format!(
                "incomplete Qwen3-ASR weights in {} (missing: {})",
                dir.display(),
                missing.join(", ")
            ),
        ));
    }
    Ok(())
}

/// Maps VoxDock ISO-style language codes into the language labels expected by Qwen3-ASR.
pub fn normalize_qwen_language(code: &str) -> Option<String> {
    let trimmed = code.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "auto" {
        return None;
    }
    let mapped = match trimmed.as_str() {
        "zh" | "zh-cn" | "zh-tw" | "chinese" => "chinese",
        "en" | "en-us" | "en-gb" | "english" => "english",
        "yue" | "cantonese" => "cantonese",
        "ja" | "jp" | "japanese" => "japanese",
        "ko" | "kr" | "korean" => "korean",
        "de" | "german" => "german",
        "fr" | "french" => "french",
        "es" | "spanish" => "spanish",
        other => other,
    };
    Some(mapped.to_string())
}

fn resolve_device(requested: ComputeBackend) -> (Device, ComputeBackend) {
    match requested {
        ComputeBackend::Metal => {
            #[cfg(target_os = "macos")]
            {
                match std::panic::catch_unwind(|| Device::new_metal(0)) {
                    Ok(Ok(dev)) => return (dev, ComputeBackend::Metal),
                    Ok(Err(err)) => {
                        tracing::warn!("Metal unavailable ({err}), falling back to CPU");
                    }
                    Err(_) => {
                        tracing::warn!("Metal probe panicked, falling back to CPU");
                    }
                }
            }
            (Device::Cpu, ComputeBackend::Cpu)
        }
        ComputeBackend::Cuda => {
            #[cfg(feature = "cuda")]
            {
                match std::panic::catch_unwind(|| Device::new_cuda(0)) {
                    Ok(Ok(dev)) => return (dev, ComputeBackend::Cuda),
                    Ok(Err(err)) => {
                        tracing::warn!("CUDA unavailable ({err}), falling back to CPU");
                    }
                    Err(_) => {
                        tracing::warn!("CUDA probe panicked, falling back to CPU");
                    }
                }
            }
            (Device::Cpu, ComputeBackend::Cpu)
        }
        ComputeBackend::Vulkan | ComputeBackend::Cpu => (Device::Cpu, ComputeBackend::Cpu),
    }
}

#[async_trait]
impl AsrBackend for Qwen3AsrBackend {
    fn spec(&self) -> &ModelSpec {
        &self.spec
    }

    fn effective_compute(&self) -> ComputeBackend {
        self.compute
    }

    fn runtime_label(&self) -> String {
        self.runtime_label.clone()
    }

    fn capabilities(&self) -> AsrCapabilities {
        AsrCapabilities {
            streaming: true,
            word_timestamps: false,
            language_detect: true,
            hotwords: false,
        }
    }

    async fn transcribe(&self, audio: &PcmBuffer, req: &AsrRequest) -> VoxResult<AsrResult> {
        if audio.samples.is_empty() {
            return Ok(AsrResult {
                text: String::new(),
                detected_language: None,
                segments: vec![],
                elapsed_ms: 0,
            });
        }
        if audio.format.sample_rate != 16_000 || audio.format.channels != 1 {
            return Err(VoxError::new(
                VoxErrorKind::InvalidInput,
                format!(
                    "Qwen3-ASR requires 16kHz mono PCM, got {}Hz {}ch",
                    audio.format.sample_rate, audio.format.channels
                ),
            ));
        }

        let samples = audio.samples.clone();
        let duration_ms = audio.duration_ms();
        let language = req.language.as_deref().and_then(normalize_qwen_language);
        let hotwords = req.hotwords.clone();

        let started = Instant::now();
        let (text, detected_language) = match &self.runtime {
            Qwen3AsrRuntime::LlamaServer(engine) => {
                let engine = Arc::clone(engine);
                tokio::task::spawn_blocking(move || {
                    let guard = engine.lock().map_err(|_| {
                        VoxError::new(VoxErrorKind::WorkerCrashed, "ASR llama-server mutex poisoned")
                    })?;
                    guard.transcribe_pcm(&samples, &hotwords)
                })
                .await
                .map_err(|err| {
                    VoxError::new(
                        VoxErrorKind::WorkerCrashed,
                        format!("Qwen3-ASR llama-server task panicked: {err}"),
                    )
                })??
            }
            Qwen3AsrRuntime::Candle(engine) => {
                let engine = Arc::clone(engine);
                let output = tokio::task::spawn_blocking(move || {
                    let mut opts = TranscribeOptions::default();
                    if let Some(lang) = language {
                        opts = opts.with_language(lang);
                    }
                    engine.transcribe_samples(&samples, opts)
                })
                .await
                .map_err(|err| {
                    VoxError::new(
                        VoxErrorKind::WorkerCrashed,
                        format!("Qwen3-ASR inference task panicked: {err}"),
                    )
                })?
                .map_err(|err| {
                    VoxError::new(
                        VoxErrorKind::Io,
                        format!("Qwen3-ASR inference failed: {err}"),
                    )
                })?;
                let detected = if output.language.trim().is_empty() {
                    None
                } else {
                    Some(output.language)
                };
                (output.text.trim().to_string(), detected)
            }
        };

        let elapsed_ms = started.elapsed().as_millis() as u64;
        tracing::info!(
            model = %self.spec.id,
            compute = ?self.compute,
            duration_ms,
            elapsed_ms,
            chars = text.chars().count(),
            "Qwen3-ASR transcription completed"
        );
        let segments = if text.is_empty() {
            vec![]
        } else {
            vec![TranscriptSegment {
                start_ms: 0,
                end_ms: duration_ms,
                text: text.clone(),
            }]
        };

        Ok(AsrResult {
            text,
            detected_language,
            segments,
            elapsed_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;
    use vox_core::AudioFormat;

    #[test]
    fn validates_missing_directory_and_incomplete_weights() {
        let missing = PathBuf::from("/tmp/voxdock-nonexistent-qwen3-asr-dir");
        let err = validate_weights_dir(&missing).unwrap_err();
        assert_eq!(err.kind, VoxErrorKind::ModelNotInstalled);

        let dir = tempdir().unwrap();
        fs::write(dir.path().join("config.json"), "{}").unwrap();
        let err = validate_weights_dir(dir.path()).unwrap_err();
        assert_eq!(err.kind, VoxErrorKind::ModelNotInstalled);
        assert!(err.message.contains("tokenizer.json"));
        assert!(err.message.contains("model.safetensors"));
    }

    #[test]
    fn accepts_single_and_sharded_weights_layouts() {
        let single = tempdir().unwrap();
        fs::write(single.path().join("config.json"), "{}").unwrap();
        fs::write(single.path().join("tokenizer.json"), "{}").unwrap();
        fs::write(single.path().join("model.safetensors"), "stub").unwrap();
        assert!(validate_weights_dir(single.path()).is_ok());

        let sharded = tempdir().unwrap();
        fs::write(sharded.path().join("config.json"), "{}").unwrap();
        fs::write(sharded.path().join("tokenizer.json"), "{}").unwrap();
        fs::write(sharded.path().join("model.safetensors.index.json"), "{}").unwrap();
        assert!(validate_weights_dir(sharded.path()).is_ok());
    }

    #[test]
    fn normalizes_iso_language_codes_for_qwen3() {
        assert_eq!(normalize_qwen_language("zh-CN").as_deref(), Some("chinese"));
        assert_eq!(normalize_qwen_language("en").as_deref(), Some("english"));
        assert_eq!(normalize_qwen_language("yue").as_deref(), Some("cantonese"));
        assert_eq!(normalize_qwen_language("auto"), None);
        assert_eq!(normalize_qwen_language("  "), None);
    }

    #[tokio::test]
    #[ignore = "requires local Qwen3-ASR weights via VOXDOCK_TEST_QWEN3_ASR_DIR"]
    async fn real_qwen3_asr_weights_transcribe_smoke() {
        let weights_dir = std::env::var("VOXDOCK_TEST_QWEN3_ASR_DIR")
            .expect("set VOXDOCK_TEST_QWEN3_ASR_DIR to local Qwen3-ASR directory");
        let backend = Qwen3AsrBackend::load(
            "qwen3-asr-0.6b",
            ComputeBackend::Metal,
            Some(&weights_dir),
        )
        .expect("load real Qwen3-ASR weights");

        let audio = PcmBuffer {
            format: AudioFormat::ASR_16K_MONO,
            samples: vec![0.0; 16_000],
        };
        let req = AsrRequest {
            model_id: "qwen3-asr-0.6b".into(),
            language: None,
            hotwords: vec![],
            timestamps: false,
        };
        let result = backend.transcribe(&audio, &req).await.expect("transcribe");
        println!(
            "Qwen3-ASR real smoke ({:?}): text={:?}, lang={:?}, elapsed={}ms",
            backend.effective_compute(),
            result.text,
            result.detected_language,
            result.elapsed_ms
        );
    }
}
