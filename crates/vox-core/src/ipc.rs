use crate::asr::{AsrRequest, AsrResult};
use crate::audio::PcmBuffer;
use crate::error::VoxError;
use crate::model::{ComputeBackend, ModelKind};
use crate::polish::{PolishRequest, PolishResult};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const IPC_PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IpcEnvelope<T> {
    #[serde(default = "default_protocol_version")]
    pub version: u32,
    pub request_id: Uuid,
    pub payload: T,
}

impl<T> IpcEnvelope<T> {
    pub fn new(payload: T) -> Self {
        Self {
            version: IPC_PROTOCOL_VERSION,
            request_id: Uuid::new_v4(),
            payload,
        }
    }

    pub fn with_id(request_id: Uuid, payload: T) -> Self {
        Self {
            version: IPC_PROTOCOL_VERSION,
            request_id,
            payload,
        }
    }
}

fn default_protocol_version() -> u32 {
    IPC_PROTOCOL_VERSION
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum WorkerRequest {
    Ping,
    LoadModel {
        model_id: String,
        kind: ModelKind,
        backend: ComputeBackend,
        #[serde(default)]
        weights_dir: Option<String>,
    },
    UnloadModel {
        model_id: String,
    },
    Transcribe {
        request: AsrRequest,
        audio: PcmBuffer,
    },
    Cancel {
        target_request_id: Uuid,
    },
    PolishText {
        request: PolishRequest,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum WorkerResponse {
    Pong {
        worker_version: String,
        #[serde(default)]
        loaded_models: Vec<String>,
    },
    ModelLoaded {
        model_id: String,
        vram_mb: u64,
        #[serde(default)]
        effective_backend: Option<ComputeBackend>,
        #[serde(default)]
        runtime_label: Option<String>,
    },
    ModelUnloaded {
        model_id: String,
    },
    Transcribed {
        result: AsrResult,
    },
    Cancelled {
        target_request_id: Uuid,
    },
    Error {
        error: VoxError,
    },
    Polished {
        result: PolishResult,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum WorkerEvent {
    Progress { request_id: Uuid, ratio: f32 },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_envelope_round_trip_and_default_version() {
        let env = IpcEnvelope::new(WorkerRequest::Ping);
        assert_eq!(env.version, IPC_PROTOCOL_VERSION);

        let json = serde_json::to_string(&env).unwrap();
        let decoded: IpcEnvelope<WorkerRequest> = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, env);
    }

    #[test]
    fn ipc_response_deserializes_with_missing_optional_fields() {
        let legacy_json = format!(
            r#"{{"request_id":"{}","payload":{{"status":"pong","worker_version":"0.1.0"}}}}"#,
            Uuid::nil()
        );
        let decoded: IpcEnvelope<WorkerResponse> = serde_json::from_str(&legacy_json).unwrap();
        assert_eq!(decoded.version, IPC_PROTOCOL_VERSION);
        match decoded.payload {
            WorkerResponse::Pong {
                worker_version,
                loaded_models,
            } => {
                assert_eq!(worker_version, "0.1.0");
                assert!(loaded_models.is_empty());
            }
            other => panic!("unexpected response: {other:?}"),
        }
    }
}
