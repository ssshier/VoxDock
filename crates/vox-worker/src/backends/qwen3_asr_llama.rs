use crate::backends::llama_server::{
    Endpoint, apply_cuda_runtime_path, cleanup_endpoint, find_llama_server_binary,
    http_post_bytes, http_request, prepare_endpoint,
};
use serde_json::json;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use vox_core::{ComputeBackend, VoxError, VoxErrorKind, VoxResult};

/// Managed `llama-server` multimodal sidecar for quantized Qwen3-ASR GGUF (`Q8_0` / `Q4_K_M` +
/// `mmproj`). Uses the same cross-platform transport as the GGUF polisher (Unix domain socket on
/// macOS/Linux, localhost TCP + `CREATE_NO_WINDOW` on Windows) so macOS Metal and Windows
/// CUDA/Vulkan work out of the box with a single official GGUF format.
pub struct LlamaServerAsrEngine {
    child: Child,
    endpoint: Endpoint,
    backend_label: String,
    effective_compute: ComputeBackend,
}

impl LlamaServerAsrEngine {
    pub fn try_start(
        model_gguf: &Path,
        mmproj_gguf: &Path,
        compute: ComputeBackend,
    ) -> VoxResult<Self> {
        let bin = find_llama_server_binary().ok_or_else(|| {
            VoxError::new(
                VoxErrorKind::ModelNotInstalled,
                "llama-server binary not found; required for Qwen3-ASR GGUF models",
            )
        })?;
        let ngl = match compute {
            ComputeBackend::Metal | ComputeBackend::Cuda | ComputeBackend::Vulkan => "99",
            ComputeBackend::Cpu => "0",
        };
        let label = format!("llama-server-asr({compute:?})");
        let gpu_opt: &[&str] = &["-fa", "on", "--jinja", "--offline"];
        let gpu_min: &[&str] = &["--jinja"];
        let cpu_opt: &[&str] = &["--device", "none", "--jinja", "--offline"];
        let cpu_min: &[&str] = &["--device", "none"];

        let mut plans: Vec<(&str, &[&str], &str, ComputeBackend)> = Vec::new();
        if ngl != "0" {
            plans.push((ngl, gpu_opt, &label, compute));
            plans.push((ngl, gpu_min, &label, compute));
            plans.push((ngl, &[], &label, compute));
            plans.push(("0", cpu_opt, "llama-server-asr(CpuFallback)", ComputeBackend::Cpu));
            plans.push(("0", cpu_min, "llama-server-asr(CpuFallback)", ComputeBackend::Cpu));
            plans.push(("0", &[], "llama-server-asr(CpuFallback)", ComputeBackend::Cpu));
        } else {
            plans.push(("0", cpu_opt, &label, ComputeBackend::Cpu));
            plans.push(("0", cpu_min, &label, ComputeBackend::Cpu));
            plans.push(("0", &[], &label, ComputeBackend::Cpu));
        }

        let mut first_err: Option<String> = None;
        let mut last_err = String::from("unknown error");
        for (layers, args, tier_label, eff_compute) in plans {
            match Self::spawn_and_wait(
                &bin,
                model_gguf,
                mmproj_gguf,
                layers,
                args,
                tier_label,
                eff_compute,
            ) {
                Ok(engine) => return Ok(engine),
                Err(err) => {
                    tracing::debug!(
                        tier = tier_label,
                        layers,
                        error = %err,
                        "llama-server ASR startup tier failed"
                    );
                    if first_err.is_none() {
                        first_err = Some(format!("{tier_label}: {err}"));
                    }
                    last_err = format!("{tier_label}: {err}");
                }
            }
        }

        let summary = match first_err {
            Some(ref first) if first != &last_err => format!("first=({first}); last=({last_err})"),
            _ => last_err,
        };
        Err(VoxError::new(
            VoxErrorKind::WorkerCrashed,
            format!(
                "failed to start llama-server for Qwen3-ASR GGUF ({}): {summary}",
                model_gguf.display()
            ),
        ))
    }

    pub fn effective_compute(&self) -> ComputeBackend {
        self.effective_compute
    }

    pub fn backend_label(&self) -> &str {
        &self.backend_label
    }

    pub fn transcribe_pcm(
        &self,
        samples_16k_mono: &[f32],
        hotwords: &[String],
    ) -> VoxResult<(String, Option<String>)> {
        let wav_bytes = encode_wav_16k_mono(samples_16k_mono);
        let audio_b64 = encode_base64(&wav_bytes);
        let system_context = build_asr_system_context(hotwords);

        let chat_body = json!({
            "model": "qwen3-asr",
            "messages": [
                { "role": "system", "content": system_context },
                {
                    "role": "user",
                    "content": [
                        {
                            "type": "input_audio",
                            "input_audio": {
                                "data": audio_b64,
                                "format": "wav"
                            }
                        }
                    ]
                }
            ],
            "temperature": 0.0,
            "top_k": 1,
            "max_tokens": 512,
            "stream": false
        })
        .to_string();

        if let Ok((200, resp_body)) =
            http_request(&self.endpoint, "POST", "/v1/chat/completions", Some(&chat_body))
            && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&resp_body)
            && let Some(content) = parsed
                .get("choices")
                .and_then(|c| c.get(0))
                .and_then(|c| c.get("message"))
                .and_then(|m| m.get("content"))
                .and_then(|v| v.as_str())
        {
            return Ok(parse_qwen_asr_output(content));
        }

        // Compatibility fallback for builds that only route audio through /v1/audio/transcriptions.
        let boundary = "----VoxDockAudioBoundary7MA4YWxkTrZu0gW";
        let multipart = build_audio_multipart(boundary, &wav_bytes);
        let content_type = format!("multipart/form-data; boundary={boundary}");
        let (status, resp_body) = http_post_bytes(
            &self.endpoint,
            "/v1/audio/transcriptions",
            &content_type,
            &multipart,
        )?;
        if status != 200 {
            return Err(VoxError::new(
                VoxErrorKind::WorkerCrashed,
                format!("llama-server ASR returned HTTP {status}: {resp_body}"),
            ));
        }
        let parsed: serde_json::Value = serde_json::from_str(&resp_body).map_err(|err| {
            VoxError::new(
                VoxErrorKind::WorkerCrashed,
                format!("parse llama-server ASR response failed: {err}"),
            )
        })?;
        let raw_text = parsed
            .get("text")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        Ok(parse_qwen_asr_output(raw_text))
    }

    fn spawn_and_wait(
        bin: &Path,
        model_gguf: &Path,
        mmproj_gguf: &Path,
        ngl: &str,
        extra_args: &[&str],
        label: &str,
        effective_compute: ComputeBackend,
    ) -> Result<Self, String> {
        let (endpoint, bind_args) = prepare_endpoint()?;
        let mut cmd = Command::new(bin);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        apply_cuda_runtime_path(&mut cmd);
        cmd.arg("-m")
            .arg(model_gguf)
            .arg("--mmproj")
            .arg(mmproj_gguf)
            .args(["-c", "2048", "-np", "1", "-ngl", ngl, "--no-ui"])
            .args(&bind_args)
            .args(extra_args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| format!("spawn failed: {e}"))?;
        let stderr_tail = spawn_stderr_tail_drain(child.stderr.take());
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            if let Ok(Some(exit)) = child.try_wait() {
                cleanup_endpoint(&endpoint);
                std::thread::sleep(Duration::from_millis(10));
                let detail = read_stderr_tail(&stderr_tail);
                return Err(if detail.is_empty() {
                    format!("exited early with {exit}")
                } else {
                    format!("exited early with {exit}: {detail}")
                });
            }
            if let Ok((200, _)) = http_request(&endpoint, "GET", "/health", None) {
                tracing::info!(
                    "loaded Qwen3-ASR GGUF via {label} ({}, mmproj={})",
                    model_gguf.display(),
                    mmproj_gguf.display()
                );
                return Ok(Self {
                    child,
                    endpoint,
                    backend_label: label.to_string(),
                    effective_compute,
                });
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        let _ = child.kill();
        let _ = child.wait();
        cleanup_endpoint(&endpoint);
        let detail = read_stderr_tail(&stderr_tail);
        Err(if detail.is_empty() {
            "health check timed out after 30s".into()
        } else {
            format!("health check timed out after 30s: {detail}")
        })
    }
}

impl Drop for LlamaServerAsrEngine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        cleanup_endpoint(&self.endpoint);
    }
}

/// Locates a `(model.gguf, mmproj.gguf)` pair inside `dir`, preferring official `Q8_0` weights
/// while remaining compatible with custom `Q4_K_M` quantizations.
pub fn find_asr_gguf_pair(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    if !dir.is_dir() {
        return None;
    }
    let mut ggufs: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("gguf"))
        })
        .collect();
    ggufs.sort();

    let mmprojs: Vec<&PathBuf> = ggufs
        .iter()
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().contains("mmproj"))
        })
        .collect();
    let models: Vec<&PathBuf> = ggufs
        .iter()
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !n.to_ascii_lowercase().contains("mmproj"))
        })
        .collect();

    let pick_by_pref = |list: &[&PathBuf], prefs: &[&str]| -> Option<PathBuf> {
        for pref in prefs {
            if let Some(found) = list.iter().find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.to_ascii_lowercase().contains(pref))
            }) {
                return Some((*found).clone());
            }
        }
        list.first().map(|p| (*p).clone())
    };

    let model = pick_by_pref(&models, &["q8_0", "q6_k", "q5_k_m", "q4_k_m", "q4_k_s", "q4_0"])?;
    let mmproj = pick_by_pref(&mmprojs, &["q8_0", "q4_k_m", "f16", "bf16", "q5_k_m"])?;
    Some((model, mmproj))
}

fn build_asr_system_context(hotwords: &[String]) -> String {
    let clean_words: Vec<&str> = hotwords
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .take(32)
        .collect();
    clean_words.join(", ")
}

/// Continuously drains child stderr on a background thread so the pipe never fills up and blocks
/// a long-lived `llama-server`, while retaining the last ~400 bytes for startup failure diagnostics.
fn spawn_stderr_tail_drain(stderr: Option<std::process::ChildStderr>) -> Arc<Mutex<Vec<u8>>> {
    let tail = Arc::new(Mutex::new(Vec::new()));
    let Some(mut pipe) = stderr else {
        return tail;
    };
    let tail_bg = Arc::clone(&tail);
    let _ = std::thread::Builder::new()
        .name("llama-asr-stderr".into())
        .spawn(move || {
            let mut buf = [0u8; 512];
            while let Ok(n) = pipe.read(&mut buf) {
                if n == 0 {
                    break;
                }
                if let Ok(mut guard) = tail_bg.lock() {
                    guard.extend_from_slice(&buf[..n]);
                    if guard.len() > 400 {
                        let excess = guard.len() - 400;
                        guard.drain(..excess);
                    }
                }
            }
        });
    tail
}

fn read_stderr_tail(tail: &Arc<Mutex<Vec<u8>>>) -> String {
    tail.lock()
        .map(|bytes| {
            String::from_utf8_lossy(&bytes)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .unwrap_or_default()
}

/// Parses Qwen3-ASR formatted output (`language Chinese<asr_text>你好`) or plain transcript text.
pub fn parse_qwen_asr_output(raw: &str) -> (String, Option<String>) {
    let trimmed = raw.trim();
    if let Some(pos) = trimmed.find("<asr_text>") {
        let prefix = trimmed[..pos].trim();
        let text = trimmed[pos + "<asr_text>".len()..].trim().to_string();
        let lang = prefix
            .strip_prefix("language ")
            .or_else(|| prefix.strip_prefix("Language "))
            .unwrap_or(prefix)
            .trim();
        let detected = if lang.is_empty() {
            None
        } else {
            Some(lang.to_ascii_lowercase())
        };
        return (text, detected);
    }
    (trimmed.to_string(), None)
}

pub fn encode_wav_16k_mono(samples: &[f32]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&16_000u32.to_le_bytes()); // sample rate
    out.extend_from_slice(&32_000u32.to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let pcm = (clamped * 32767.0).round() as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    out
}

fn build_audio_multipart(boundary: &str, wav_bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(wav_bytes.len() + 256);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nqwen3-asr\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn finds_official_q8_0_model_and_mmproj_pair_in_directory() {
        let dir = tempdir().unwrap();
        assert!(find_asr_gguf_pair(dir.path()).is_none());

        std::fs::write(dir.path().join("Qwen3-ASR-0.6B-Q8_0.gguf"), b"m").unwrap();
        assert!(find_asr_gguf_pair(dir.path()).is_none());

        std::fs::write(dir.path().join("mmproj-Qwen3-ASR-0.6B-Q8_0.gguf"), b"p").unwrap();
        let (model, mmproj) = find_asr_gguf_pair(dir.path()).unwrap();
        assert!(model.ends_with("Qwen3-ASR-0.6B-Q8_0.gguf"));
        assert!(mmproj.ends_with("mmproj-Qwen3-ASR-0.6B-Q8_0.gguf"));
    }

    #[test]
    fn parses_tagged_and_plain_qwen3_asr_outputs() {
        let (text, lang) = parse_qwen_asr_output("language Chinese<asr_text>你好，VoxDock。");
        assert_eq!(text, "你好，VoxDock。");
        assert_eq!(lang.as_deref(), Some("chinese"));

        let (plain, no_lang) = parse_qwen_asr_output("  Hello world  ");
        assert_eq!(plain, "Hello world");
        assert_eq!(no_lang, None);
    }

    #[test]
    fn builds_hotword_only_system_context() {
        assert_eq!(build_asr_system_context(&[]), "");
        assert_eq!(
            build_asr_system_context(&[" VoxDock ".into(), "".into(), "Qwen3".into()]),
            "VoxDock, Qwen3"
        );
    }

    #[test]
    fn encodes_valid_16k_wav_and_base64() {
        let wav = encode_wav_16k_mono(&[0.0, 0.5, -0.5]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 6);
        assert_eq!(encode_base64(b"Vox"), "Vm94");
        assert_eq!(encode_base64(b"Hi"), "SGk=");
    }
}
