mod backends;
mod router;

use router::WorkerRouter;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use vox_core::{IpcEnvelope, WorkerRequest};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter("info")
        .init();

    let mut router = WorkerRouter::new();
    let stdin = BufReader::new(tokio::io::stdin());
    let mut stdout = tokio::io::stdout();
    let mut lines = stdin.lines();

    while let Ok(Some(line)) = lines.next_line().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<IpcEnvelope<WorkerRequest>>(trimmed) {
            Ok(env) => router.handle(env).await,
            Err(err) => IpcEnvelope::with_id(
                uuid::Uuid::nil(),
                vox_core::WorkerResponse::Error {
                    error: vox_core::VoxError::new(
                        vox_core::VoxErrorKind::InvalidInput,
                        format!("invalid IPC frame: {err}"),
                    ),
                },
            ),
        };
        if let Ok(encoded) = serde_json::to_string(&response) {
            let _ = stdout.write_all(encoded.as_bytes()).await;
            let _ = stdout.write_all(b"\n").await;
            let _ = stdout.flush().await;
        }
    }
}
