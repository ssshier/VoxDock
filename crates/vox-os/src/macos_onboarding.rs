use crate::PermissionTarget;
use crate::macos::open_permission_settings;
use std::ffi::c_void;
use std::path::PathBuf;
use std::process::Command;
use vox_core::{VoxError, VoxErrorKind, VoxResult};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: *const c_void;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGRequestListenEventAccess() -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: *const c_void;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        num_values: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> *const c_void;
    fn CFRelease(cf: *const c_void);
}

/// Triggers the native macOS TCC permission prompt (which also registers VoxDock
/// into the System Settings list) and opens the corresponding Privacy pane when needed.
pub fn request_permission(target: PermissionTarget) -> VoxResult<()> {
    match target {
        PermissionTarget::Accessibility => {
            let trusted = prompt_accessibility_trust();
            if !trusted {
                let _ = open_permission_settings(target);
            }
            Ok(())
        }
        PermissionTarget::InputMonitoring => {
            // SAFETY: Standard CoreGraphics prompt API; returns true if already granted.
            let granted = unsafe { CGRequestListenEventAccess() };
            if !granted {
                let _ = open_permission_settings(target);
            }
            Ok(())
        }
        PermissionTarget::Microphone => open_permission_settings(target),
    }
}

/// Resolves the enclosing `VoxDock.app` bundle path when running from an `.app` bundle,
/// falling back to the current executable path during `cargo run`.
pub fn current_app_bundle_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    for ancestor in exe.ancestors() {
        if ancestor
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
        {
            return Some(ancestor.to_path_buf());
        }
    }
    Some(exe)
}

/// Reveals `VoxDock.app` highlighted in Finder so the user can drag it directly into
/// System Settings -> Privacy & Security -> Accessibility / Input Monitoring.
pub fn reveal_app_in_finder() -> VoxResult<()> {
    let path = current_app_bundle_path()
        .ok_or_else(|| VoxError::new(VoxErrorKind::Io, "unable to locate VoxDock executable"))?;
    Command::new("open")
        .arg("-R")
        .arg(&path)
        .spawn()
        .map_err(|err| VoxError::new(VoxErrorKind::Io, err.to_string()))?;
    Ok(())
}

/// Opens both the target System Settings Privacy pane and Finder selecting `VoxDock.app`
/// for the popular macOS drag-to-add permission workflow.
pub fn open_drag_permission_setup(target: PermissionTarget) -> VoxResult<()> {
    let _ = open_permission_settings(target);
    reveal_app_in_finder()
}

fn prompt_accessibility_trust() -> bool {
    // SAFETY: Creates a 1-entry CFDictionary `{ kAXTrustedCheckOptionPrompt: kCFBooleanTrue }`,
    // passes it to `AXIsProcessTrustedWithOptions`, and releases it immediately.
    unsafe {
        let keys = [kAXTrustedCheckOptionPrompt];
        let values = [kCFBooleanTrue];
        let dict = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            1,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        );
        if dict.is_null() {
            return false;
        }
        let trusted = AXIsProcessTrustedWithOptions(dict);
        CFRelease(dict);
        trusted
    }
}
