//! Managed `llama-server` child-process lifecycle, IPC endpoint setup, and
//! worker-wide shutdown registry so parent EOF kills active sidecars immediately
//! even while an inference HTTP call is blocked in `spawn_blocking`.

use std::process::{Child, Command, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

#[cfg(unix)]
use std::path::PathBuf;
#[cfg(not(unix))]
use std::net::TcpListener;

static WORKER_SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct SidecarRegistry {
    shutting_down: bool,
    pids: Vec<u32>,
}

impl SidecarRegistry {
    fn register(&mut self, pid: u32) -> bool {
        if self.shutting_down {
            return false;
        }
        if pid > 0 && !self.pids.contains(&pid) {
            self.pids.push(pid);
        }
        true
    }

    fn unregister(&mut self, pid: u32) {
        self.pids.retain(|&p| p != pid);
    }

    fn begin_shutdown(&mut self) -> Vec<u32> {
        self.shutting_down = true;
        std::mem::take(&mut self.pids)
    }
}

static SIDECAR_REGISTRY: OnceLock<Mutex<SidecarRegistry>> = OnceLock::new();

fn sidecar_registry() -> &'static Mutex<SidecarRegistry> {
    SIDECAR_REGISTRY.get_or_init(|| Mutex::new(SidecarRegistry::default()))
}

/// Marks the worker as shutting down and immediately terminates every active
/// `llama-server` sidecar PID so blocked HTTP calls unblock and no sidecars leak.
pub fn mark_worker_shutting_down() {
    WORKER_SHUTTING_DOWN.store(true, Ordering::Release);
    let pids = {
        let mut reg = sidecar_registry().lock().unwrap_or_else(|e| e.into_inner());
        reg.begin_shutdown()
    };
    for pid in pids {
        terminate_sidecar_pid(pid);
    }
}

pub(crate) fn is_worker_shutting_down() -> bool {
    WORKER_SHUTTING_DOWN.load(Ordering::Acquire)
}

fn register_sidecar_pid(pid: u32) -> bool {
    let mut reg = sidecar_registry().lock().unwrap_or_else(|e| e.into_inner());
    if is_worker_shutting_down() {
        reg.shutting_down = true;
        return false;
    }
    reg.register(pid)
}

fn unregister_sidecar_pid(pid: u32) {
    let mut reg = sidecar_registry().lock().unwrap_or_else(|e| e.into_inner());
    reg.unregister(pid);
}

fn terminate_sidecar_pid(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(unix)]
    {
        if pid <= i32::MAX as u32 {
            unsafe extern "C" {
                fn kill(pid: i32, sig: i32) -> i32;
            }
            // SAFETY: `pid` is a child `llama-server` registered before reaping.
            unsafe {
                let _ = kill(pid as i32, 9);
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        const PROCESS_TERMINATE: u32 = 0x0001;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn OpenProcess(
                desired_access: u32,
                inherit_handle: i32,
                process_id: u32,
            ) -> *mut c_void;
            fn TerminateProcess(process: *mut c_void, exit_code: u32) -> i32;
            fn CloseHandle(object: *mut c_void) -> i32;
        }
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !handle.is_null() {
                let _ = TerminateProcess(handle, 1);
                let _ = CloseHandle(handle);
            }
        }
    }
}

pub(crate) enum Endpoint {
    #[cfg(unix)]
    Unix(PathBuf),
    #[cfg(not(unix))]
    Tcp(u16),
}

pub(crate) fn prepare_endpoint() -> Result<(Endpoint, Vec<String>), String> {
    #[cfg(unix)]
    {
        let short_id = &uuid::Uuid::new_v4().simple().to_string()[..8];
        let sock = PathBuf::from(format!("/tmp/vd-llama-{}-{short_id}.sock", std::process::id()));
        let _ = std::fs::remove_file(&sock);
        let sock_str = sock.to_string_lossy().to_string();
        Ok((Endpoint::Unix(sock), vec!["--host".into(), sock_str]))
    }
    #[cfg(not(unix))]
    {
        let listener =
            TcpListener::bind("127.0.0.1:0").map_err(|e| format!("bind free port failed: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("local_addr failed: {e}"))?
            .port();
        drop(listener);
        Ok((
            Endpoint::Tcp(port),
            vec![
                "--host".into(),
                "127.0.0.1".into(),
                "--port".into(),
                port.to_string(),
            ],
        ))
    }
}

pub(crate) fn cleanup_endpoint(endpoint: &Endpoint) {
    #[cfg(unix)]
    {
        let Endpoint::Unix(path) = endpoint;
        let _ = std::fs::remove_file(path);
    }
    #[cfg(not(unix))]
    {
        let _ = endpoint;
    }
}

/// RAII handle around a spawned `llama-server` child process and its IPC endpoint.
/// Registers/unregisters the child PID for immediate EOF termination, reaps the child,
/// and unlinks any Unix domain socket on drop.
pub(crate) struct ManagedSidecar {
    child: Child,
    pid: u32,
    reaped: bool,
    endpoint: Endpoint,
}

impl ManagedSidecar {
    pub(crate) fn spawn(mut cmd: Command, endpoint: Endpoint) -> Result<Self, String> {
        if is_worker_shutting_down() {
            cleanup_endpoint(&endpoint);
            return Err("worker shutting down".into());
        }
        let child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                cleanup_endpoint(&endpoint);
                return Err(format!("spawn failed: {e}"));
            }
        };
        let pid = child.id();
        let sidecar = Self {
            child,
            pid,
            reaped: false,
            endpoint,
        };
        if !register_sidecar_pid(pid) {
            return Err("worker shutting down".into());
        }
        Ok(sidecar)
    }

    pub(crate) fn take_stderr(&mut self) -> Option<std::process::ChildStderr> {
        self.child.stderr.take()
    }

    pub(crate) fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    pub(crate) fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        let status = self.child.try_wait()?;
        if status.is_some() {
            self.reaped = true;
            unregister_sidecar_pid(self.pid);
        }
        Ok(status)
    }
}

impl Drop for ManagedSidecar {
    fn drop(&mut self) {
        unregister_sidecar_pid(self.pid);
        if !self.reaped {
            let _ = self.child.kill();
            let _ = self.child.wait();
            self.reaped = true;
        }
        cleanup_endpoint(&self.endpoint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_rejects_new_pids_after_shutdown() {
        let mut reg = SidecarRegistry::default();
        assert!(reg.register(101));
        assert!(reg.register(202));
        reg.unregister(101);
        let drained = reg.begin_shutdown();
        assert_eq!(drained, vec![202]);
        assert!(!reg.register(303));
        assert!(reg.begin_shutdown().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn managed_sidecar_drop_kills_child_and_removes_socket() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("vd-llama-test.sock");
        std::fs::write(&sock, b"").unwrap();

        let mut cmd = Command::new("sleep");
        cmd.arg("30");
        let sidecar = ManagedSidecar::spawn(cmd, Endpoint::Unix(sock.clone())).unwrap();
        let pid = sidecar.pid;
        drop(sidecar);

        assert!(!sock.exists(), "socket file should be unlinked on drop");
        unsafe extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        let rc = unsafe { kill(pid as i32, 0) };
        assert_ne!(rc, 0, "sidecar child {pid} should be dead after drop");
    }
}
