use serde::{Deserialize, Serialize};
use vox_core::{ModelKind, ModelSpec, VoxError, VoxErrorKind, VoxResult};

const DEFAULT_MANIFEST_TOML: &str = include_str!("../../../models/manifest.toml");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelManifest {
    pub schema_version: u32,
    pub models: Vec<ModelSpec>,
}

impl ModelManifest {
    pub fn bundled() -> VoxResult<Self> {
        Self::parse_toml(DEFAULT_MANIFEST_TOML)
    }

    pub fn parse_toml(raw: &str) -> VoxResult<Self> {
        toml::from_str(raw).map_err(|err| {
            VoxError::new(
                VoxErrorKind::InvalidInput,
                format!("invalid model manifest: {err}"),
            )
        })
    }

    pub fn find(&self, id: &str) -> Option<&ModelSpec> {
        self.models.iter().find(|m| m.id == id)
    }

    pub fn by_kind(&self, kind: ModelKind) -> Vec<&ModelSpec> {
        self.models.iter().filter(|m| m.kind == kind).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_manifest_contains_tinyasr_qwen_asr_and_custom_polish_slots() {
        let manifest = ModelManifest::bundled().unwrap();
        assert_eq!(manifest.schema_version, 1);
        assert!(manifest.find("tinyasr-zh").is_some());
        assert!(manifest.find("tinyasr-en").is_some());
        assert!(manifest.find("tinyasr-yue").is_some());
        assert!(manifest.find("qwen3-asr-0.6b").is_some());
        assert!(manifest.find("qwen3-asr-1.7b").is_some());
        assert_eq!(manifest.by_kind(ModelKind::Asr).len(), 5);
        assert_eq!(manifest.by_kind(ModelKind::Llm).len(), 2);
        assert!(manifest.find("voxdock-polish-qwen3-0.6b").is_some());
        assert!(manifest.find("voxdock-polish-qwen3-1.7b").is_some());
        assert!(manifest.find("rule-based-polisher").is_none());
    }
}
