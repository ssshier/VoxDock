use crate::backends::llama_server::LlamaServerEngine;
use crate::backends::polish_prompt::{
    build_app_prompt, compute_max_new_tokens, finalize_llm_output, resolve_intent,
};
use async_trait::async_trait;
use candle_core::quantized::gguf_file;
use candle_core::{Device, Tensor};
use candle_transformers::models::{quantized_qwen2, quantized_qwen3};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;
use tokenizers::Tokenizer;
use vox_core::{
    ComputeBackend, ModelKind, ModelSpec, PolishRequest, PolishResult, Quantization, VoxError,
    VoxErrorKind, VoxResult,
};
use vox_models::LlmPolisherBackend;

enum QuantizedQwen {
    Qwen3(quantized_qwen3::ModelWeights),
    Qwen2(quantized_qwen2::ModelWeights),
}

impl QuantizedQwen {
    fn forward(&mut self, input: &Tensor, offset: usize) -> candle_core::Result<Tensor> {
        match self {
            Self::Qwen3(m) => m.forward(input, offset),
            Self::Qwen2(m) => m.forward(input, offset),
        }
    }

    fn clear_kv_cache(&mut self) {
        if let Self::Qwen3(m) = self {
            m.clear_kv_cache();
        }
    }
}

struct LoadedCandleGguf {
    model: QuantizedQwen,
    tokenizer: Tokenizer,
    device: Device,
    eos_token_ids: Vec<u32>,
}

enum LlmRuntime {
    LlamaServer(LlamaServerEngine),
    Candle(Box<LoadedCandleGguf>),
}

/// Local fine-tuned GGUF text polisher supporting Qwen3 / Qwen2.5 models (`0.6B` / `1.7B`)
/// inside `vox-worker`. Prefers `llama-server` (Metal/CUDA FlashAttention + KV prefix reuse +
/// N-gram speculative lookup) and transparently falls back to embedded Candle GGUF.
pub struct LocalLlmBackend {
    spec: ModelSpec,
    effective_compute: ComputeBackend,
    runtime_label: String,
    runtime: Mutex<LlmRuntime>,
}

impl LocalLlmBackend {
    pub fn load(
        model_id: &str,
        compute: ComputeBackend,
        weights_dir: Option<&str>,
    ) -> VoxResult<Self> {
        let is_17b = model_id.contains("1.7b");
        let spec = ModelSpec {
            id: model_id.to_string(),
            display_name: model_id.to_string(),
            engine_family: "qwen3-llm".into(),
            kind: ModelKind::Llm,
            quantization: Quantization::Int8,
            precision: Some(if is_17b { "q5_k_m" } else { "q6_k" }.into()),
            min_vram_mb: if is_17b { 1600 } else { 768 },
            disk_size_mb: if is_17b { 1200 } else { 472 },
            hf_repo: None,
            languages: vec!["zh".into(), "en".into(), "ja".into(), "ko".into()],
            files: vec![],
        };

        let dir_str = weights_dir.ok_or_else(|| {
            VoxError::new(
                VoxErrorKind::ModelNotInstalled,
                format!("custom fine-tuned LLM `{model_id}` requires a GGUF weights directory"),
            )
        })?;
        let gguf_path = find_gguf_in_dir(Path::new(dir_str))?;

        if let Some(server) = LlamaServerEngine::try_start(&gguf_path, compute) {
            let effective_compute = server.effective_compute();
            let runtime_label = server.backend_label().to_string();
            return Ok(Self {
                spec,
                effective_compute,
                runtime_label,
                runtime: Mutex::new(LlmRuntime::LlamaServer(server)),
            });
        }

        let (gguf_path, tok_path) = validate_llm_weights_dir(Path::new(dir_str))?;
        let candle = load_candle_gguf(&gguf_path, &tok_path, compute)?;
        let effective_compute = match candle.device {
            Device::Metal(_) => ComputeBackend::Metal,
            Device::Cuda(_) => ComputeBackend::Cuda,
            Device::Cpu => ComputeBackend::Cpu,
        };
        let runtime_label = format!("candle({effective_compute:?})");
        Ok(Self {
            spec,
            effective_compute,
            runtime_label,
            runtime: Mutex::new(LlmRuntime::Candle(Box::new(candle))),
        })
    }

    fn run_gguf_polish(&self, req: &PolishRequest) -> VoxResult<PolishResult> {
        let started = Instant::now();
        let prompt = build_app_prompt(req);
        let mut guard = self
            .runtime
            .lock()
            .map_err(|_| VoxError::new(VoxErrorKind::WorkerCrashed, "LLM mutex poisoned"))?;

        let (decoded, engine_tag) = match &mut *guard {
            LlmRuntime::LlamaServer(server) => {
                let est_tokens = req.raw_text.chars().count().max(1);
                let max_new = compute_max_new_tokens(resolve_intent(req), est_tokens);
                let raw = server.complete(&prompt, max_new)?;
                let tag = server.backend_label().to_string();
                (raw, tag)
            }
            LlmRuntime::Candle(candle) => {
                let raw = run_candle_decode(candle, req, &prompt)?;
                (raw, "candle".into())
            }
        };

        let (final_text, fell_back) = finalize_llm_output(req, &decoded);
        Ok(PolishResult {
            raw_text: req.raw_text.clone(),
            polished_text: final_text,
            model_id: self.spec.id.clone(),
            applied_edits: vec![if fell_back {
                "fallback_raw_text".into()
            } else {
                format!("local_llm_polish:{engine_tag}")
            }],
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    }
}

fn load_candle_gguf(
    gguf_path: &Path,
    tok_path: &Path,
    compute: ComputeBackend,
) -> VoxResult<LoadedCandleGguf> {
    let device = select_device(compute);
    tracing::info!("loading Candle GGUF polisher on device {:?}", device);

    let mut file = File::open(gguf_path)
        .map_err(|err| VoxError::new(VoxErrorKind::Io, format!("open GGUF file failed: {err}")))?;
    let mut content = gguf_file::Content::read(&mut file).map_err(|err| {
        VoxError::new(
            VoxErrorKind::InvalidInput,
            format!("parse GGUF header failed: {err}"),
        )
    })?;
    normalize_gguf_tensor_shapes(&mut content);
    let arch = content
        .metadata
        .get("general.architecture")
        .and_then(|v| v.to_string().ok())
        .map(String::as_str)
        .unwrap_or("qwen3")
        .to_ascii_lowercase();

    let model = if arch.contains("qwen2") && !arch.contains("qwen3") {
        QuantizedQwen::Qwen2(
            quantized_qwen2::ModelWeights::from_gguf(content, &mut file, &device).map_err(
                |err| {
                    VoxError::new(
                        VoxErrorKind::InvalidInput,
                        format!("load quantized Qwen2 failed: {err}"),
                    )
                },
            )?,
        )
    } else {
        QuantizedQwen::Qwen3(
            quantized_qwen3::ModelWeights::from_gguf(content, &mut file, &device).map_err(
                |err| {
                    VoxError::new(
                        VoxErrorKind::InvalidInput,
                        format!("load quantized Qwen3 failed: {err}"),
                    )
                },
            )?,
        )
    };

    let tokenizer = Tokenizer::from_file(tok_path).map_err(|err| {
        VoxError::new(
            VoxErrorKind::InvalidInput,
            format!("load LLM tokenizer.json failed: {err}"),
        )
    })?;
    let mut eos_token_ids = Vec::new();
    for tok in ["<|im_end|>", "<|endoftext|>", "</s>"] {
        if let Some(id) = tokenizer.token_to_id(tok) {
            eos_token_ids.push(id);
        }
    }

    Ok(LoadedCandleGguf {
        model,
        tokenizer,
        device,
        eos_token_ids,
    })
}

fn run_candle_decode(
    candle: &mut LoadedCandleGguf,
    req: &PolishRequest,
    prompt: &str,
) -> VoxResult<String> {
    candle.model.clear_kv_cache();
    let encoding = candle.tokenizer.encode(prompt, true).map_err(|err| {
        VoxError::new(VoxErrorKind::InvalidInput, format!("tokenize failed: {err}"))
    })?;
    let prompt_tokens = encoding.get_ids();
    if prompt_tokens.is_empty() {
        return Ok(req.raw_text.clone());
    }

    let input_text_tokens = candle
        .tokenizer
        .encode(req.raw_text.as_str(), false)
        .map(|e| e.get_ids().len())
        .unwrap_or_else(|_| req.raw_text.chars().count());
    let max_new_tokens = compute_max_new_tokens(resolve_intent(req), input_text_tokens);

    let input = Tensor::new(prompt_tokens, &candle.device)
        .and_then(|t| t.unsqueeze(0))
        .map_err(map_candle_err)?;
    let logits = candle.model.forward(&input, 0).map_err(map_candle_err)?;
    let mut next_token = argmax_last_token(&logits)?;
    let mut generated = Vec::new();

    for offset in (prompt_tokens.len()..).take(max_new_tokens) {
        if candle.eos_token_ids.contains(&next_token) {
            break;
        }
        generated.push(next_token);
        let step = Tensor::new(&[next_token], &candle.device)
            .and_then(|t| t.unsqueeze(0))
            .map_err(map_candle_err)?;
        let logits = candle.model.forward(&step, offset).map_err(map_candle_err)?;
        next_token = argmax_last_token(&logits)?;
    }

    candle.tokenizer.decode(&generated, true).map_err(|err| {
        VoxError::new(VoxErrorKind::WorkerCrashed, format!("decode failed: {err}"))
    })
}

#[async_trait]
impl LlmPolisherBackend for LocalLlmBackend {
    fn spec(&self) -> &ModelSpec {
        &self.spec
    }

    fn effective_compute(&self) -> ComputeBackend {
        self.effective_compute
    }

    fn runtime_label(&self) -> String {
        self.runtime_label.clone()
    }

    async fn polish(&self, req: &PolishRequest) -> VoxResult<PolishResult> {
        if !req.options.enabled {
            return Ok(PolishResult {
                raw_text: req.raw_text.clone(),
                polished_text: req.raw_text.clone(),
                model_id: "disabled".into(),
                applied_edits: vec![],
                elapsed_ms: 0,
            });
        }
        self.run_gguf_polish(req)
    }
}

fn find_gguf_in_dir(dir: &Path) -> VoxResult<PathBuf> {
    if !dir.exists() || !dir.is_dir() {
        return Err(VoxError::new(
            VoxErrorKind::ModelNotInstalled,
            format!("LLM weights directory does not exist: {}", dir.display()),
        ));
    }
    std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gguf")))
        .ok_or_else(|| {
            VoxError::new(
                VoxErrorKind::ModelNotInstalled,
                format!("no .gguf weights file found in {}", dir.display()),
            )
        })
}

pub fn validate_llm_weights_dir(dir: &Path) -> VoxResult<(PathBuf, PathBuf)> {
    let gguf = find_gguf_in_dir(dir)?;
    let tok = dir.join("tokenizer.json");
    if !tok.exists() {
        return Err(VoxError::new(
            VoxErrorKind::ModelNotInstalled,
            format!("missing tokenizer.json in {}", dir.display()),
        ));
    }
    Ok((gguf, tok))
}

fn argmax_last_token(logits: &Tensor) -> VoxResult<u32> {
    let squeezed = match logits.dims().len() {
        3 => {
            let seq = logits.dim(1).map_err(map_candle_err)?;
            logits
                .narrow(1, seq.saturating_sub(1), 1)
                .and_then(|t| t.squeeze(0))
                .and_then(|t| t.squeeze(0))
                .map_err(map_candle_err)?
        }
        2 => logits.squeeze(0).map_err(map_candle_err)?,
        _ => logits.clone(),
    };
    squeezed
        .argmax(0)
        .and_then(|t| t.to_scalar::<u32>())
        .map_err(map_candle_err)
}

/// Strips leading singleton dimensions added when newer `llama-quantize` writes
/// 1D/2D tensors as 4D GGUF shapes (e.g. `[ne0, ne1, 1, 1]` reversed by Candle
/// into `[1, 1, ne1, ne0]`).
fn normalize_gguf_tensor_shapes(content: &mut gguf_file::Content) {
    for info in content.tensor_infos.values_mut() {
        let dims = info.shape.dims();
        if dims.len() > 2 && dims[0] == 1 {
            let trimmed: Vec<usize> = dims.iter().copied().skip_while(|&d| d == 1).collect();
            if !trimmed.is_empty() {
                info.shape = candle_core::Shape::from_dims(&trimmed);
            }
        }
    }
}

fn select_device(compute: ComputeBackend) -> Device {
    #[cfg(target_os = "macos")]
    if matches!(compute, ComputeBackend::Metal) {
        match std::panic::catch_unwind(|| Device::new_metal(0)) {
            Ok(Ok(dev)) => return dev,
            Ok(Err(err)) => tracing::warn!("Metal init failed ({err}); falling back to CPU"),
            Err(_) => tracing::warn!("Metal init panicked; falling back to CPU"),
        }
    }
    #[cfg(feature = "cuda")]
    if matches!(compute, ComputeBackend::Cuda)
        && let Ok(Ok(dev)) = std::panic::catch_unwind(|| Device::new_cuda(0))
    {
        return dev;
    }
    let _ = compute;
    Device::Cpu
}

fn map_candle_err(err: candle_core::Error) -> VoxError {
    VoxError::new(
        VoxErrorKind::WorkerCrashed,
        format!("local LLM inference failed: {err}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::PolishOptions;

    #[test]
    fn strips_qwen3_think_blocks_and_validates_gguf_dir() {
        assert_eq!(
            crate::backends::polish_prompt::strip_think_blocks(
                "<think>internal reasoning</think>\n最终精修文本。"
            ),
            "最终精修文本。"
        );
        let dir = tempfile::tempdir().unwrap();
        assert!(validate_llm_weights_dir(dir.path()).is_err());
        std::fs::write(dir.path().join("voxdock-polish-qwen3-0.6b-Q6_K.gguf"), b"stub").unwrap();
        std::fs::write(dir.path().join("tokenizer.json"), b"{}").unwrap();
        assert!(validate_llm_weights_dir(dir.path()).is_ok());
    }

    #[test]
    #[ignore = "requires local GGUF LLM weights via VOXDOCK_TEST_LLM_DIR"]
    fn real_local_llm_gguf_polish_smoke() {
        let dir = std::env::var("VOXDOCK_TEST_LLM_DIR").expect("set VOXDOCK_TEST_LLM_DIR");
        let backend =
            LocalLlmBackend::load("voxdock-polish-qwen3-0.6b", ComputeBackend::Cpu, Some(&dir))
                .expect("load GGUF LLM");
        let req = PolishRequest {
            model_id: "voxdock-polish-qwen3-0.6b".into(),
            raw_text: "嗯那个周三开会不对改到周四下午三点".into(),
            selected_text: None,
            options: PolishOptions::default(),
            hotwords: vec!["VoxDock".into()],
            app_context: None,
        };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let res = rt.block_on(backend.polish(&req)).unwrap();
        assert!(!res.polished_text.trim().is_empty());
    }
}
