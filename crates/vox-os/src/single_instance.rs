use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// OS file lock preventing duplicate desktop instances from fighting over
/// global hotkeys, SQLite WAL locks, or the local API port.
///
/// The active PID is mirrored to a sibling unlocked `.pid` file because Windows
/// `LockFileEx` locks are mandatory and block reads on the locked file itself.
#[derive(Debug)]
pub struct SingleInstanceGuard {
    _file: File,
    path: PathBuf,
    pid_path: PathBuf,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.pid_path);
    }
}

#[derive(Debug)]
pub enum SingleInstanceOutcome {
    Acquired(SingleInstanceGuard),
    AlreadyRunning { existing_pid: Option<u32> },
}

fn pid_file_path(lock_path: &Path) -> PathBuf {
    let mut os = lock_path.as_os_str().to_os_string();
    os.push(".pid");
    PathBuf::from(os)
}

impl SingleInstanceGuard {
    pub fn try_acquire(lock_path: &Path) -> std::io::Result<SingleInstanceOutcome> {
        if let Some(parent) = lock_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let pid_path = pid_file_path(lock_path);
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(lock_path)?;

        match file.try_lock() {
            Ok(()) => {
                let pid_str = std::process::id().to_string();
                let _ = file.set_len(0);
                let _ = file.seek(SeekFrom::Start(0));
                let _ = file.write_all(pid_str.as_bytes());
                let _ = file.flush();
                let _ = fs::write(&pid_path, pid_str.as_bytes());
                Ok(SingleInstanceOutcome::Acquired(Self {
                    _file: file,
                    path: lock_path.to_path_buf(),
                    pid_path,
                }))
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                let existing_pid = fs::read_to_string(&pid_path)
                    .ok()
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .or_else(|| {
                        let mut raw = String::new();
                        let _ = file.seek(SeekFrom::Start(0));
                        let _ = file.read_to_string(&mut raw);
                        raw.trim().parse::<u32>().ok()
                    });
                Ok(SingleInstanceOutcome::AlreadyRunning { existing_pid })
            }
            Err(std::fs::TryLockError::Error(err)) => Err(err),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_instance_lock_blocks_second_holder_and_releases_on_drop() {
        let dir = std::env::temp_dir().join(format!(
            "voxdock-lock-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let lock_path = dir.join(".voxdock.lock");

        let first = match SingleInstanceGuard::try_acquire(&lock_path).unwrap() {
            SingleInstanceOutcome::Acquired(g) => g,
            SingleInstanceOutcome::AlreadyRunning { .. } => panic!("expected first acquire"),
        };

        match SingleInstanceGuard::try_acquire(&lock_path).unwrap() {
            SingleInstanceOutcome::AlreadyRunning { existing_pid } => {
                assert_eq!(existing_pid, Some(std::process::id()));
            }
            SingleInstanceOutcome::Acquired(_) => panic!("second acquire should be blocked"),
        }

        drop(first);

        assert!(matches!(
            SingleInstanceGuard::try_acquire(&lock_path).unwrap(),
            SingleInstanceOutcome::Acquired(_)
        ));
        let _ = fs::remove_dir_all(&dir);
    }
}
