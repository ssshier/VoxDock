use crate::PopupDragSession;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

const SW_HIDE: i32 = 0;
const SW_RESTORE: i32 = 9;
const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const GWLP_WNDPROC: i32 = -4;
const WS_POPUP: isize = 0x8000_0000_u32 as isize;
const WS_CAPTION: isize = 0x00C0_0000;
const WS_SYSMENU: isize = 0x0008_0000;
const WS_THICKFRAME: isize = 0x0004_0000;
const WS_MINIMIZEBOX: isize = 0x0002_0000;
const WS_MAXIMIZEBOX: isize = 0x0001_0000;
const POPUP_STRIP_STYLE: isize =
    WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_NOACTIVATE: isize = 0x0800_0000;
const DWMWA_NCRENDERING_POLICY: u32 = 2;
const DWMNCRP_DISABLED: u32 = 1;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_DONOTROUND: u32 = 1;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const GA_ROOT: u32 = 2;
const GW_HWNDNEXT: u32 = 2;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const WM_NCDESTROY: u32 = 0x0082;
const MA_NOACTIVATE: isize = 3;

type Hwnd = *mut c_void;
type EnumWindowsProc = unsafe extern "system" fn(Hwnd, isize) -> i32;
type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

#[repr(C)]
#[derive(Clone, Copy)]
struct WinPoint {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct WinRect {
    left: i32,
    top: i32,
    _right: i32,
    _bottom: i32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn EnumWindows(lp_enum_func: EnumWindowsProc, l_param: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: Hwnd, lpdw_process_id: *mut u32) -> u32;
    fn GetWindowTextW(hwnd: Hwnd, lp_string: *mut u16, n_max_count: i32) -> i32;
    fn IsWindow(hwnd: Hwnd) -> i32;
    fn IsWindowVisible(hwnd: Hwnd) -> i32;
    fn ShowWindow(hwnd: Hwnd, n_cmd_show: i32) -> i32;
    fn GetForegroundWindow() -> Hwnd;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
    fn GetWindow(hwnd: Hwnd, u_cmd: u32) -> Hwnd;
    fn GetWindowLongPtrW(hwnd: Hwnd, n_index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
    fn CallWindowProcW(
        lp_prev_wnd_func: isize,
        hwnd: Hwnd,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize;
    fn GetCapture() -> Hwnd;
    fn GetCursorPos(lp_point: *mut WinPoint) -> i32;
    fn GetWindowRect(hwnd: Hwnd, lp_rect: *mut WinRect) -> i32;
    fn WindowFromPoint(point: WinPoint) -> Hwnd;
    fn GetAncestor(hwnd: Hwnd, ga_flags: u32) -> Hwnd;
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

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: Hwnd,
        dw_attribute: u32,
        pv_attribute: *const c_void,
        cb_attribute: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcessId() -> u32;
    fn GetCurrentThreadId() -> u32;
}

static LAST_EXTERNAL_FOREGROUND: AtomicUsize = AtomicUsize::new(0);

fn orig_wndprocs() -> &'static Mutex<HashMap<usize, isize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, isize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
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

fn window_owner_pid(hwnd: Hwnd) -> u32 {
    let mut pid: u32 = 0;
    // SAFETY: `GetWindowThreadProcessId` writes the owner PID for `hwnd`.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    pid
}

fn record_external_foreground() {
    // SAFETY: Queries the current foreground window and its owning PID.
    unsafe {
        let fg = GetForegroundWindow();
        if !fg.is_null() && IsWindow(fg) != 0 && window_owner_pid(fg) != GetCurrentProcessId() {
            LAST_EXTERNAL_FOREGROUND.store(fg as usize, Ordering::Release);
        }
    }
}

/// Captures the currently active external foreground window before a popup opens.
pub fn capture_foreground_window() {
    record_external_foreground();
}

unsafe fn force_set_foreground(target: Hwnd) -> bool {
    // SAFETY: Caller guarantees `target` is a valid visible external HWND.
    unsafe {
        if SetForegroundWindow(target) != 0 && GetForegroundWindow() == target {
            return true;
        }
        let fg = GetForegroundWindow();
        let current_tid = GetCurrentThreadId();
        let fg_tid = if fg.is_null() {
            0
        } else {
            GetWindowThreadProcessId(fg, std::ptr::null_mut())
        };
        let target_tid = GetWindowThreadProcessId(target, std::ptr::null_mut());
        let attached_fg = fg_tid != 0
            && fg_tid != current_tid
            && AttachThreadInput(current_tid, fg_tid, 1) != 0;
        let attached_target = target_tid != 0
            && target_tid != current_tid
            && target_tid != fg_tid
            && AttachThreadInput(current_tid, target_tid, 1) != 0;
        let _ = SetForegroundWindow(target);
        if attached_target {
            let _ = AttachThreadInput(current_tid, target_tid, 0);
        }
        if attached_fg {
            let _ = AttachThreadInput(current_tid, fg_tid, 0);
        }
        GetForegroundWindow() == target
    }
}

unsafe extern "system" fn collect_pid_windows(hwnd: Hwnd, l_param: isize) -> i32 {
    // SAFETY: `l_param` is a valid `&mut EnumQuery` passed by `find_process_windows`.
    let query = unsafe { &mut *(l_param as *mut EnumQuery) };
    if window_owner_pid(hwnd) != query.target_pid {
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

/// Subclassed window procedure for floating popups (orb / capsule).
/// Overrides `gpui_platform_windows`'s unconditional `WM_MOUSEACTIVATE -> MA_ACTIVATE`
/// so clicking or dragging a floating popup never steals focus from the target editor.
unsafe extern "system" fn popup_noactivate_wndproc(
    hwnd: Hwnd,
    msg: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    if msg == WM_MOUSEACTIVATE {
        record_external_foreground();
        return MA_NOACTIVATE;
    }
    let key = hwnd as usize;
    let orig = if msg == WM_NCDESTROY {
        orig_wndprocs()
            .lock()
            .ok()
            .and_then(|mut map| map.remove(&key))
    } else {
        orig_wndprocs()
            .lock()
            .ok()
            .and_then(|map| map.get(&key).copied())
    };
    if let Some(prev) = orig {
        // SAFETY: Forwards unhandled messages to the original GPUI window procedure.
        unsafe { CallWindowProcW(prev, hwnd, msg, w_param, l_param) }
    } else {
        0
    }
}

unsafe fn install_noactivate_subclass(hwnd: Hwnd) {
    let key = hwnd as usize;
    let Ok(mut map) = orig_wndprocs().lock() else {
        return;
    };
    if map.contains_key(&key) {
        return;
    }
    let hook_ptr = popup_noactivate_wndproc as WndProc as isize;
    // SAFETY: Replaces `GWLP_WNDPROC` on our own popup HWND and stores the original proc.
    let prev = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, hook_ptr) };
    if prev != 0 && prev != hook_ptr {
        map.insert(key, prev);
    }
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

/// Strips overlapped window frame chrome, installs the `MA_NOACTIVATE` mouse-click hook,
/// and marks visible untitled overlay popup windows (capsule / floating orb) as true
/// borderless `WS_POPUP` non-activating tool windows.
pub fn apply_borderless_popup_chrome() {
    record_external_foreground();
    // SAFETY: `GetCurrentProcessId` has no preconditions.
    let pid = unsafe { GetCurrentProcessId() };
    for hwnd in find_process_windows(pid, false) {
        // SAFETY: only styles our own visible popup window handles.
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                continue;
            }
            install_noactivate_subclass(hwnd);
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let next_style = (style & !POPUP_STRIP_STYLE) | WS_POPUP;
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let next_ex = ex | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let mut changed = false;
            if next_style != style {
                let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, next_style);
                changed = true;
            }
            if next_ex != ex {
                let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);
                changed = true;
            }
            let ncrp = DWMNCRP_DISABLED;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY,
                (&ncrp as *const u32).cast(),
                size_of::<u32>() as u32,
            );
            let corner_pref = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner_pref as *const u32).cast(),
                size_of::<u32>() as u32,
            );
            let border_color = DWMWA_COLOR_NONE;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&border_color as *const u32).cast(),
                size_of::<u32>() as u32,
            );
            if changed {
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
    let _ = restore_external_foreground();
}

/// Restores focus to the last active external application if a VoxDock popup window
/// (or no window) currently holds foreground focus. Returns `true` when focus was switched.
pub(crate) fn restore_external_foreground() -> bool {
    // SAFETY: Inspects foreground window and restores previous external foreground HWND if needed.
    unsafe {
        let fg = GetForegroundWindow();
        let my_pid = GetCurrentProcessId();
        if !fg.is_null() {
            if window_owner_pid(fg) != my_pid {
                LAST_EXTERNAL_FOREGROUND.store(fg as usize, Ordering::Release);
                return false;
            }
            if read_window_title(fg).starts_with("VoxDock") {
                return false;
            }
        }
        let saved = LAST_EXTERNAL_FOREGROUND.load(Ordering::Acquire) as Hwnd;
        if !saved.is_null()
            && IsWindow(saved) != 0
            && IsWindowVisible(saved) != 0
            && window_owner_pid(saved) != my_pid
        {
            return force_set_foreground(saved);
        }
        if fg.is_null() {
            return false;
        }
        let mut cursor = GetWindow(fg, GW_HWNDNEXT);
        while !cursor.is_null() {
            if IsWindowVisible(cursor) != 0 && window_owner_pid(cursor) != my_pid {
                return force_set_foreground(cursor);
            }
            cursor = GetWindow(cursor, GW_HWNDNEXT);
        }
        false
    }
}

/// If a floating popup window accidentally became the foreground window, restores focus
/// to the last active external application so `Ctrl+V` auto-paste lands in the right editor.
pub fn resign_popup_key_focus() {
    let _ = restore_external_foreground();
}

/// Captures the floating popup HWND under mouse capture / cursor and its initial
/// physical screen coordinates for smooth non-activating dragging on Windows.
pub fn begin_popup_drag() -> Option<PopupDragSession> {
    record_external_foreground();
    // SAFETY: Win32 cursor, capture, and window-rect queries on our own popup HWND.
    unsafe {
        let mut cursor = WinPoint { x: 0, y: 0 };
        if GetCursorPos(&mut cursor) == 0 {
            return None;
        }
        let mut hwnd = GetCapture();
        if hwnd.is_null() {
            hwnd = WindowFromPoint(cursor);
        }
        if hwnd.is_null() {
            return None;
        }
        let root = GetAncestor(hwnd, GA_ROOT);
        if !root.is_null() {
            hwnd = root;
        }
        if window_owner_pid(hwnd) != GetCurrentProcessId()
            || read_window_title(hwnd).starts_with("VoxDock")
        {
            return None;
        }
        let mut rect = WinRect {
            left: 0,
            top: 0,
            _right: 0,
            _bottom: 0,
        };
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return None;
        }
        Some(PopupDragSession {
            hwnd: hwnd as usize,
            win_x: rect.left,
            win_y: rect.top,
            cursor_x: cursor.x,
            cursor_y: cursor.y,
        })
    }
}

/// Repositions the captured popup HWND based on the live screen cursor delta
/// without activating or stealing focus from foreground apps.
pub fn update_popup_drag(session: PopupDragSession) {
    // SAFETY: Moves our own popup HWND using physical screen coordinates.
    unsafe {
        let mut cursor = WinPoint { x: 0, y: 0 };
        if GetCursorPos(&mut cursor) == 0 {
            return;
        }
        let next_x = session.win_x + (cursor.x - session.cursor_x);
        let next_y = session.win_y + (cursor.y - session.cursor_y);
        let _ = SetWindowPos(
            session.hwnd as Hwnd,
            zeroed(),
            next_x,
            next_y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}
