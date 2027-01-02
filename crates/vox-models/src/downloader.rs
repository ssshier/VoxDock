use crate::downloader_extra::{
    download_gguf_asr_model, download_gguf_llm_model, download_tinyasr_model,
};
use crate::lifecycle::compute_file_sha256;
use crate::tokenizer::ensure_qwen3_tokenizer_json;
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use vox_core::{ModelKind, ModelSpec, Quantization, VoxError, VoxErrorKind, VoxResult};

#[derive(Debug, Clone, PartialEq)]
pub struct DownloadProgress {
    pub model_id: String,
    pub file_name: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub ratio: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelDownloadOutcome {
    pub model_id: String,
    pub target_dir: PathBuf,
    pub total_bytes: u64,
    pub checksums_file: PathBuf,
}

pub fn hf_resolve_url(repo: &str, filename: &str) -> String {
    let base = std::env::var("HF_ENDPOINT")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://huggingface.co".to_string());
    format!("{base}/{repo}/resolve/main/{filename}")
}

/// Explicitly user-initiated, resumable Model Hub download into `<models_root>/<spec.dir_name()>`
/// (default `~/.VoxDock/models/<model_id>-<precision>`), supporting TinyASR packs, Qwen3-ASR
/// GGUF/safetensors, and GGUF LLM repositories. Never called implicitly at startup.
pub fn download_hf_model<F>(
    spec: &ModelSpec,
    models_root: &Path,
    on_progress: F,
) -> VoxResult<ModelDownloadOutcome>
where
    F: Fn(DownloadProgress),
{
    let repo = spec.hf_repo.as_deref().ok_or_else(|| {
        VoxError::new(
            VoxErrorKind::InvalidInput,
            format!("model '{}' has no hf_repo configured in manifest", spec.id),
        )
    })?;

    let target_dir = models_root.join(spec.dir_name());
    fs::create_dir_all(&target_dir)?;

    if spec.engine_family == "tinyasr" {
        return download_tinyasr_model(spec, repo, &target_dir, &on_progress);
    }
    if spec.kind == ModelKind::Llm {
        return download_gguf_llm_model(spec, repo, &target_dir, &on_progress);
    }
    if spec.engine_family == "qwen3-asr"
        && (repo.to_ascii_lowercase().contains("gguf") || spec.quantization == Quantization::Int4)
    {
        return download_gguf_asr_model(spec, repo, &target_dir, &on_progress);
    }

    // Qwen3-ASR safetensors download path
    let mut total_bytes = 0u64;
    let mut verified_files: Vec<(String, String)> = Vec::new();

    for meta_file in [
        "config.json",
        "tokenizer_config.json",
        "vocab.json",
        "merges.txt",
    ] {
        let dest = target_dir.join(meta_file);
        if !dest.is_file() {
            let url = hf_resolve_url(repo, meta_file);
            total_bytes +=
                download_file_resumable(&spec.id, meta_file, &url, &dest, &on_progress)?;
        }
        verified_files.push((meta_file.to_string(), compute_file_sha256(&dest)?));
    }

    let index_dest = target_dir.join("model.safetensors.index.json");
    let single_dest = target_dir.join("model.safetensors");
    let weight_files = if index_dest.is_file() {
        parse_shard_list(&index_dest)?
    } else if single_dest.is_file() {
        vec!["model.safetensors".to_string()]
    } else if try_download_optional(
        &hf_resolve_url(repo, "model.safetensors.index.json"),
        &index_dest,
    )? {
        parse_shard_list(&index_dest)?
    } else {
        vec!["model.safetensors".to_string()]
    };

    for wf in weight_files {
        let dest = target_dir.join(&wf);
        if !dest.is_file() {
            let url = hf_resolve_url(repo, &wf);
            total_bytes += download_file_resumable(&spec.id, &wf, &url, &dest, &on_progress)?;
        }
        verified_files.push((wf, compute_file_sha256(&dest)?));
    }

    ensure_qwen3_tokenizer_json(&target_dir)?;

    let checksums_file = target_dir.join("checksums.sha256");
    let mut lines = String::new();
    for (name, sha) in &verified_files {
        lines.push_str(&format!("{sha}  {name}\n"));
    }
    fs::write(&checksums_file, lines)?;

    Ok(ModelDownloadOutcome {
        model_id: spec.id.clone(),
        target_dir,
        total_bytes,
        checksums_file,
    })
}

fn parse_shard_list(index_path: &Path) -> VoxResult<Vec<String>> {
    let raw = fs::read_to_string(index_path)?;
    let val: serde_json::Value = serde_json::from_str(&raw).map_err(|err| {
        VoxError::new(
            VoxErrorKind::InvalidInput,
            format!("invalid safetensors index: {err}"),
        )
    })?;
    let mut shards = BTreeSet::new();
    if let Some(map) = val.get("weight_map").and_then(|v| v.as_object()) {
        for v in map.values() {
            if let Some(name) = v.as_str() {
                shards.insert(name.to_string());
            }
        }
    }
    Ok(shards.into_iter().collect())
}

fn try_download_optional(url: &str, dest: &Path) -> VoxResult<bool> {
    let agent = ureq::Agent::new_with_defaults();
    let mut req = agent.get(url);
    if let Ok(token) = std::env::var("HUGGING_FACE_HUB_TOKEN") {
        req = req.header("Authorization", &format!("Bearer {token}"));
    }
    match req.call() {
        Ok(mut resp) => {
            let bytes = resp
                .body_mut()
                .read_to_vec()
                .map_err(|err| VoxError::new(VoxErrorKind::Io, err.to_string()))?;
            fs::write(dest, bytes)?;
            Ok(true)
        }
        Err(ureq::Error::StatusCode(404)) => Ok(false),
        Err(err) => Err(VoxError::new(
            VoxErrorKind::Io,
            format!("HTTP request failed for {url}: {err}"),
        )),
    }
}

pub(crate) fn download_file_resumable<F>(
    model_id: &str,
    file_name: &str,
    url: &str,
    dest: &Path,
    on_progress: &F,
) -> VoxResult<u64>
where
    F: Fn(DownloadProgress),
{
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let part_path = dest.with_extension(format!(
        "{}.part",
        dest.extension().and_then(|e| e.to_str()).unwrap_or("bin")
    ));
    let existing = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);

    let agent = ureq::Agent::new_with_defaults();
    let mut req = agent.get(url);
    if existing > 0 {
        req = req.header("Range", &format!("bytes={existing}-"));
    }
    if let Ok(token) = std::env::var("HUGGING_FACE_HUB_TOKEN") {
        req = req.header("Authorization", &format!("Bearer {token}"));
    }

    let resp = req.call().map_err(|err| {
        VoxError::new(
            VoxErrorKind::Io,
            format!("failed downloading {file_name} from {url}: {err}"),
        )
    })?;

    let status = resp.status().as_u16();
    let content_len = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok());

    let (mut downloaded, total, mut file) = if status == 206 && existing > 0 {
        let f = OpenOptions::new().append(true).open(&part_path)?;
        (existing, content_len.map(|c| c + existing), f)
    } else {
        let f = fs::File::create(&part_path)?;
        (0u64, content_len, f)
    };

    let mut reader = resp.into_body().into_reader();
    let mut buf = [0u8; 64 * 1024];
    let mut last_reported = 0u64;

    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|err| VoxError::new(VoxErrorKind::Io, err.to_string()))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        downloaded += n as u64;

        if downloaded.saturating_sub(last_reported) >= 512 * 1024 || n < buf.len() {
            last_reported = downloaded;
            let ratio = total
                .filter(|&t| t > 0)
                .map(|t| (downloaded as f32 / t as f32).clamp(0.0, 1.0))
                .unwrap_or(0.0);
            on_progress(DownloadProgress {
                model_id: model_id.to_string(),
                file_name: file_name.to_string(),
                downloaded_bytes: downloaded,
                total_bytes: total,
                ratio,
            });
        }
    }

    file.flush()?;
    drop(file);
    fs::rename(&part_path, dest)?;

    on_progress(DownloadProgress {
        model_id: model_id.to_string(),
        file_name: file_name.to_string(),
        downloaded_bytes: downloaded,
        total_bytes: total.or(Some(downloaded)),
        ratio: 1.0,
    });

    Ok(downloaded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_huggingface_urls_cleanly() {
        let url = hf_resolve_url("TelegramMessenger/TinyASR", "models/zh.tzf.gz");
        assert!(url.ends_with("/TelegramMessenger/TinyASR/resolve/main/models/zh.tzf.gz"));
        let qwen_url = hf_resolve_url("Qwen/Qwen3-ASR-0.6B", "config.json");
        assert!(qwen_url.ends_with("/Qwen/Qwen3-ASR-0.6B/resolve/main/config.json"));
    }
}
