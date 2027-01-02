use crate::downloader::{
    DownloadProgress, ModelDownloadOutcome, download_file_resumable, hf_resolve_url,
};
use crate::lifecycle::compute_file_sha256;
use flate2::read::GzDecoder;
use std::fs;
use std::io;
use std::path::Path;
use vox_core::{ModelSpec, VoxError, VoxErrorKind, VoxResult};

fn hf_api_model_url(repo: &str) -> String {
    let base = std::env::var("HF_ENDPOINT")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://huggingface.co".to_string());
    format!("{base}/api/models/{repo}")
}

fn list_hf_repo_files(repo: &str) -> VoxResult<Vec<String>> {
    let api_url = hf_api_model_url(repo);
    let agent = ureq::Agent::new_with_defaults();
    let mut req = agent.get(&api_url);
    if let Ok(token) = std::env::var("HUGGING_FACE_HUB_TOKEN") {
        req = req.header("Authorization", &format!("Bearer {token}"));
    }
    let mut resp = req.call().map_err(|err| {
        VoxError::new(
            VoxErrorKind::Io,
            format!("failed querying HF repo {repo}: {err}"),
        )
    })?;
    let body = resp
        .body_mut()
        .read_to_string()
        .map_err(|err| VoxError::new(VoxErrorKind::Io, err.to_string()))?;
    let meta: serde_json::Value = serde_json::from_str(&body).map_err(|err| {
        VoxError::new(
            VoxErrorKind::InvalidInput,
            format!("invalid HF repo metadata for {repo}: {err}"),
        )
    })?;
    Ok(meta["siblings"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|s| s["rfilename"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

pub(crate) fn select_tinyasr_pack(filenames: &[String], lang: &str) -> Option<String> {
    let lang_lower = lang.to_ascii_lowercase();
    let candidates: Vec<&String> = filenames
        .iter()
        .filter(|f| {
            let l = f.to_ascii_lowercase();
            l.ends_with(".tzf.gz") || l.ends_with(".tzf")
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }
    // Exact stem match first (e.g. `zh.tzf.gz`, `yue.tzf.gz`)
    if let Some(found) = candidates.iter().find(|f| {
        let stem = Path::new(f.as_str())
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .trim_end_matches(".gz")
            .trim_end_matches(".tzf")
            .to_ascii_lowercase();
        stem == lang_lower
            || stem
                .split(['-', '_'])
                .any(|part| part == lang_lower)
    }) {
        return Some((*found).clone());
    }
    None
}

pub(crate) fn select_tinyasr_vad(filenames: &[String]) -> Option<String> {
    filenames
        .iter()
        .find(|f| {
            let l = f.to_ascii_lowercase();
            l.contains("silero_vad") && (l.ends_with(".onnx.gz") || l.ends_with(".onnx"))
        })
        .cloned()
}

fn gunzip_file(gz_path: &Path, out_path: &Path) -> VoxResult<()> {
    let input = fs::File::open(gz_path)?;
    let mut decoder = GzDecoder::new(input);
    let tmp = out_path.with_extension("tmp");
    let mut output = fs::File::create(&tmp)?;
    io::copy(&mut decoder, &mut output)?;
    fs::rename(&tmp, out_path)?;
    Ok(())
}

pub(crate) fn download_tinyasr_model<F>(
    spec: &ModelSpec,
    repo: &str,
    target_dir: &Path,
    on_progress: &F,
) -> VoxResult<ModelDownloadOutcome>
where
    F: Fn(DownloadProgress),
{
    let lang = spec
        .languages
        .first()
        .map(String::as_str)
        .unwrap_or("zh");
    let siblings = list_hf_repo_files(repo)?;
    let pack_remote = select_tinyasr_pack(&siblings, lang).ok_or_else(|| {
        VoxError::new(
            VoxErrorKind::InvalidInput,
            format!("no TinyASR .tzf pack for '{lang}' found in {repo}"),
        )
    })?;
    let vad_remote = select_tinyasr_vad(&siblings).ok_or_else(|| {
        VoxError::new(
            VoxErrorKind::InvalidInput,
            format!("no silero_vad.onnx(.gz) found in {repo}"),
        )
    })?;

    let mut total_bytes = 0u64;
    let mut verified_files: Vec<(String, String)> = Vec::new();

    // 1. Download and decompress ASR pack -> model.tzf
    let tzf_dest = target_dir.join("model.tzf");
    if !tzf_dest.is_file() {
        let url = hf_resolve_url(repo, &pack_remote);
        if pack_remote.ends_with(".gz") {
            let gz_dest = target_dir.join("model.tzf.gz");
            total_bytes +=
                download_file_resumable(&spec.id, &pack_remote, &url, &gz_dest, on_progress)?;
            gunzip_file(&gz_dest, &tzf_dest)?;
            let _ = fs::remove_file(&gz_dest);
        } else {
            total_bytes +=
                download_file_resumable(&spec.id, &pack_remote, &url, &tzf_dest, on_progress)?;
        }
    }
    verified_files.push(("model.tzf".into(), compute_file_sha256(&tzf_dest)?));

    // 2. Download and decompress Silero VAD -> silero_vad.onnx
    let vad_dest = target_dir.join("silero_vad.onnx");
    if !vad_dest.is_file() {
        let url = hf_resolve_url(repo, &vad_remote);
        if vad_remote.ends_with(".gz") {
            let gz_dest = target_dir.join("silero_vad.onnx.gz");
            total_bytes +=
                download_file_resumable(&spec.id, &vad_remote, &url, &gz_dest, on_progress)?;
            gunzip_file(&gz_dest, &vad_dest)?;
            let _ = fs::remove_file(&gz_dest);
        } else {
            total_bytes +=
                download_file_resumable(&spec.id, &vad_remote, &url, &vad_dest, on_progress)?;
        }
    }
    verified_files.push(("silero_vad.onnx".into(), compute_file_sha256(&vad_dest)?));

    let checksums_file = target_dir.join("checksums.sha256");
    let mut lines = String::new();
    for (name, sha) in &verified_files {
        lines.push_str(&format!("{sha}  {name}\n"));
    }
    fs::write(&checksums_file, lines)?;

    Ok(ModelDownloadOutcome {
        model_id: spec.id.clone(),
        target_dir: target_dir.to_path_buf(),
        total_bytes,
        checksums_file,
    })
}

pub(crate) fn select_preferred_gguf(
    filenames: &[String],
    preferred_precision: Option<&str>,
) -> Option<String> {
    let ggufs: Vec<&String> = filenames
        .iter()
        .filter(|f| f.to_ascii_lowercase().ends_with(".gguf"))
        .collect();
    if ggufs.is_empty() {
        return None;
    }
    if let Some(pref) = preferred_precision
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        && let Some(found) = ggufs
            .iter()
            .find(|f| f.to_ascii_lowercase().contains(&pref))
    {
        return Some((*found).clone());
    }
    for pref in ["q6_k", "q5_k_m", "q4_k_m", "q4_k_s", "q4_0", "q8_0"] {
        if let Some(found) = ggufs
            .iter()
            .find(|f| f.to_ascii_lowercase().contains(pref))
        {
            return Some((*found).clone());
        }
    }
    ggufs.first().map(|s| (*s).clone())
}

pub(crate) fn resolve_tokenizer_repo<'a>(repo: &'a str, siblings: &[String]) -> &'a str {
    if siblings.iter().any(|f| f == "tokenizer.json") {
        return repo;
    }
    repo.strip_suffix("-GGUF")
        .or_else(|| repo.strip_suffix("-gguf"))
        .unwrap_or(repo)
}

pub(crate) fn download_gguf_llm_model<F>(
    spec: &ModelSpec,
    repo: &str,
    target_dir: &Path,
    on_progress: &F,
) -> VoxResult<ModelDownloadOutcome>
where
    F: Fn(DownloadProgress),
{
    let siblings = list_hf_repo_files(repo)?;
    let gguf_name = select_preferred_gguf(&siblings, spec.precision.as_deref()).ok_or_else(|| {
        VoxError::new(
            VoxErrorKind::InvalidInput,
            format!("no .gguf file found in HuggingFace repo {repo}"),
        )
    })?;

    let mut total_bytes = 0u64;
    let mut verified_files: Vec<(String, String)> = Vec::new();

    let gguf_dest = target_dir.join(&gguf_name);
    if !gguf_dest.is_file() {
        let url = hf_resolve_url(repo, &gguf_name);
        total_bytes +=
            download_file_resumable(&spec.id, &gguf_name, &url, &gguf_dest, on_progress)?;
    }
    verified_files.push((gguf_name.clone(), compute_file_sha256(&gguf_dest)?));

    let tok_dest = target_dir.join("tokenizer.json");
    if !tok_dest.is_file() {
        let tok_repo = resolve_tokenizer_repo(repo, &siblings);
        let tok_url = hf_resolve_url(tok_repo, "tokenizer.json");
        total_bytes +=
            download_file_resumable(&spec.id, "tokenizer.json", &tok_url, &tok_dest, on_progress)?;
    }
    verified_files.push(("tokenizer.json".into(), compute_file_sha256(&tok_dest)?));

    let checksums_file = target_dir.join("checksums.sha256");
    let mut lines = String::new();
    for (name, sha) in &verified_files {
        lines.push_str(&format!("{sha}  {name}\n"));
    }
    fs::write(&checksums_file, lines)?;

    Ok(ModelDownloadOutcome {
        model_id: spec.id.clone(),
        target_dir: target_dir.to_path_buf(),
        total_bytes,
        checksums_file,
    })
}

pub(crate) fn select_asr_gguf_pair(filenames: &[String]) -> Option<(String, String)> {
    let ggufs: Vec<&String> = filenames
        .iter()
        .filter(|f| f.to_ascii_lowercase().ends_with(".gguf"))
        .collect();
    if ggufs.is_empty() {
        return None;
    }

    let mmprojs: Vec<&String> = ggufs
        .iter()
        .copied()
        .filter(|f| f.to_ascii_lowercase().contains("mmproj"))
        .collect();
    let models: Vec<&String> = ggufs
        .iter()
        .copied()
        .filter(|f| !f.to_ascii_lowercase().contains("mmproj"))
        .collect();

    let model = ["q8_0", "q6_k", "q5_k_m", "q4_k_m", "q4_k_s", "q4_0"]
        .iter()
        .find_map(|pref| {
            models
                .iter()
                .find(|f| f.to_ascii_lowercase().contains(pref))
                .copied()
        })
        .or_else(|| models.first().copied())?;

    let mmproj = ["q8_0", "q4_k_m", "f16", "bf16", "q5_k_m"]
        .iter()
        .find_map(|pref| {
            mmprojs
                .iter()
                .find(|f| f.to_ascii_lowercase().contains(pref))
                .copied()
        })
        .or_else(|| mmprojs.first().copied())?;

    Some((model.clone(), mmproj.clone()))
}

pub(crate) fn download_gguf_asr_model<F>(
    spec: &ModelSpec,
    repo: &str,
    target_dir: &Path,
    on_progress: &F,
) -> VoxResult<ModelDownloadOutcome>
where
    F: Fn(DownloadProgress),
{
    let siblings = list_hf_repo_files(repo)?;
    let (model_remote, mmproj_remote) = select_asr_gguf_pair(&siblings).ok_or_else(|| {
        VoxError::new(
            VoxErrorKind::InvalidInput,
            format!("no Qwen3-ASR .gguf + mmproj .gguf pair found in HuggingFace repo {repo}"),
        )
    })?;

    let mut total_bytes = 0u64;
    let mut verified_files: Vec<(String, String)> = Vec::new();

    for remote in [&model_remote, &mmproj_remote] {
        let local_name = Path::new(remote.as_str())
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(remote.as_str());
        let dest = target_dir.join(local_name);
        if !dest.is_file() {
            let url = hf_resolve_url(repo, remote);
            total_bytes +=
                download_file_resumable(&spec.id, local_name, &url, &dest, on_progress)?;
        }
        verified_files.push((local_name.to_string(), compute_file_sha256(&dest)?));
    }

    let checksums_file = target_dir.join("checksums.sha256");
    let mut lines = String::new();
    for (name, sha) in &verified_files {
        lines.push_str(&format!("{sha}  {name}\n"));
    }
    fs::write(&checksums_file, lines)?;

    Ok(ModelDownloadOutcome {
        model_id: spec.id.clone(),
        target_dir: target_dir.to_path_buf(),
        total_bytes,
        checksums_file,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_tinyasr_language_packs_and_vad() {
        let files = vec![
            "models/en-ru-uk.tzf.gz".into(),
            "models/zh.tzf.gz".into(),
            "models/yue.tzf.gz".into(),
            "models/silero_vad.onnx.gz".into(),
        ];
        assert_eq!(
            select_tinyasr_pack(&files, "zh").as_deref(),
            Some("models/zh.tzf.gz")
        );
        assert_eq!(
            select_tinyasr_pack(&files, "en").as_deref(),
            Some("models/en-ru-uk.tzf.gz")
        );
        assert_eq!(
            select_tinyasr_pack(&files, "yue").as_deref(),
            Some("models/yue.tzf.gz")
        );
        assert_eq!(
            select_tinyasr_vad(&files).as_deref(),
            Some("models/silero_vad.onnx.gz")
        );
    }

    #[test]
    fn prefers_manifest_precision_and_same_repo_tokenizer_when_selecting_llm_weights() {
        let files_06 = vec![
            "README.md".into(),
            "tokenizer.json".into(),
            "voxdock-polish-qwen3-0.6b-Q6_K.gguf".into(),
            "voxdock-polish-qwen3-0.6b-Q8_0.gguf".into(),
        ];
        assert_eq!(
            select_preferred_gguf(&files_06, Some("q6_k")).as_deref(),
            Some("voxdock-polish-qwen3-0.6b-Q6_K.gguf")
        );
        let files_17 = vec![
            "README.md".into(),
            "tokenizer.json".into(),
            "voxdock-polish-qwen3-1.7b-Q5_K_M.gguf".into(),
            "voxdock-polish-qwen3-1.7b-Q6_K.gguf".into(),
            "voxdock-polish-qwen3-1.7b-Q8_0.gguf".into(),
        ];
        assert_eq!(
            select_preferred_gguf(&files_17, Some("q5_k_m")).as_deref(),
            Some("voxdock-polish-qwen3-1.7b-Q5_K_M.gguf")
        );
        assert_eq!(
            select_preferred_gguf(&files_17, None).as_deref(),
            Some("voxdock-polish-qwen3-1.7b-Q6_K.gguf")
        );
        assert_eq!(
            resolve_tokenizer_repo("ssshier/VoxDock-Polish-Qwen3-0.6B-GGUF", &files_06),
            "ssshier/VoxDock-Polish-Qwen3-0.6B-GGUF"
        );
        assert_eq!(
            resolve_tokenizer_repo("Qwen/Qwen3-0.6B-GGUF", &["Qwen3-0.6B-Q4_K_M.gguf".into()]),
            "Qwen/Qwen3-0.6B"
        );
    }

    #[test]
    fn selects_q8_0_model_and_mmproj_for_official_qwen3_asr_gguf() {
        let files = vec![
            "README.md".into(),
            "Qwen3-ASR-1.7B-BF16.gguf".into(),
            "Qwen3-ASR-1.7B-Q8_0.gguf".into(),
            "mmproj-Qwen3-ASR-1.7B-BF16.gguf".into(),
            "mmproj-Qwen3-ASR-1.7B-Q8_0.gguf".into(),
        ];
        assert_eq!(
            select_asr_gguf_pair(&files),
            Some((
                "Qwen3-ASR-1.7B-Q8_0.gguf".into(),
                "mmproj-Qwen3-ASR-1.7B-Q8_0.gguf".into()
            ))
        );
    }
}
