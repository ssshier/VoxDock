use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;
use vox_core::{IpcEnvelope, VoxError, VoxErrorKind, VoxResult, WorkerRequest, WorkerResponse};

struct RunningWorker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

/// Manages the lifecycle of an isolated `vox-worker` subprocess:
/// lazy startup, IPC request/response, automatic restart after crash, and hang-free shutdown.
pub struct WorkerSupervisor {
    binary_path: PathBuf,
    inner: Mutex<Option<RunningWorker>>,
    child_pid: AtomicU32,
}

impl WorkerSupervisor {
    pub fn new(binary_path: PathBuf) -> Self {
        Self {
            binary_path,
            inner: Mutex::new(None),
            child_pid: AtomicU32::new(0),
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
                // Worker died unexpectedly — clean up and auto-restart once.
                if let Some(mut dead) = guard.take() {
                    let _ = dead.child.kill().await;
                    let _ = dead.child.wait().await;
                }
                self.child_pid.store(0, Ordering::Release);
                *guard = Some(self.spawn_worker()?);
                Self::exchange(guard.as_mut().expect("respawned"), request).await
            }
            Err(err) => Err(err),
        }
    }

    /// Terminates the worker process cleanly without hanging even if an inference call
    /// currently holds `self.inner`.
    pub async fn shutdown(&self) {
        if let Ok(mut guard) = self.inner.try_lock() {
            self.kill_and_reap(&mut guard).await;
            return;
        }

        // Worker is busy mid-inference: terminate by PID so the blocked IPC read returns immediately.
        let pid = self.child_pid.swap(0, Ordering::AcqRel);
        if pid > 0 {
            force_terminate_pid(pid);
        }
        if let Ok(mut guard) =
            tokio::time::timeout(Duration::from_millis(600), self.inner.lock()).await
        {
            self.kill_and_reap(&mut guard).await;
        }
    }

    async fn kill_and_reap(&self, guard: &mut Option<RunningWorker>) {
        self.child_pid.store(0, Ordering::Release);
        if let Some(mut worker) = guard.take() {
            let _ = worker.child.kill().await;
            let _ = tokio::time::timeout(Duration::from_millis(400), worker.child.wait()).await;
        }
    }

    fn spawn_worker(&self) -> VoxResult<RunningWorker> {
        let mut cmd = Command::new(&self.binary_path);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true);
        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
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

        self.child_pid
            .store(child.id().unwrap_or(0), Ordering::Release);

        let stdin = child.stdin.take().ok_or_else(|| {
            VoxError::new(VoxErrorKind::WorkerCrashed, "missing worker stdin pipe")
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            VoxError::new(VoxErrorKind::WorkerCrashed, "missing worker stdout pipe")
        })?;

        Ok(RunningWorker {
            child,
            stdin,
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

        worker
            .stdin
            .write_all(encoded.as_bytes())
            .await
            .map_err(|e| VoxError::new(VoxErrorKind::WorkerCrashed, e.to_string()))?;
        worker
            .stdin
            .write_all(b"\n")
            .await
            .map_err(|e| VoxError::new(VoxErrorKind::WorkerCrashed, e.to_string()))?;
        worker
            .stdin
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

#[cfg(unix)]
fn force_terminate_pid(pid: u32) {
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    // SAFETY: sends SIGKILL only to a child worker PID spawned by this supervisor.
    unsafe {
        let _ = kill(pid as i32, SIGKILL);
    }
}

#[cfg(target_os = "windows")]
fn force_terminate_pid(pid: u32) {
    use std::ffi::c_void;
    const PROCESS_TERMINATE: u32 = 0x0001;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> *mut c_void;
        fn TerminateProcess(process: *mut c_void, exit_code: u32) -> i32;
        fn CloseHandle(object: *mut c_void) -> i32;
    }
    // SAFETY: terminates only the child worker PID spawned by this supervisor.
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !handle.is_null() {
            let _ = TerminateProcess(handle, 1);
            let _ = CloseHandle(handle);
        }
    }
}

#[cfg(not(any(unix, target_os = "windows")))]
fn force_terminate_pid(_pid: u32) {}
