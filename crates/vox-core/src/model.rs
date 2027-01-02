use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    Asr,
    Llm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComputeBackend {
    Metal,
    Cuda,
    Vulkan,
    Cpu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quantization {
    Int4,
    Int8,
    Fp16,
    Bf16,
    Fp32,
}

impl Quantization {
    pub const fn as_slug(self) -> &'static str {
        match self {
            Self::Int4 => "int4",
            Self::Int8 => "int8",
            Self::Fp16 => "fp16",
            Self::Bf16 => "bf16",
            Self::Fp32 => "fp32",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum VramPolicy {
    Resident,
    IdleUnload { idle_secs: u64 },
}

impl Default for VramPolicy {
    fn default() -> Self {
        Self::IdleUnload { idle_secs: 300 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelFileEntry {
    pub relative_path: String,
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSpec {
    pub id: String,
    pub display_name: String,
    pub engine_family: String,
    pub kind: ModelKind,
    pub quantization: Quantization,
    /// Exact precision tag used in directory naming (e.g. `q8_0`, `q6_k`, `int4`).
    #[serde(default)]
    pub precision: Option<String>,
    pub min_vram_mb: u64,
    pub disk_size_mb: u64,
    #[serde(default)]
    pub hf_repo: Option<String>,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub files: Vec<ModelFileEntry>,
}

impl ModelSpec {
    /// Returns the normalized lowercase precision tag (e.g. `q8_0`, `q6_k`, `int4`).
    pub fn precision_slug(&self) -> String {
        if let Some(ref raw) = self.precision {
            let cleaned: String = raw
                .trim()
                .to_ascii_lowercase()
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' {
                        c
                    } else {
                        '-'
                    }
                })
                .collect();
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
        self.quantization.as_slug().to_string()
    }

    /// Returns the local directory name including precision, e.g. `qwen3-asr-0.6b-q8_0`.
    pub fn dir_name(&self) -> String {
        let slug = self.precision_slug();
        let suffix = format!("-{slug}");
        if self.id.to_ascii_lowercase().ends_with(&suffix) {
            self.id.clone()
        } else {
            format!("{}-{slug}", self.id)
        }
    }
}
