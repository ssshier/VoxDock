#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backends;
mod router;

use router::WorkerRouter;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, watch};
use vox_core::{IpcEnvelope, WorkerRequest};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter("info")
        .init();

    // Dedicated stdin reader + level-triggered watch channel so EOF (parent graceful
    // shutdown OR hard crash / kill -9) is never missed and interrupts in-flight requests.
    let (tx, mut rx) = mpsc::channel::<String>(16);
    let (eof_tx, mut eof_rx) = watch::channel(false);

    tokio::spawn(async move {
        let stdin = BufReader::new(tokio::io::stdin());
        let mut lines = stdin.lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if tx.send(line).await.is_err() {
                break;
            }
        }
        backends::sidecar::mark_worker_shutting_down();
        let _ = eof_tx.send(true);
    });

    let mut router = WorkerRouter::new();
    let mut stdout = tokio::io::stdout();

    loop {
        let line = tokio::select! {
            biased;
            _ = eof_rx.wait_for(|&closed| closed) => break,
            maybe = rx.recv() => match maybe {
                Some(l) => l,
                None => break,
            },
        };

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed = serde_json::from_str::<IpcEnvelope<WorkerRequest>>(trimmed);
        let response = match parsed {
            Ok(env) => {
                tokio::select! {
                    biased;
                    _ = eof_rx.wait_for(|&closed| closed) => break,
                    resp = router.handle(env) => resp,
                }
            }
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
        if let Ok(encoded) = serde_json::to_string(&response)
            && (stdout.write_all(encoded.as_bytes()).await.is_err()
                || stdout.write_all(b"\n").await.is_err()
                || stdout.flush().await.is_err())
        {
            break;
        }
    }

    // Explicitly drop `router` before process exit so all managed `llama-server`
    // sidecars are terminated and Unix domain sockets unlinked deterministically.
    backends::sidecar::mark_worker_shutting_down();
    drop(router);
}
