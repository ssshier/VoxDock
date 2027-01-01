use crate::{
    ClipboardBackend, PasteSimulator, PermissionInspector, PermissionState, PlatformPermissions,
};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use vox_core::{VoxError, VoxErrorKind, VoxResult};

pub struct FakeClipboard {
    current: Mutex<Option<String>>,
    writes: Mutex<Vec<String>>,
}

impl FakeClipboard {
    pub fn with_initial(text: &str) -> Self {
        Self {
            current: Mutex::new(Some(text.to_string())),
            writes: Mutex::new(Vec::new()),
        }
    }

    pub fn history(&self) -> Vec<String> {
        self.writes.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl ClipboardBackend for FakeClipboard {
    fn read_text(&self) -> VoxResult<Option<String>> {
        Ok(self.current.lock().ok().and_then(|g| g.clone()))
    }

    fn write_text(&self, text: &str) -> VoxResult<()> {
        if let Ok(mut g) = self.current.lock() {
            *g = Some(text.to_string());
        }
        if let Ok(mut w) = self.writes.lock() {
            w.push(text.to_string());
        }
        Ok(())
    }
}

pub struct FakePasteSimulator {
    count: AtomicUsize,
    should_fail: AtomicBool,
}

impl FakePasteSimulator {
    pub fn new() -> Self {
        Self {
            count: AtomicUsize::new(0),
            should_fail: AtomicBool::new(false),
        }
    }

    pub fn failing() -> Self {
        Self {
            count: AtomicUsize::new(0),
            should_fail: AtomicBool::new(true),
        }
    }

    pub fn paste_count(&self) -> usize {
        self.count.load(Ordering::Acquire)
    }
}

impl Default for FakePasteSimulator {
    fn default() -> Self {
        Self::new()
    }
}

impl PasteSimulator for FakePasteSimulator {
    fn trigger_paste(&self) -> VoxResult<()> {
        self.count.fetch_add(1, Ordering::AcqRel);
        if self.should_fail.load(Ordering::Acquire) {
            return Err(VoxError::new(
                VoxErrorKind::PermissionDenied,
                "simulated paste failure",
            ));
        }
        Ok(())
    }
}

pub struct FakePermissionInspector {
    perms: PlatformPermissions,
}

impl FakePermissionInspector {
    pub fn all_granted() -> Self {
        Self {
            perms: PlatformPermissions {
                microphone: PermissionState::Granted,
                accessibility: PermissionState::Granted,
                input_monitoring: PermissionState::Granted,
            },
        }
    }
}

impl PermissionInspector for FakePermissionInspector {
    fn inspect(&self) -> PlatformPermissions {
        self.perms.clone()
    }
}
