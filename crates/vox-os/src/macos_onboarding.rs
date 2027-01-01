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

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const std::ffi::c_char) -> *mut c_void;
    fn sel_registerName(name: *const std::ffi::c_char) -> *mut c_void;
    fn objc_msgSend();
}

unsafe extern "C" {
    static _NSConcreteGlobalBlock: *const c_void;
}

#[repr(C)]
struct ObjCBlockDescriptor {
    reserved: usize,
    size: usize,
}

#[repr(C)]
struct ObjCGlobalBlock {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: unsafe extern "C" fn(*const c_void, i8),
    descriptor: *const ObjCBlockDescriptor,
}

// SAFETY: Global Objective-C block with no captured state; safe to share across threads.
unsafe impl Sync for ObjCGlobalBlock {}

unsafe extern "C" fn noop_mic_completion(_block: *const c_void, _granted: i8) {}

static MIC_BLOCK_DESC: ObjCBlockDescriptor = ObjCBlockDescriptor {
    reserved: 0,
    size: std::mem::size_of::<ObjCGlobalBlock>(),
};

const BLOCK_IS_GLOBAL: i32 = 1 << 28;

// Must live in static storage because `BLOCK_IS_GLOBAL` tells `Block_copy` not to copy it
// and AVFoundation invokes the completion handler asynchronously after the user clicks Allow.
static MIC_COMPLETION_BLOCK: ObjCGlobalBlock = ObjCGlobalBlock {
    isa: &raw const _NSConcreteGlobalBlock as *const c_void,
    flags: BLOCK_IS_GLOBAL,
    reserved: 0,
    invoke: noop_mic_completion,
    descriptor: &raw const MIC_BLOCK_DESC,
};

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
        PermissionTarget::Microphone => {
            match microphone_authorization_status() {
                3 => Ok(()), // AVAuthorizationStatusAuthorized
                0 => {
                    // AVAuthorizationStatusNotDetermined: trigger native macOS mic dialog
                    prompt_microphone_access();
                    Ok(())
                }
                _ => open_permission_settings(target),
            }
        }
    }
}

fn microphone_authorization_status() -> isize {
    type MsgIdCstr =
        unsafe extern "C" fn(*mut c_void, *mut c_void, *const std::ffi::c_char) -> *mut c_void;
    type MsgIsizeId = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> isize;
    unsafe {
        let ns_string_cls = objc_getClass(c"NSString".as_ptr());
        let av_device_cls = objc_getClass(c"AVCaptureDevice".as_ptr());
        if ns_string_cls.is_null() || av_device_cls.is_null() {
            return 2;
        }
        let send_str: MsgIdCstr = std::mem::transmute(objc_msgSend as *const ());
        let send_status: MsgIsizeId = std::mem::transmute(objc_msgSend as *const ());
        let media_type = send_str(
            ns_string_cls,
            sel_registerName(c"stringWithUTF8String:".as_ptr()),
            c"soun".as_ptr(),
        );
        if media_type.is_null() {
            return 2;
        }
        send_status(
            av_device_cls,
            sel_registerName(c"authorizationStatusForMediaType:".as_ptr()),
            media_type,
        )
    }
}

fn prompt_microphone_access() {
    type MsgIdCstr =
        unsafe extern "C" fn(*mut c_void, *mut c_void, *const std::ffi::c_char) -> *mut c_void;
    type MsgReq = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *const c_void);
    // SAFETY: Invokes standard AVFoundation `requestAccessForMediaType:completionHandler:`
    // with `MIC_COMPLETION_BLOCK` in static storage (valid for `'static` across async callback).
    unsafe {
        let ns_string_cls = objc_getClass(c"NSString".as_ptr());
        let av_device_cls = objc_getClass(c"AVCaptureDevice".as_ptr());
        if ns_string_cls.is_null() || av_device_cls.is_null() {
            return;
        }
        let send_str: MsgIdCstr = std::mem::transmute(objc_msgSend as *const ());
        let send_req: MsgReq = std::mem::transmute(objc_msgSend as *const ());
        let media_type = send_str(
            ns_string_cls,
            sel_registerName(c"stringWithUTF8String:".as_ptr()),
            c"soun".as_ptr(),
        );
        if media_type.is_null() {
            return;
        }
        send_req(
            av_device_cls,
            sel_registerName(c"requestAccessForMediaType:completionHandler:".as_ptr()),
            media_type,
            &raw const MIC_COMPLETION_BLOCK as *const c_void,
        );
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
