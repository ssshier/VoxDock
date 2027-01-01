use serde::{Deserialize, Serialize};
use thiserror::Error;

pub type VoxResult<T> = Result<T, VoxError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoxErrorKind {
    ModelNotInstalled,
    InsufficientMemory,
    PermissionDenied,
    AudioDeviceUnavailable,
    WorkerCrashed,
    Cancelled,
    InvalidInput,
    Io,
}

#[derive(Debug, Clone, Error, Serialize, Deserialize, PartialEq, Eq)]
#[error("[{kind:?}] {message}")]
pub struct VoxError {
    pub kind: VoxErrorKind,
    pub message: String,
    #[serde(default)]
    pub recoverable: bool,
}

impl VoxError {
    pub fn new(kind: VoxErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            recoverable: !matches!(kind, VoxErrorKind::Io),
        }
    }

    pub fn with_recoverable(mut self, recoverable: bool) -> Self {
        self.recoverable = recoverable;
        self
    }
}

impl From<std::io::Error> for VoxError {
    fn from(err: std::io::Error) -> Self {
        Self::new(VoxErrorKind::Io, err.to_string())
    }
}
