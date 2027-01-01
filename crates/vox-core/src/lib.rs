pub mod asr;
pub mod audio;
pub mod error;
pub mod ipc;
pub mod model;
pub mod polish;
pub mod settings;

pub use asr::{AsrCapabilities, AsrRequest, AsrResult, ExportFormat, HotwordEntry, TranscriptSegment};
pub use audio::{AudioExportFormat, AudioFormat, LevelMeter, PcmBuffer};
pub use error::{VoxError, VoxErrorKind, VoxResult};
pub use ipc::{IPC_PROTOCOL_VERSION, IpcEnvelope, WorkerEvent, WorkerRequest, WorkerResponse};
pub use model::{ComputeBackend, ModelKind, ModelSpec, Quantization, VramPolicy};
pub use polish::{
    DictationStats, PolishOptions, PolishRequest, PolishResult, PolishTone, VoiceWorkflowMode,
    count_text_units,
};
pub use settings::{AppRule, AppSettings, DictationMode, FontScale, InjectionStrategy, ThemePreference};

use std::path::{Component, Path, PathBuf};

/// Sanitizes a relative sub-path against traversal (`..`, root, or prefix components).
pub fn sanitize_relative_path(raw: &str) -> VoxResult<PathBuf> {
    let path = Path::new(raw);
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(VoxError::new(
                    VoxErrorKind::InvalidInput,
                    format!("unsafe relative path: {raw}"),
                ));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(VoxError::new(
            VoxErrorKind::InvalidInput,
            "relative path cannot be empty",
        ));
    }
    Ok(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_relative_path_allows_normal_nested_paths() {
        let p = sanitize_relative_path("tinyasr-zh/zh.tzf").unwrap();
        assert_eq!(p, PathBuf::from("tinyasr-zh/zh.tzf"));
    }

    #[test]
    fn sanitize_relative_path_rejects_traversal_and_absolute() {
        assert!(sanitize_relative_path("../secret.bin").is_err());
        assert!(sanitize_relative_path("/etc/passwd").is_err());
        assert!(sanitize_relative_path("").is_err());
    }
}
