//! Cross-platform worker process-tree management so `llama-server` grandchildren
//! never leak as orphan processes on macOS or Windows (on normal exit, busy-inference
//! quit, worker respawn, or hard crash).

use std::time::Duration;

#[cfg(unix)]
use std::path::Path;

/// Configures a `vox-worker` command so all of its child processes (including `llama-server`
/// sidecars) belong to a dedicated process group on Unix.
pub fn configure_worker_command(cmd: &mut tokio::process::Command) {
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn setpgid(pid: i32, pgid: i32) -> i32;
        }
        // SAFETY: `setpgid(0, 0)` is POSIX async-signal-safe and isolates the spawned
        // `vox-worker` + its `llama-server` descendants into their own process group
        // (`pgid == worker_pid`) without affecting the parent `voxdock` process group.
        unsafe {
            cmd.pre_exec(|| {
                let _ = setpgid(0, 0);
                Ok(())
            });
        }
    }

    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    #[cfg(not(any(unix, target_os = "windows")))]
    {
        let _ = cmd;
    }
}

/// Holds OS-level process-tree binding for a single spawned `vox-worker`.
/// - Windows: wraps a Win32 Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`
///   so the OS kernel atomically kills `vox-worker.exe` and all `llama-server.exe` children
///   when the job is terminated, dropped, or when `voxdock.exe` exits/crashes.
/// - Unix: tracks the worker's process group ID (`pgid == worker_pid`) so termination signals
///   are sent to `-pgid` (the entire process tree) and cleans up `/tmp/vd-llama-<pid>-*.sock`.
pub struct ProcessTreeGuard {
    pid: u32,
    #[cfg(target_os = "windows")]
    job: Option<win::WinJobObject>,
}

impl ProcessTreeGuard {
    pub fn attach(pid: u32) -> Self {
        #[cfg(target_os = "windows")]
        let job = if pid > 0 {
            win::WinJobObject::create_and_assign(pid)
        } else {
            None
        };

        Self {
            pid,
            #[cfg(target_os = "windows")]
            job,
        }
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Sweeps any surviving descendants in the process tree after the leader has already exited.
    pub fn sweep_descendants_after_leader_exit(&mut self) {
        #[cfg(target_os = "windows")]
        {
            if let Some(ref job) = self.job {
                let _ = job.terminate();
            }
        }

        #[cfg(unix)]
        if self.pid > 0 {
            unix::signal_process_group(self.pid, unix::SIGKILL, false);
            cleanup_worker_llama_sockets(self.pid);
        }
    }

    /// Sends a graceful termination signal to the entire process tree when supported
    /// (Unix `SIGTERM` to `-pgid`). No-op on Windows (where graceful shutdown is driven
    /// by closing `stdin` EOF first).
    pub fn signal_graceful_tree(&self) {
        #[cfg(unix)]
        if self.pid > 0 {
            unix::signal_process_group(self.pid, unix::SIGTERM, true);
        }
    }

    /// Forcefully terminates the entire process tree (`vox-worker` + all `llama-server`
    /// grandchildren) and cleans up any leftover Unix domain socket files.
    pub fn force_terminate_tree(&mut self) {
        #[cfg(target_os = "windows")]
        {
            if let Some(ref job) = self.job
                && job.terminate()
            {
                return;
            }
            if self.pid > 0 {
                win::terminate_single_pid(self.pid);
            }
        }

        #[cfg(unix)]
        if self.pid > 0 {
            unix::signal_process_group(self.pid, unix::SIGKILL, true);
            cleanup_worker_llama_sockets(self.pid);
        }
    }
}

/// Gracefully shuts down a worker process group with `SIGTERM`, waits briefly, then
/// escalates to `SIGKILL` on Unix, or terminates the Job Object on Windows.
pub async fn terminate_tree_with_grace(guard: &mut ProcessTreeGuard, grace: Duration) {
    #[cfg(unix)]
    {
        if guard.pid() > 0 {
            guard.signal_graceful_tree();
            let deadline = tokio::time::Instant::now() + grace;
            while tokio::time::Instant::now() < deadline {
                if !unix::process_group_is_alive(guard.pid()) {
                    cleanup_worker_llama_sockets(guard.pid());
                    return;
                }
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
            guard.force_terminate_tree();
        }
    }

    #[cfg(target_os = "windows")]
    {
        let _ = grace;
        guard.force_terminate_tree();
    }

    #[cfg(not(any(unix, target_os = "windows")))]
    {
        let _ = (guard, grace);
    }
}

/// Removes any `/tmp/vd-llama-{worker_pid}-*.sock` files belonging to `worker_pid`.
pub fn cleanup_worker_llama_sockets(worker_pid: u32) {
    #[cfg(unix)]
    cleanup_llama_sockets_in_dir(Path::new("/tmp"), Some(worker_pid));
    #[cfg(not(unix))]
    let _ = worker_pid;
}

/// Sweeps `/tmp/vd-llama-<pid>-*.sock` files whose owning `<pid>` is no longer running
/// (e.g. left behind after an earlier power loss or `kill -9`).
pub fn cleanup_orphaned_llama_sockets() {
    #[cfg(unix)]
    cleanup_llama_sockets_in_dir(Path::new("/tmp"), None);
}

#[cfg(unix)]
fn cleanup_llama_sockets_in_dir(dir: &Path, only_pid: Option<u32>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        let Some(sock_pid) = parse_llama_socket_pid(name_str) else {
            continue;
        };
        let should_remove = match only_pid {
            Some(target) => sock_pid == target,
            None => !unix::pid_is_alive(sock_pid),
        };
        if should_remove {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(unix)]
fn parse_llama_socket_pid(filename: &str) -> Option<u32> {
    let rest = filename.strip_prefix("vd-llama-")?.strip_suffix(".sock")?;
    let pid_part = rest.split('-').next()?;
    pid_part.parse::<u32>().ok()
}

#[cfg(unix)]
mod unix {
    pub const SIGTERM: i32 = 15;
    pub const SIGKILL: i32 = 9;

    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }

    pub fn signal_process_group(pgid: u32, sig: i32, also_signal_leader: bool) {
        if pgid == 0 || pgid > i32::MAX as u32 {
            return;
        }
        // SAFETY: negative PID targets only the isolated process group created for this worker.
        unsafe {
            let _ = kill(-(pgid as i32), sig);
            if also_signal_leader {
                // Also signal the leader directly in case it had not completed `setpgid` yet.
                let _ = kill(pgid as i32, sig);
            }
        }
    }

    pub fn process_group_is_alive(pgid: u32) -> bool {
        if pgid == 0 || pgid > i32::MAX as u32 {
            return false;
        }
        // SAFETY: signal 0 to `-pgid` checks whether any process remains in the group.
        let rc = unsafe { kill(-(pgid as i32), 0) };
        if rc == 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() != Some(3)
    }

    pub fn pid_is_alive(pid: u32) -> bool {
        if pid == 0 || pid > i32::MAX as u32 {
            return false;
        }
        // SAFETY: signal 0 performs an existence/permission check without sending a signal.
        let rc = unsafe { kill(pid as i32, 0) };
        if rc == 0 {
            return true;
        }
        // EPERM (1) means the process exists under another user; ESRCH (3) means dead.
        std::io::Error::last_os_error().raw_os_error() != Some(3)
    }
}

#[cfg(target_os = "windows")]
mod win {
    use std::ffi::c_void;

    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    const PROCESS_TERMINATE: u32 = 0x0001;
    const PROCESS_SET_QUOTA: u32 = 0x0100;

    #[repr(C)]
    #[derive(Default)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct JobObjectBasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct JobObjectExtendedLimitInformation {
        basic_limit_information: JobObjectBasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(job_attributes: *mut c_void, name: *const u16) -> *mut c_void;
        fn SetInformationJobObject(
            job: *mut c_void,
            info_class: u32,
            info: *const c_void,
            info_len: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        fn TerminateJobObject(job: *mut c_void, exit_code: u32) -> i32;
        fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> *mut c_void;
        fn TerminateProcess(process: *mut c_void, exit_code: u32) -> i32;
        fn CloseHandle(object: *mut c_void) -> i32;
    }

    pub struct WinJobObject {
        handle: *mut c_void,
    }

    // SAFETY: Win32 kernel Job Object handles are safe to transfer and access across threads.
    unsafe impl Send for WinJobObject {}
    unsafe impl Sync for WinJobObject {}

    impl WinJobObject {
        pub fn create_and_assign(pid: u32) -> Option<Self> {
            unsafe {
                let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
                if job.is_null() {
                    return None;
                }
                let mut info = JobObjectExtendedLimitInformation::default();
                info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok = SetInformationJobObject(
                    job,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                    (&raw const info).cast::<c_void>(),
                    std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
                );
                if ok == 0 {
                    let _ = CloseHandle(job);
                    return None;
                }
                let proc_handle = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
                if proc_handle.is_null() {
                    let _ = CloseHandle(job);
                    return None;
                }
                let assigned = AssignProcessToJobObject(job, proc_handle);
                let _ = CloseHandle(proc_handle);
                if assigned == 0 {
                    let _ = CloseHandle(job);
                    return None;
                }
                Some(Self { handle: job })
            }
        }

        pub fn terminate(&self) -> bool {
            // SAFETY: `self.handle` is a valid Job Object owned by `self`.
            unsafe { TerminateJobObject(self.handle, 1) != 0 }
        }
    }

    impl Drop for WinJobObject {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                // Closing the handle triggers `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
                unsafe {
                    let _ = CloseHandle(self.handle);
                }
                self.handle = std::ptr::null_mut();
            }
        }
    }

    pub fn terminate_single_pid(pid: u32) {
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !handle.is_null() {
                let _ = TerminateProcess(handle, 1);
                let _ = CloseHandle(handle);
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, BufReader};

    #[test]
    fn parses_and_cleans_only_matching_llama_sockets() {
        assert_eq!(parse_llama_socket_pid("vd-llama-12345-ab12cd34.sock"), Some(12345));
        assert_eq!(parse_llama_socket_pid("other-file.sock"), None);

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("vd-llama-424242-deadbeef.sock");
        let keep = dir.path().join("vd-llama-999999-keepme01.sock");
        std::fs::write(&target, b"").unwrap();
        std::fs::write(&keep, b"").unwrap();

        cleanup_llama_sockets_in_dir(dir.path(), Some(424242));
        assert!(!target.exists());
        assert!(keep.exists());
    }

    #[tokio::test]
    async fn process_group_termination_kills_grandchild_sidecar() {
        let mut cmd = tokio::process::Command::new("sh");
        cmd.arg("-c")
            .arg("sleep 30 & echo $!; read _")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        configure_worker_command(&mut cmd);

        let mut child = cmd.spawn().expect("spawn sh");
        let child_pid = child.id().expect("child pid");
        let mut guard = ProcessTreeGuard::attach(child_pid);

        let stdout = child.stdout.take().unwrap();
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line).await.unwrap();
        let grandchild_pid: u32 = line.trim().parse().expect("grandchild pid");
        assert!(unix::pid_is_alive(grandchild_pid));

        terminate_tree_with_grace(&mut guard, Duration::from_millis(80)).await;
        let _ = tokio::time::timeout(Duration::from_millis(500), child.wait()).await;

        // Give the kernel a brief tick to reap the terminated grandchild.
        for _ in 0..20 {
            if !unix::pid_is_alive(grandchild_pid) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(
            !unix::pid_is_alive(grandchild_pid),
            "grandchild process {grandchild_pid} leaked after worker tree termination"
        );
    }
}
