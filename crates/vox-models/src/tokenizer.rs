use std::fs;
use std::path::{Path, PathBuf};
use vox_core::{VoxError, VoxErrorKind, VoxResult};

/// Ensures `tokenizer.json` exists in `model_dir`.
///
/// Official Qwen3-ASR repositories ship `vocab.json`, `merges.txt`, and `tokenizer_config.json`
/// instead of a pre-bundled `tokenizer.json`. When `tokenizer.json` is absent, this synthesizes
/// a compatible HuggingFace `tokenizer.json` locally on disk with zero network calls.
pub fn ensure_qwen3_tokenizer_json(model_dir: &Path) -> VoxResult<PathBuf> {
    let target = model_dir.join("tokenizer.json");
    if target.is_file() {
        return Ok(target);
    }

    let vocab_path = model_dir.join("vocab.json");
    let merges_path = model_dir.join("merges.txt");
    let cfg_path = model_dir.join("tokenizer_config.json");

    if !vocab_path.is_file() || !merges_path.is_file() || !cfg_path.is_file() {
        return Err(VoxError::new(
            VoxErrorKind::ModelNotInstalled,
            format!(
                "missing tokenizer.json (or vocab.json + merges.txt + tokenizer_config.json) in {}",
                model_dir.display()
            ),
        ));
    }

    let vocab = fs::read_to_string(&vocab_path)?;
    let merges = fs::read_to_string(&merges_path)?;
    let tok_config = fs::read_to_string(&cfg_path)?;
    let bytes = build_qwen3_tokenizer_json(&vocab, &merges, &tok_config)?;
    fs::write(&target, bytes)?;
    Ok(target)
}

pub fn has_tokenizer_files(model_dir: &Path) -> bool {
    model_dir.join("tokenizer.json").is_file()
        || (model_dir.join("vocab.json").is_file()
            && model_dir.join("merges.txt").is_file()
            && model_dir.join("tokenizer_config.json").is_file())
}

pub fn build_qwen3_tokenizer_json(
    vocab: &str,
    merges: &str,
    tok_config: &str,
) -> VoxResult<Vec<u8>> {
    let vocab_val: serde_json::Value = serde_json::from_str(vocab).map_err(|err| {
        VoxError::new(VoxErrorKind::InvalidInput, format!("invalid vocab.json: {err}"))
    })?;
    let merges_vec: Vec<&str> = merges
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .collect();
    let tok_cfg: serde_json::Value = serde_json::from_str(tok_config).map_err(|err| {
        VoxError::new(
            VoxErrorKind::InvalidInput,
            format!("invalid tokenizer_config.json: {err}"),
        )
    })?;

    let mut added_tokens: Vec<serde_json::Value> = Vec::new();
    if let Some(decoder_map) = tok_cfg["added_tokens_decoder"].as_object() {
        let mut entries: Vec<(u64, &serde_json::Value)> = decoder_map
            .iter()
            .filter_map(|(k, v)| k.parse::<u64>().ok().map(|id| (id, v)))
            .collect();
        entries.sort_by_key(|(id, _)| *id);
        for (id, v) in &entries {
            added_tokens.push(serde_json::json!({
                "id": id,
                "content": v["content"],
                "single_word": false,
                "lstrip": false,
                "rstrip": false,
                "normalized": false,
                "special": v["special"],
            }));
        }
    }

    let tokenizer_json = serde_json::json!({
        "version": "1.0",
        "truncation": null,
        "padding": null,
        "added_tokens": added_tokens,
        "normalizer": {"type": "NFC"},
        "pre_tokenizer": {
            "type": "Sequence",
            "pretokenizers": [
                {
                    "type": "Split",
                    "pattern": {"Regex": "(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\\r\\n\\p{L}\\p{N}]?\\p{L}+|\\p{N}| ?[^\\s\\p{L}\\p{N}]+[\\r\\n]*|\\s*[\\r\\n]+|\\s+(?!\\S)|\\s+"},
                    "behavior": "Isolated",
                    "invert": false
                },
                {
                    "type": "ByteLevel",
                    "add_prefix_space": false,
                    "trim_offsets": false,
                    "use_regex": false
                }
            ]
        },
        "post_processor": {
            "type": "ByteLevel",
            "add_prefix_space": false,
            "trim_offsets": false,
            "use_regex": false
        },
        "decoder": {
            "type": "ByteLevel",
            "add_prefix_space": false,
            "trim_offsets": false,
            "use_regex": false
        },
        "model": {
            "type": "BPE",
            "dropout": null,
            "unk_token": null,
            "continuing_subword_prefix": "",
            "end_of_word_suffix": "",
            "fuse_unk": false,
            "byte_fallback": false,
            "ignore_merges": false,
            "vocab": vocab_val,
            "merges": merges_vec
        }
    });

    serde_json::to_vec(&tokenizer_json).map_err(|err| {
        VoxError::new(
            VoxErrorKind::InvalidInput,
            format!("serialize tokenizer.json: {err}"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn synthesizes_tokenizer_json_from_qwen_vocab_and_merges() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("vocab.json"), r#"{"a":0,"b":1,"ab":2}"#).unwrap();
        fs::write(dir.path().join("merges.txt"), "#version: 0.2\na b\n").unwrap();
        fs::write(
            dir.path().join("tokenizer_config.json"),
            r#"{"added_tokens_decoder":{"151643":{"content":"<|endoftext|>","special":true}}}"#,
        )
        .unwrap();

        assert!(has_tokenizer_files(dir.path()));
        let path = ensure_qwen3_tokenizer_json(dir.path()).unwrap();
        assert!(path.is_file());

        let parsed: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(parsed["model"]["type"], "BPE");
        assert_eq!(parsed["added_tokens"][0]["id"], 151643);
    }
}
