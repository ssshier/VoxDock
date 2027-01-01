use crate::{
    PasteSimulator, PermissionInspector, PermissionState, PermissionTarget, PlatformPermissions,
};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::os::windows::process::CommandExt;
use std::process::Command;
use vox_core::{VoxError, VoxErrorKind, VoxResult};

const INPUT_KEYBOARD: u32 = 1;
const KEYEVENTF_KEYUP: u32 = 0x0002;
const VK_CONTROL: u16 = 0x11;
const VK_V: u16 = 0x56;

const SW_HIDE: i32 = 0;
const SW_RESTORE: i32 = 9;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_NOACTIVATE: isize = 0x0800_0000;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

type Hwnd = *mut c_void;
type EnumWindowsProc = unsafe extern "system" fn(Hwnd, isize) -> i32;

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct KeybdInput {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
union InputUnion {
    mi: MouseInput,
    ki: KeybdInput,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Input {
    r#type: u32,
    u: InputUnion,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
    fn EnumWindows(lp_enum_func: EnumWindowsProc, l_param: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: Hwnd, lpdw_process_id: *mut u32) -> u32;
    fn GetWindowTextW(hwnd: Hwnd, lp_string: *mut u16, n_max_count: i32) -> i32;
    fn ShowWindow(hwnd: Hwnd, n_cmd_show: i32) -> i32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn GetWindowLongPtrW(hwnd: Hwnd, n_index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
    fn SetWindowPos(
        hwnd: Hwnd,
        hwnd_insert_after: Hwnd,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        u_flags: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcessId() -> u32;
}

fn key_input(vk: u16, flags: u32) -> Input {
    Input {
        r#type: INPUT_KEYBOARD,
        u: InputUnion {
            ki: KeybdInput {
                w_vk: vk,
                w_scan: 0,
                dw_flags: flags,
                time: 0,
                dw_extra_info: 0,
            },
        },
    }
}

pub struct WinPasteSimulator;

impl PasteSimulator for WinPasteSimulator {
    fn trigger_paste(&self) -> VoxResult<()> {
        let inputs = [
            key_input(VK_CONTROL, 0),
            key_input(VK_V, 0),
            key_input(VK_V, KEYEVENTF_KEYUP),
            key_input(VK_CONTROL, KEYEVENTF_KEYUP),
        ];
        // SAFETY: `inputs` is a valid contiguous array of 4 Win32 INPUT structs.
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                size_of::<Input>() as i32,
            )
        };
        if sent != inputs.len() as u32 {
            return Err(VoxError::new(
                VoxErrorKind::PermissionDenied,
                "Windows SendInput Ctrl+V failed (elevated window may block UIPI input injection)",
            ));
        }
        Ok(())
    }
}

pub struct WinPermissionInspector;

impl PermissionInspector for WinPermissionInspector {
    fn inspect(&self) -> PlatformPermissions {
        PlatformPermissions {
            microphone: PermissionState::Granted,
            accessibility: PermissionState::NotApplicable,
            input_monitoring: PermissionState::NotApplicable,
        }
    }
}

pub fn open_permission_settings(target: PermissionTarget) -> VoxResult<()> {
    if matches!(target, PermissionTarget::Microphone) {
        Command::new("cmd")
            .args(["/C", "start", "", "ms-settings:privacy-microphone"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|err| VoxError::new(VoxErrorKind::Io, err.to_string()))?;
    }
    Ok(())
}

pub fn reveal_app_in_explorer() -> VoxResult<()> {
    if let Ok(exe) = std::env::current_exe() {
        Command::new("explorer")
            .arg(format!("/select,{}", exe.display()))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|err| VoxError::new(VoxErrorKind::Io, err.to_string()))?;
    }
    Ok(())
}

struct EnumQuery {
    target_pid: u32,
    match_main: bool,
    matches: Vec<Hwnd>,
}

fn read_window_title(hwnd: Hwnd) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: `buf` is a valid writable UTF-16 buffer for `GetWindowTextW`.
    let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

unsafe extern "system" fn collect_pid_windows(hwnd: Hwnd, l_param: isize) -> i32 {
    // SAFETY: `l_param` is a valid `&mut EnumQuery` passed by `find_process_windows`.
    let query = unsafe { &mut *(l_param as *mut EnumQuery) };
    let mut pid: u32 = 0;
    // SAFETY: `GetWindowThreadProcessId` writes the owner PID for `hwnd`.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid != query.target_pid {
        return 1;
    }
    let title = read_window_title(hwnd);
    let is_main = title.starts_with("VoxDock");
    if is_main == query.match_main {
        query.matches.push(hwnd);
    }
    1
}

fn find_process_windows(target_pid: u32, match_main: bool) -> Vec<Hwnd> {
    let mut query = EnumQuery {
        target_pid,
        match_main,
        matches: Vec::new(),
    };
    let ptr = (&mut query as *mut EnumQuery) as isize;
    // SAFETY: `collect_pid_windows` only accesses `query` synchronously during `EnumWindows`.
    unsafe {
        let _ = EnumWindows(collect_pid_windows, ptr);
    }
    query.matches
}

/// Hides the main VoxDock window to the Windows system tray without exiting.
pub fn hide_main_window() {
    // SAFETY: `GetCurrentProcessId` has no preconditions.
    let pid = unsafe { GetCurrentProcessId() };
    for hwnd in find_process_windows(pid, true) {
        // SAFETY: `hwnd` was returned by `EnumWindows` for our process.
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

/// Restores and brings the main VoxDock window to the foreground.
pub fn show_main_window() {
    // SAFETY: `GetCurrentProcessId` has no preconditions.
    let pid = unsafe { GetCurrentProcessId() };
    activate_running_process(pid);
}

/// Brings an existing VoxDock instance's main window to the foreground by PID.
pub fn activate_running_process(pid: u32) {
    for hwnd in find_process_windows(pid, true) {
        // SAFETY: `hwnd` was returned by `EnumWindows` for `pid`.
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

/// Marks untitled overlay popup windows (capsule / floating orb) as non-activating tool windows
/// so they never appear in the Windows Taskbar or Alt+Tab and never steal focus.
pub fn apply_borderless_popup_chrome() {
    // SAFETY: `GetCurrentProcessId` has no preconditions.
    let pid = unsafe { GetCurrentProcessId() };
    for hwnd in find_process_windows(pid, false) {
        // SAFETY: updates extended style flags on our own popup window handles.
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let next = ex | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            if next != ex {
                let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
                let _ = SetWindowPos(
                    hwnd,
                    zeroed(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }
}
