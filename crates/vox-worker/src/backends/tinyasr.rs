use async_trait::async_trait;
use flate2::read::GzDecoder;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;
use vox_core::{
    AsrCapabilities, AsrRequest, AsrResult, ComputeBackend, ModelKind, ModelSpec, PcmBuffer,
    Quantization, TranscriptSegment, VoxError, VoxErrorKind, VoxResult,
};
use vox_models::AsrBackend;

/// Native CPU TinyASR backend (Apache-2.0, zero-dependency Rust runtime with built-in Silero VAD
/// and native context-phrase hotword biasing).
pub struct TinyAsrBackend {
    spec: ModelSpec,
    models: tinyasr::Models,
    default_lang: String,
}

impl TinyAsrBackend {
    pub fn load(
        model_id: &str,
        _compute: ComputeBackend,
        weights_dir: Option<&str>,
    ) -> VoxResult<Self> {
        let dir_str = weights_dir.ok_or_else(|| {
            VoxError::new(
                VoxErrorKind::ModelNotInstalled,
                format!("TinyASR model `{model_id}` requires a local weights directory"),
            )
        })?;
        let (asr_path, vad_path) = resolve_tinyasr_files(Path::new(dir_str))?;
        let asr_bytes = read_maybe_gzip(&asr_path)?;
        let vad_bytes = read_maybe_gzip(&vad_path)?;

        let models = tinyasr::Models::load(tinyasr::Files {
            asr: &asr_bytes,
            vad: &vad_bytes,
        })
        .map_err(|err| {
            VoxError::new(
                VoxErrorKind::InvalidInput,
                format!("load TinyASR weights failed: {err}"),
            )
        })?;

        let preferred_lang = target_lang_for_model(model_id);
        let available: Vec<String> = models.langs().iter().map(|s| s.to_string()).collect();
        let default_lang = if available.iter().any(|l| l == preferred_lang) {
            preferred_lang.to_string()
        } else {
            available
                .first()
                .cloned()
                .unwrap_or_else(|| preferred_lang.to_string())
        };

        let spec = ModelSpec {
            id: model_id.to_string(),
            display_name: model_id.to_string(),
            engine_family: "tinyasr".into(),
            kind: ModelKind::Asr,
            quantization: Quantization::Int4,
            precision: Some("int4".into()),
            min_vram_mb: 128,
            disk_size_mb: 35,
            hf_repo: Some("TelegramMessenger/TinyASR".into()),
            languages: if available.is_empty() {
                vec![default_lang.clone()]
            } else {
                available
            },
            files: vec![],
        };

        Ok(Self {
            spec,
            models,
            default_lang,
        })
    }

    fn pick_lang<'a>(&'a self, hint: Option<&'a str>) -> &'a str {
        if let Some(h) = hint {
            let trimmed = h.trim();
            if !trimmed.is_empty()
                && !trimmed.eq_ignore_ascii_case("auto")
                && self.spec.languages.iter().any(|l| l == trimmed)
            {
                return trimmed;
            }
        }
        self.default_lang.as_str()
    }
}

#[async_trait]
impl AsrBackend for TinyAsrBackend {
    fn spec(&self) -> &ModelSpec {
        &self.spec
    }

    fn effective_compute(&self) -> ComputeBackend {
        ComputeBackend::Cpu
    }

    fn runtime_label(&self) -> String {
        "tinyasr(Cpu)".to_string()
    }

    fn capabilities(&self) -> AsrCapabilities {
        AsrCapabilities {
            streaming: true,
            word_timestamps: true,
            language_detect: false,
            hotwords: true,
        }
    }

    async fn transcribe(&self, audio: &PcmBuffer, req: &AsrRequest) -> VoxResult<AsrResult> {
        let started = Instant::now();
        let samples = &audio.samples;
        let lang = self.pick_lang(req.language.as_deref());
        if samples.is_empty() {
            return Ok(AsrResult {
                text: String::new(),
                detected_language: Some(lang.to_string()),
                segments: vec![],
                elapsed_ms: started.elapsed().as_millis() as u64,
            });
        }

        let mut transcription =
            tinyasr::Transcription::new(&self.models, lang, tinyasr::DEFAULT_BEAM).map_err(
                |err| {
                    VoxError::new(
                        VoxErrorKind::WorkerCrashed,
                        format!("create TinyASR transcription failed: {err}"),
                    )
                },
            )?;

        if !req.hotwords.is_empty() {
            let phrases: Vec<&str> = req.hotwords.iter().map(String::as_str).collect();
            transcription.set_context_phrases(&phrases, tinyasr::DEFAULT_CONTEXT_SCORE);
        }

        transcription.push(samples);
        // Append 300ms trailing silence at 16 kHz so internal Silero VAD and beam decoder
        // cleanly flush the final syllable even when the user stops immediately after speaking.
        static TRAILING_SILENCE_16K: [f32; 4_800] = [0.0; 4_800];
        transcription.push(&TRAILING_SILENCE_16K);
        transcription.finish();

        let mut words: Vec<(String, bool, u64, u64)> = Vec::new();
        for piece in transcription {
            for w in piece {
                words.push((
                    w.text,
                    w.join,
                    (w.start * 1000.0).max(0.0) as u64,
                    (w.end * 1000.0).max(0.0) as u64,
                ));
            }
        }

        let text = join_word_tokens(&words);
        let segments = if text.is_empty() {
            vec![]
        } else {
            let start_ms = words.first().map(|w| w.2).unwrap_or(0);
            let end_ms = words
                .last()
                .map(|w| w.3)
                .unwrap_or_else(|| audio.duration_ms());
            vec![TranscriptSegment {
                start_ms,
                end_ms,
                text: text.clone(),
            }]
        };

        Ok(AsrResult {
            text,
            detected_language: Some(lang.to_string()),
            segments,
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    }
}

pub fn target_lang_for_model(model_id: &str) -> &'static str {
    match model_id {
        "tinyasr-en" => "en",
        "tinyasr-yue" => "yue",
        _ => "zh",
    }
}

pub fn resolve_tinyasr_files(dir: &Path) -> VoxResult<(PathBuf, PathBuf)> {
    if !dir.exists() || !dir.is_dir() {
        return Err(VoxError::new(
            VoxErrorKind::ModelNotInstalled,
            format!("TinyASR weights directory does not exist: {}", dir.display()),
        ));
    }
    let mut asr_file: Option<PathBuf> = None;
    let mut vad_file: Option<PathBuf> = None;

    for entry in std::fs::read_dir(dir)
        .map_err(|err| VoxError::new(VoxErrorKind::Io, format!("read TinyASR dir failed: {err}")))?
        .flatten()
    {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".tzf") || (lower.ends_with(".tzf.gz") && asr_file.is_none()) {
            asr_file = Some(path);
        } else if lower == "silero_vad.onnx"
            || (lower == "silero_vad.onnx.gz" && vad_file.is_none())
        {
            vad_file = Some(path);
        }
    }

    let asr = asr_file.ok_or_else(|| {
        VoxError::new(
            VoxErrorKind::ModelNotInstalled,
            format!("missing .tzf model file in {}", dir.display()),
        )
    })?;
    let vad = vad_file.ok_or_else(|| {
        VoxError::new(
            VoxErrorKind::ModelNotInstalled,
            format!("missing silero_vad.onnx in {}", dir.display()),
        )
    })?;
    Ok((asr, vad))
}

fn read_maybe_gzip(path: &Path) -> VoxResult<Vec<u8>> {
    let is_gz = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("gz"));
    if !is_gz {
        return std::fs::read(path).map_err(|err| {
            VoxError::new(
                VoxErrorKind::Io,
                format!("read {} failed: {err}", path.display()),
            )
        });
    }
    let file = File::open(path).map_err(|err| {
        VoxError::new(
            VoxErrorKind::Io,
            format!("open {} failed: {err}", path.display()),
        )
    })?;
    let mut decoder = GzDecoder::new(file);
    let mut out = Vec::new();
    decoder.read_to_end(&mut out).map_err(|err| {
        VoxError::new(
            VoxErrorKind::Io,
            format!("gunzip {} failed: {err}", path.display()),
        )
    })?;
    Ok(out)
}

pub fn join_word_tokens(words: &[(String, bool, u64, u64)]) -> String {
    let mut out = String::new();
    for (idx, (text, join, _, _)) in words.iter().enumerate() {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if idx > 0 && !*join && !out.is_empty() {
            out.push(' ');
        }
        out.push_str(trimmed);
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_tinyasr_model_ids_to_language_codes() {
        assert_eq!(target_lang_for_model("tinyasr-zh"), "zh");
        assert_eq!(target_lang_for_model("tinyasr-en"), "en");
        assert_eq!(target_lang_for_model("tinyasr-yue"), "yue");
    }

    #[test]
    fn resolves_plain_and_gzipped_tinyasr_weights() {
        let dir = tempfile::tempdir().unwrap();
        assert!(resolve_tinyasr_files(dir.path()).is_err());

        std::fs::write(dir.path().join("model.tzf.gz"), b"gz-stub").unwrap();
        std::fs::write(dir.path().join("silero_vad.onnx.gz"), b"vad-stub").unwrap();
        let (asr, vad) = resolve_tinyasr_files(dir.path()).unwrap();
        assert!(asr.ends_with("model.tzf.gz"));
        assert!(vad.ends_with("silero_vad.onnx.gz"));

        std::fs::write(dir.path().join("model.tzf"), b"plain").unwrap();
        std::fs::write(dir.path().join("silero_vad.onnx"), b"plain").unwrap();
        let (asr2, vad2) = resolve_tinyasr_files(dir.path()).unwrap();
        assert!(asr2.ends_with("model.tzf"));
        assert!(vad2.ends_with("silero_vad.onnx"));
    }

    #[test]
    fn joins_cjk_and_latin_tokens_cleanly() {
        let cjk = vec![
            ("你好".into(), true, 0, 200),
            ("世界".into(), true, 200, 400),
        ];
        assert_eq!(join_word_tokens(&cjk), "你好世界");

        let latin = vec![
            ("Hello".into(), false, 0, 200),
            ("world".into(), false, 200, 400),
        ];
        assert_eq!(join_word_tokens(&latin), "Hello world");
    }
}
