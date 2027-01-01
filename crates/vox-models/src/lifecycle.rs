use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::time::{Duration, Instant};
use vox_core::{VoxError, VoxErrorKind, VoxResult, VramPolicy};

pub fn compute_file_sha256(path: &Path) -> VoxResult<String> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let read = reader.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn verify_file_sha256(path: &Path, expected_hex: &str) -> VoxResult<()> {
    let actual = compute_file_sha256(path)?;
    if !actual.eq_ignore_ascii_case(expected_hex) {
        return Err(VoxError::new(
            VoxErrorKind::InvalidInput,
            format!("SHA256 mismatch for {}: expected {expected_hex}, got {actual}", path.display()),
        ));
    }
    Ok(())
}

pub fn should_unload_for_idle(policy: &VramPolicy, last_used: Instant, now: Instant) -> bool {
    match policy {
        VramPolicy::Resident => false,
        VramPolicy::IdleUnload { idle_secs } => {
            now.saturating_duration_since(last_used) >= Duration::from_secs(*idle_secs)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn verifies_sha256_checksum() {
        let mut tmp = NamedTempFile::new().unwrap();
        tmp.write_all(b"voxdock-offline-weights").unwrap();
        let hash = compute_file_sha256(tmp.path()).unwrap();
        assert!(verify_file_sha256(tmp.path(), &hash).is_ok());
        assert!(verify_file_sha256(tmp.path(), "0000").is_err());
    }

    #[test]
    fn idle_unload_policy_respects_resident_and_timeout() {
        let now = Instant::now();
        let earlier = now - Duration::from_secs(301);
        assert!(!should_unload_for_idle(&VramPolicy::Resident, earlier, now));
        assert!(should_unload_for_idle(
            &VramPolicy::IdleUnload { idle_secs: 300 },
            earlier,
            now
        ));
    }
}
