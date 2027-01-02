use crate::supervisor::process_tree::{
    ProcessTreeGuard, cleanup_orphaned_llama_sockets, cleanup_worker_llama_sockets,
    configure_worker_command, terminate_tree_with_grace,
};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;
use vox_core::{IpcEnvelope, VoxError, VoxErrorKind, VoxResult, WorkerRequest, WorkerResponse};

struct RunningWorker {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

/// Manages the lifecycle of an isolated `vox-worker` subprocess:
/// lazy startup, IPC request/response, automatic restart after crash, and hang-free
/// full-tree shutdown (including nested `llama-server` sidecars on macOS and Windows).
pub struct WorkerSupervisor {
    binary_path: PathBuf,
    inner: Mutex<Option<RunningWorker>>,
    tree_guard: std::sync::Mutex<Option<ProcessTreeGuard>>,
    runtime_env: std::sync::Mutex<(Option<String>, Option<String>)>,
}

impl WorkerSupervisor {
    pub fn new(binary_path: PathBuf) -> Self {
        cleanup_orphaned_llama_sockets();
        Self {
            binary_path,
            inner: Mutex::new(None),
            tree_guard: std::sync::Mutex::new(None),
            runtime_env: std::sync::Mutex::new((None, None)),
        }
    }

    /// Updates manual `llama-server` and CUDA runtime path overrides for future worker spawns.
    pub fn set_runtime_env(&self, llama_server_path: Option<String>, cuda_path: Option<String>) {
        if let Ok(mut guard) = self.runtime_env.lock() {
            *guard = (llama_server_path, cuda_path);
        }
    }

    pub async fn send(&self, request: WorkerRequest) -> VoxResult<WorkerResponse> {
        let mut guard = self.inner.lock().await;
        if guard.is_none() {
            *guard = Some(self.spawn_worker()?);
        }

        let first_attempt = Self::exchange(guard.as_mut().expect("spawned"), request.clone()).await;
        match first_attempt {
            Ok(resp) => Ok(resp),
            Err(err) if err.kind == VoxErrorKind::WorkerCrashed => {
                // Worker died unexpectedly — tear down any surviving grandchild sidecars
                // before spawning the replacement worker.
                self.kill_and_reap(&mut guard).await;
                *guard = Some(self.spawn_worker()?);
                Self::exchange(guard.as_mut().expect("respawned"), request).await
            }
            Err(err) => Err(err),
        }
    }

    /// Gracefully terminates `vox-worker` and all nested `llama-server` sidecars without
    /// hanging even if an inference call currently holds `self.inner`.
    pub async fn shutdown(&self) {
        if let Ok(mut guard) = self.inner.try_lock() {
            self.kill_and_reap(&mut guard).await;
            return;
        }

        // Worker is busy mid-inference: terminate the entire process tree (Unix process group
        // or Windows Job Object) so both `vox-worker` and `llama-server` exit immediately.
        let active_tree = self.tree_guard.lock().ok().and_then(|mut g| g.take());
        if let Some(mut tree) = active_tree {
            terminate_tree_with_grace(&mut tree, Duration::from_millis(250)).await;
        }
        if let Ok(mut guard) =
            tokio::time::timeout(Duration::from_millis(500), self.inner.lock()).await
        {
            self.kill_and_reap(&mut guard).await;
        }
    }

    async fn kill_and_reap(&self, guard: &mut Option<RunningWorker>) {
        let active_tree = self.tree_guard.lock().ok().and_then(|mut g| g.take());
        let worker_pid = active_tree.as_ref().map(ProcessTreeGuard::pid).unwrap_or(0);

        let Some(mut worker) = guard.take() else {
            if let Some(mut tree) = active_tree {
                tree.force_terminate_tree();
            }
            return;
        };

        // 1. Graceful EOF: closing `stdin` lets `vox-worker` break out of its IPC loop,
        //    run `Drop` on all loaded `LlamaServer*Engine` sidecars, and unlink `.sock` files.
        drop(worker.stdin.take());
        if let Ok(Ok(_)) =
            tokio::time::timeout(Duration::from_millis(450), worker.child.wait()).await
        {
            // Worker exited cleanly; sweep only the process group / Job Object (not +pid)
            // and unlink any leftover socket files defensively.
            if let Some(mut tree) = active_tree {
                tree.sweep_descendants_after_leader_exit();
            } else if worker_pid > 0 {
                cleanup_worker_llama_sockets(worker_pid);
            }
            return;
        }

        // 2. Fallback: worker did not exit in time -> terminate the entire process tree.
        if let Some(mut tree) = active_tree {
            terminate_tree_with_grace(&mut tree, Duration::from_millis(200)).await;
        }
        let _ = worker.child.kill().await;
        let _ = tokio::time::timeout(Duration::from_millis(250), worker.child.wait()).await;
        if worker_pid > 0 {
            cleanup_worker_llama_sockets(worker_pid);
        }
    }

    fn spawn_worker(&self) -> VoxResult<RunningWorker> {
        let mut cmd = Command::new(&self.binary_path);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true);
        configure_worker_command(&mut cmd);

        let (manual_llama, manual_cuda) = self
            .runtime_env
            .lock()
            .map(|g| g.clone())
            .unwrap_or((None, None));
        if let Some((llama_bin, _)) =
            vox_models::compute_probe::resolve_llama_server_path(manual_llama.as_deref())
        {
            cmd.env("VOXDOCK_LLAMA_SERVER", llama_bin);
        }
        if let Some((cuda_bin, _)) =
            vox_models::compute_probe::resolve_cuda_bin_dir(manual_cuda.as_deref())
        {
            cmd.env("VOXDOCK_CUDA_PATH", &cuda_bin);
            if let Some(aug) = vox_models::compute_probe::build_augmented_path_env(
                Some(&cuda_bin),
                std::env::var_os("PATH").as_deref(),
            ) {
                cmd.env("PATH", aug);
            }
        }

        let mut child = cmd.spawn().map_err(|e| {
            VoxError::new(
                VoxErrorKind::WorkerCrashed,
                format!(
                    "failed to spawn vox-worker at {}: {e}",
                    self.binary_path.display()
                ),
            )
        })?;

        let pid = child.id().unwrap_or(0);
        if let Ok(mut tree) = self.tree_guard.lock() {
            *tree = Some(ProcessTreeGuard::attach(pid));
        }

        let stdin = child.stdin.take().ok_or_else(|| {
            VoxError::new(VoxErrorKind::WorkerCrashed, "missing worker stdin pipe")
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            VoxError::new(VoxErrorKind::WorkerCrashed, "missing worker stdout pipe")
        })?;

        Ok(RunningWorker {
            child,
            stdin: Some(stdin),
            stdout: BufReader::new(stdout),
        })
    }

    async fn exchange(
        worker: &mut RunningWorker,
        request: WorkerRequest,
    ) -> VoxResult<WorkerResponse> {
        let env = IpcEnvelope::new(request);
        let encoded = serde_json::to_string(&env)
            .map_err(|e| VoxError::new(VoxErrorKind::InvalidInput, e.to_string()))?;

        let stdin = worker.stdin.as_mut().ok_or_else(|| {
            VoxError::new(VoxErrorKind::WorkerCrashed, "worker stdin already closed")
        })?;
        stdin
            .write_all(encoded.as_bytes())
            .await
            .map_err(|e| VoxError::new(VoxErrorKind::WorkerCrashed, e.to_string()))?;
        stdin
            .write_all(b"\n")
            .await
            .map_err(|e| VoxError::new(VoxErrorKind::WorkerCrashed, e.to_string()))?;
        stdin
            .flush()
            .await
            .map_err(|e| VoxError::new(VoxErrorKind::WorkerCrashed, e.to_string()))?;

        let mut line = String::new();
        let bytes = worker
            .stdout
            .read_line(&mut line)
            .await
            .map_err(|e| VoxError::new(VoxErrorKind::WorkerCrashed, e.to_string()))?;
        if bytes == 0 {
            return Err(VoxError::new(
                VoxErrorKind::WorkerCrashed,
                "vox-worker closed stdout unexpectedly",
            ));
        }

        let decoded: IpcEnvelope<WorkerResponse> = serde_json::from_str(line.trim())
            .map_err(|e| VoxError::new(VoxErrorKind::WorkerCrashed, e.to_string()))?;
        Ok(decoded.payload)
    }
}

impl Drop for WorkerSupervisor {
    fn drop(&mut self) {
        if let Ok(mut tree) = self.tree_guard.lock()
            && let Some(mut active) = tree.take()
        {
            active.force_terminate_tree();
        }
    }
}
