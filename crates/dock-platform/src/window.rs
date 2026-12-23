use crate::{PlatformError, SidebarWindowOps};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::GlobalHotKeyManager;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
#[cfg(target_os = "windows")]
use std::sync::atomic::AtomicIsize;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use global_hotkey::{GlobalHotKeyEvent, HotKeyState};

pub const DEFAULT_SIDEBAR_WIDTH: f32 = 390.0;

/// Position and size of the right-edge sidebar window in logical points.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct SidebarRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Lightweight telemetry snapshot sampled every 2 seconds (never uses WMI).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct SystemMetrics {
    pub process_ram_mb: f32,
    pub process_cpu_pct: f32,
    pub gpu_util_pct: Option<f32>,
}

/// Result of installing and applying native Windows frameless DWM chrome.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WinChromeStatus {
    /// `true` once the Win32 subclass and DWM attributes have been applied to the window.
    pub applied: bool,
    /// `true` when Windows 11 accepted both `DWMWA_WINDOW_CORNER_PREFERENCE` and
    /// `DWMWA_BORDER_COLOR` (`HRESULT == 0`), meaning the OS draws the rounded 1px outer border.
    /// `false` on Windows 10 (where callers should draw a 1px fallback border).
    pub native_dwm_border: bool,
}

/// Installs the frameless Win32 subclass (`WS_OVERLAPPEDWINDOW`, `WM_STYLECHANGING`,
/// `WM_NCCALCSIZE`, `WM_NCACTIVATE`, `WM_ERASEBKGND`, 8-way `WM_NCHITTEST`) and applies native
/// Windows 11/10 DWM attributes (rounded corners, immersive dark mode, subtle border color,
/// drop shadow frame extension, and `SWP_FRAMECHANGED`) directly to `hwnd`.
///
/// No-op returning `WinChromeStatus::default()` on non-Windows platforms.
pub fn install_and_apply_win_chrome(hwnd: isize, dark: bool, maximized: bool) -> WinChromeStatus {
    #[cfg(target_os = "windows")]
    {
        if hwnd == 0 {
            return WinChromeStatus::default();
        }
        apply_win_chrome_to_hwnd(hwnd as Hwnd, dark, maximized)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd, dark, maximized);
        WinChromeStatus::default()
    }
}

/// Sets a window's exact outer bounding rectangle in physical pixels using
/// `SetWindowPos(..., SWP_NOZORDER | SWP_NOACTIVATE)` on Windows.
///
/// Returns `false` on non-Windows platforms or when `hwnd == 0` / dimensions are non-positive.
pub fn set_window_outer_rect_px(hwnd: isize, x: i32, y: i32, w: i32, h: i32) -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
        };
        if hwnd == 0 || w <= 0 || h <= 0 {
            return false;
        }
        // SAFETY: Caller provides a valid process-owned HWND.
        unsafe {
            SetWindowPos(
                hwnd as Hwnd,
                core::ptr::null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            ) != 0
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd, x, y, w, h);
        false
    }
}

/// Queries the primary monitor's usable work area `(width_pt, height_pt)` in logical points.
///
/// On Windows, resolves the primary monitor's `rcWork` and its effective DPI via dynamically
/// loaded `GetDpiForMonitor` (falling back to 96 DPI). Returns `None` on non-Windows.
pub fn primary_monitor_work_area_pt() -> Option<(f32, f32)> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::{POINT, RECT};
        use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};

        const MONITOR_DEFAULTTOPRIMARY: u32 = 1;

        #[link(name = "user32")]
        extern "system" {
            fn MonitorFromPoint(pt: POINT, dw_flags: u32) -> *mut core::ffi::c_void;
            fn GetMonitorInfoW(hmonitor: *mut core::ffi::c_void, lpmi: *mut MonitorInfo) -> i32;
        }

        // SAFETY: `MonitorFromPoint` with `MONITOR_DEFAULTTOPRIMARY` returns the primary HMONITOR.
        let hmon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
        if !hmon.is_null() {
            let mut info = MonitorInfo {
                cb_size: core::mem::size_of::<MonitorInfo>() as u32,
                rc_monitor: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                rc_work: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                dw_flags: 0,
            };
            // SAFETY: `info.cb_size` matches `size_of::<MonitorInfo>()` and `hmon` is valid.
            if unsafe { GetMonitorInfoW(hmon, &raw mut info) } != 0
                && info.rc_work.right > info.rc_work.left
                && info.rc_work.bottom > info.rc_work.top
            {
                let dpi = get_dpi_for_monitor_safe(hmon);
                let ppp = (dpi as f32 / 96.0).clamp(0.5, 8.0);
                let w = (info.rc_work.right - info.rc_work.left) as f32 / ppp;
                let h = (info.rc_work.bottom - info.rc_work.top) as f32 / ppp;
                return Some((w, h));
            }
        }

        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: `rect` is valid writable memory matching `SPI_GETWORKAREA`.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                (&raw mut rect).cast::<core::ffi::c_void>(),
                0,
            )
        };
        if ok != 0 && rect.right > rect.left && rect.bottom > rect.top {
            let w = (rect.right - rect.left) as f32;
            let h = (rect.bottom - rect.top) as f32;
            return Some((w, h));
        }
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Applies native Windows 11 frameless chrome: installs the one-time Win32 subclass
/// (`WS_THICKFRAME` + `WM_NCCALCSIZE` + 8-way `WM_NCHITTEST` + `WM_ERASEBKGND`), rounded corners,
/// immersive dark/light mode, subtle `DWMWA_BORDER_COLOR`, and 1px bottom DWM frame extension
/// (when not maximized) so Windows renders real native outer drop shadows without top-corner bleed.
///
/// Automatically checks whether the window is maximized via Win32 `IsZoomed`. Returns `true` once
/// applied to a live process HWND (`false` if the window is not yet visible so callers can retry
/// on the next frame; always `true` on non-Windows).
pub fn apply_win11_window_chrome(dark: bool) -> bool {
    #[cfg(target_os = "windows")]
    {
        if let Some(hwnd) = find_current_process_hwnd() {
            #[link(name = "user32")]
            extern "system" {
                fn IsZoomed(hwnd: Hwnd) -> i32;
            }
            // SAFETY: `hwnd` is a verified window handle owned by the current process.
            let maximized = unsafe { IsZoomed(hwnd) != 0 };
            return apply_win_chrome_to_hwnd(hwnd, dark, maximized).applied;
        }
        false
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = dark;
        true
    }
}

/// Applies native Windows 11 frameless chrome, subclassed 8-way resize hit-testing, DWM border
/// color, and drop-shadow frame extension with an explicit `maximized` flag.
///
/// Returns `true` once applied to a live process HWND (`false` if no visible HWND exists yet).
pub fn apply_win11_window_chrome_ex(dark: bool, maximized: bool) -> bool {
    #[cfg(target_os = "windows")]
    {
        if let Some(hwnd) = find_current_process_hwnd() {
            return apply_win_chrome_to_hwnd(hwnd, dark, maximized).applied;
        }
        false
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (dark, maximized);
        true
    }
}

#[cfg(any(target_os = "windows", test))]
const HTLEFT: isize = 10;
#[cfg(any(target_os = "windows", test))]
const HTRIGHT: isize = 11;
#[cfg(any(target_os = "windows", test))]
const HTTOP: isize = 12;
#[cfg(any(target_os = "windows", test))]
const HTTOPLEFT: isize = 13;
#[cfg(any(target_os = "windows", test))]
const HTTOPRIGHT: isize = 14;
#[cfg(any(target_os = "windows", test))]
const HTBOTTOM: isize = 15;
#[cfg(any(target_os = "windows", test))]
const HTBOTTOMLEFT: isize = 16;
#[cfg(any(target_os = "windows", test))]
const HTBOTTOMRIGHT: isize = 17;

/// Classifies a physical screen point `(x, y)` against a window's outer `rect`
/// `(left, top, right, bottom)` into a Win32 `WM_NCHITTEST` resize edge/corner code.
///
/// Returns `None` for points inside the client interior (or outside the window rect).
#[cfg(any(target_os = "windows", test))]
fn classify_resize_hit(x: i32, y: i32, rect: (i32, i32, i32, i32), border: i32) -> Option<isize> {
    let (left, top, right, bottom) = rect;
    if border <= 0 || right <= left || bottom <= top {
        return None;
    }
    if x < left || x > right || y < top || y > bottom {
        return None;
    }

    let on_left = x < left.saturating_add(border);
    let on_right = x >= right.saturating_sub(border);
    let on_top = y < top.saturating_add(border);
    let on_bottom = y >= bottom.saturating_sub(border);

    match (on_left, on_right, on_top, on_bottom) {
        (true, _, true, _) => Some(HTTOPLEFT),
        (_, true, true, _) => Some(HTTOPRIGHT),
        (true, _, _, true) => Some(HTBOTTOMLEFT),
        (_, true, _, true) => Some(HTBOTTOMRIGHT),
        (true, _, _, _) => Some(HTLEFT),
        (_, true, _, _) => Some(HTRIGHT),
        (_, _, true, _) => Some(HTTOP),
        (_, _, _, true) => Some(HTBOTTOM),
        _ => None,
    }
}

#[cfg(any(target_os = "windows", test))]
fn scaled_resize_border_px(dpi: u32) -> i32 {
    let clamped_dpi = dpi.clamp(96, 960);
    ((6 * clamped_dpi + 48) / 96) as i32
}

#[cfg(target_os = "windows")]
type Hwnd = *mut core::ffi::c_void;

#[cfg(target_os = "windows")]
type SubclassProc = unsafe extern "system" fn(Hwnd, u32, usize, isize, usize, usize) -> isize;

#[cfg(target_os = "windows")]
static SUBCLASSED_HWND: AtomicIsize = AtomicIsize::new(0);

#[cfg(target_os = "windows")]
const FRAMELESS_SUBCLASS_ID: usize = 0x4744_4F43;

#[cfg(target_os = "windows")]
#[repr(C)]
#[allow(dead_code)]
struct MonitorInfo {
    cb_size: u32,
    rc_monitor: windows_sys::Win32::Foundation::RECT,
    rc_work: windows_sys::Win32::Foundation::RECT,
    dw_flags: u32,
}

#[cfg(target_os = "windows")]
#[repr(C)]
#[allow(dead_code)]
struct NccalcsizeParams {
    rgrc: [windows_sys::Win32::Foundation::RECT; 3],
    lppos: *mut core::ffi::c_void,
}

#[cfg(target_os = "windows")]
fn find_current_process_hwnd() -> Option<*mut core::ffi::c_void> {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindow, GetWindowThreadProcessId, IsWindowVisible,
        GW_OWNER,
    };

    #[link(name = "user32")]
    extern "system" {
        fn GetActiveWindow() -> *mut core::ffi::c_void;
    }

    struct EnumState {
        pid: u32,
        primary: *mut core::ffi::c_void,
        fallback: *mut core::ffi::c_void,
    }

    unsafe extern "system" fn enum_proc(hwnd: *mut core::ffi::c_void, lparam: isize) -> i32 {
        if hwnd.is_null() || lparam == 0 {
            return 1;
        }
        // SAFETY: `lparam` points to caller's stack-pinned `EnumState` during `EnumWindows`.
        let state = &mut *(lparam as *mut EnumState);
        let mut win_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &raw mut win_pid);
        if win_pid != state.pid || IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let owner = GetWindow(hwnd, GW_OWNER);
        if owner.is_null() {
            state.primary = hwnd;
            return 0;
        }
        if state.fallback.is_null() {
            state.fallback = hwnd;
        }
        1
    }

    let is_pid_match = |hwnd: *mut core::ffi::c_void, pid: u32, require_visible: bool| -> bool {
        if hwnd.is_null() {
            return false;
        }
        let mut win_pid: u32 = 0;
        // SAFETY: `win_pid` is valid writable memory for `GetWindowThreadProcessId`.
        unsafe {
            GetWindowThreadProcessId(hwnd, &raw mut win_pid);
        }
        if win_pid != pid {
            return false;
        }
        if require_visible {
            // SAFETY: `hwnd` belongs to the current process.
            unsafe { IsWindowVisible(hwnd) != 0 }
        } else {
            true
        }
    };

    // SAFETY: `GetCurrentProcessId` has no preconditions.
    let pid = unsafe { GetCurrentProcessId() };

    // SAFETY: `GetActiveWindow` returns the calling thread's active window or null.
    let active = unsafe { GetActiveWindow() };
    if is_pid_match(active, pid, true) {
        return Some(active);
    }

    // SAFETY: `GetForegroundWindow` returns the system foreground window or null.
    let fg = unsafe { GetForegroundWindow() };
    if is_pid_match(fg, pid, true) {
        return Some(fg);
    }

    let mut state = EnumState {
        pid,
        primary: core::ptr::null_mut(),
        fallback: core::ptr::null_mut(),
    };
    // SAFETY: `enum_proc` only borrows `state` while `EnumWindows` runs synchronously.
    unsafe {
        EnumWindows(Some(enum_proc), (&raw mut state) as isize);
    }
    if !state.primary.is_null() {
        return Some(state.primary);
    }
    if !state.fallback.is_null() {
        return Some(state.fallback);
    }
    if is_pid_match(active, pid, false) {
        return Some(active);
    }
    None
}

#[cfg(any(target_os = "windows", test))]
const WS_POPUP_STYLE: u32 = 0x8000_0000;
// WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX
#[cfg(any(target_os = "windows", test))]
const REQUIRED_OVERLAPPED_STYLE: u32 = 0x00CF_0000;

#[cfg(any(target_os = "windows", test))]
#[inline]
fn enforce_overlapped_window_style(style: u32) -> u32 {
    (style & !WS_POPUP_STYLE) | REQUIRED_OVERLAPPED_STYLE
}

#[cfg(target_os = "windows")]
#[repr(C)]
#[allow(dead_code)]
struct StyleStruct {
    style_old: u32,
    style_new: u32,
}

#[cfg(target_os = "windows")]
fn get_dpi_for_window_safe(hwnd: Hwnd) -> u32 {
    use std::sync::OnceLock;
    type GetDpiForWindowFn = unsafe extern "system" fn(Hwnd) -> u32;
    static FN_PTR: OnceLock<Option<GetDpiForWindowFn>> = OnceLock::new();

    let f = *FN_PTR.get_or_init(|| {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetModuleHandleW(lp_module_name: *const u16) -> *mut core::ffi::c_void;
            fn GetProcAddress(
                h_module: *mut core::ffi::c_void,
                lp_proc_name: *const core::ffi::c_char,
            ) -> *const core::ffi::c_void;
        }
        let module_name: Vec<u16> = "user32.dll\0".encode_utf16().collect();
        // SAFETY: `module_name` is NUL-terminated UTF-16; `user32.dll` is loaded in GUI processes.
        let hmod = unsafe { GetModuleHandleW(module_name.as_ptr()) };
        if hmod.is_null() {
            return None;
        }
        // SAFETY: `hmod` is valid and the symbol name is NUL-terminated ASCII.
        let sym = unsafe { GetProcAddress(hmod, c"GetDpiForWindow".as_ptr()) };
        if sym.is_null() {
            None
        } else {
            // SAFETY: `GetDpiForWindow` matches `extern "system" fn(HWND) -> UINT`.
            Some(unsafe {
                core::mem::transmute::<*const core::ffi::c_void, GetDpiForWindowFn>(sym)
            })
        }
    });

    if let Some(get_dpi) = f {
        // SAFETY: `hwnd` is a live window handle owned by the current process.
        let dpi = unsafe { get_dpi(hwnd) };
        if dpi > 0 {
            return dpi;
        }
    }
    96
}

#[cfg(target_os = "windows")]
fn get_dpi_for_monitor_safe(hmon: *mut core::ffi::c_void) -> u32 {
    use std::sync::OnceLock;
    const MDT_EFFECTIVE_DPI: i32 = 0;
    type GetDpiForMonitorFn =
        unsafe extern "system" fn(*mut core::ffi::c_void, i32, *mut u32, *mut u32) -> i32;
    static FN_PTR: OnceLock<Option<GetDpiForMonitorFn>> = OnceLock::new();

    let f = *FN_PTR.get_or_init(|| {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetModuleHandleW(lp_module_name: *const u16) -> *mut core::ffi::c_void;
            fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut core::ffi::c_void;
            fn GetProcAddress(
                h_module: *mut core::ffi::c_void,
                lp_proc_name: *const core::ffi::c_char,
            ) -> *const core::ffi::c_void;
        }
        let module_name: Vec<u16> = "shcore.dll\0".encode_utf16().collect();
        // SAFETY: NUL-terminated UTF-16 module name.
        let mut hmod = unsafe { GetModuleHandleW(module_name.as_ptr()) };
        if hmod.is_null() {
            // SAFETY: Loading `shcore.dll` (available on Win8.1+); kept loaded for process lifetime.
            hmod = unsafe { LoadLibraryW(module_name.as_ptr()) };
        }
        if hmod.is_null() {
            return None;
        }
        // SAFETY: `hmod` is valid and symbol name is NUL-terminated ASCII.
        let sym = unsafe { GetProcAddress(hmod, c"GetDpiForMonitor".as_ptr()) };
        if sym.is_null() {
            None
        } else {
            // SAFETY: `GetDpiForMonitor` matches `extern "system" fn(HMONITOR, INT, *mut u32, *mut u32) -> HRESULT`.
            Some(unsafe {
                core::mem::transmute::<*const core::ffi::c_void, GetDpiForMonitorFn>(sym)
            })
        }
    });

    if let Some(get_dpi) = f {
        let mut dpi_x: u32 = 0;
        let mut dpi_y: u32 = 0;
        // SAFETY: `hmon` is a valid HMONITOR and `dpi_x`/`dpi_y` are valid out-parameters.
        let hr = unsafe { get_dpi(hmon, MDT_EFFECTIVE_DPI, &raw mut dpi_x, &raw mut dpi_y) };
        if hr == 0 && dpi_x > 0 {
            return dpi_x;
        }
    }
    96
}

#[cfg(target_os = "windows")]
fn query_window_monitor_work_rect(hwnd: Hwnd) -> Option<windows_sys::Win32::Foundation::RECT> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::Shell::{
        SHAppBarMessage, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETSTATE, ABM_GETTASKBARPOS,
        ABS_AUTOHIDE, APPBARDATA,
    };

    const MONITOR_DEFAULTTONEAREST: u32 = 2;

    #[link(name = "user32")]
    extern "system" {
        fn MonitorFromWindow(hwnd: Hwnd, dw_flags: u32) -> *mut core::ffi::c_void;
        fn GetMonitorInfoW(hmonitor: *mut core::ffi::c_void, lpmi: *mut MonitorInfo) -> i32;
    }

    // SAFETY: `hwnd` is a live window handle owned by the current process.
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    if hmon.is_null() {
        return None;
    }
    let mut info = MonitorInfo {
        cb_size: core::mem::size_of::<MonitorInfo>() as u32,
        rc_monitor: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        rc_work: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        dw_flags: 0,
    };
    // SAFETY: `info.cb_size` is set to `size_of::<MonitorInfo>()` and `hmon` is non-null.
    let ok = unsafe { GetMonitorInfoW(hmon, &raw mut info) };
    let mut work = info.rc_work;
    if ok == 0 || work.right <= work.left || work.bottom <= work.top {
        return None;
    }

    // When the taskbar is set to auto-hide, `rc_work == rc_monitor`; inset the auto-hide
    // taskbar edge by 2px so hovering the edge can still reveal the taskbar while maximized.
    if work.left == info.rc_monitor.left
        && work.top == info.rc_monitor.top
        && work.right == info.rc_monitor.right
        && work.bottom == info.rc_monitor.bottom
    {
        let mut abd: APPBARDATA = unsafe { core::mem::zeroed() };
        abd.cbSize = core::mem::size_of::<APPBARDATA>() as u32;
        // SAFETY: `abd.cbSize` is initialized for `SHAppBarMessage`.
        let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &raw mut abd) };
        if (state & (ABS_AUTOHIDE as usize)) != 0 {
            // SAFETY: Querying taskbar edge rect via `ABM_GETTASKBARPOS`.
            let has_pos = unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &raw mut abd) } != 0;
            if has_pos {
                match abd.uEdge {
                    ABE_LEFT => work.left = work.left.saturating_add(2),
                    ABE_TOP => work.top = work.top.saturating_add(2),
                    ABE_RIGHT => work.right = work.right.saturating_sub(2),
                    _ => work.bottom = work.bottom.saturating_sub(2),
                }
            } else {
                work.bottom = work.bottom.saturating_sub(2);
            }
        }
    }

    Some(work)
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn frameless_subclass_proc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
    _id_subclass: usize,
    _ref_data: usize,
) -> isize {
    use windows_sys::Win32::Foundation::RECT;

    const GWL_STYLE: i32 = -16;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_STYLECHANGING: u32 = 0x007C;
    const WM_NCDESTROY: u32 = 0x0082;
    const WM_NCCALCSIZE: u32 = 0x0083;
    const WM_NCHITTEST: u32 = 0x0084;
    const WM_NCACTIVATE: u32 = 0x0086;
    const HTCLIENT: isize = 1;

    #[link(name = "comctl32")]
    extern "system" {
        fn DefSubclassProc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn RemoveWindowSubclass(hwnd: Hwnd, proc: SubclassProc, id_subclass: usize) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetWindowRect(hwnd: Hwnd, lp_rect: *mut RECT) -> i32;
        fn IsIconic(hwnd: Hwnd) -> i32;
        fn IsZoomed(hwnd: Hwnd) -> i32;
    }

    match msg {
        WM_STYLECHANGING => {
            if (wparam as i32) == GWL_STYLE && lparam != 0 {
                // SAFETY: `lparam` points to `STYLESTRUCT` during `WM_STYLECHANGING`.
                let ss = &mut *(lparam as *mut StyleStruct);
                ss.style_new = enforce_overlapped_window_style(ss.style_new);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_ERASEBKGND => 1,
        WM_NCACTIVATE => {
            if IsIconic(hwnd) == 0 {
                DefSubclassProc(hwnd, msg, wparam, -1)
            } else {
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
        }
        WM_NCCALCSIZE => {
            if wparam != 0 && lparam != 0 && IsZoomed(hwnd) != 0 {
                if let Some(work) = query_window_monitor_work_rect(hwnd) {
                    // SAFETY: `lparam` points to `NCCALCSIZE_PARAMS` when `wparam != 0`.
                    let params = &mut *(lparam as *mut NccalcsizeParams);
                    params.rgrc[0] = work;
                }
            }
            0
        }
        WM_NCHITTEST => {
            if IsZoomed(hwnd) == 0 {
                let mut rect = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                if GetWindowRect(hwnd, &raw mut rect) != 0 {
                    let x = (lparam & 0xFFFF) as i16 as i32;
                    let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                    let border = scaled_resize_border_px(get_dpi_for_window_safe(hwnd));
                    let bounds = (rect.left, rect.top, rect.right, rect.bottom);
                    classify_resize_hit(x, y, bounds, border).unwrap_or(HTCLIENT)
                } else {
                    HTCLIENT
                }
            } else {
                HTCLIENT
            }
        }
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, frameless_subclass_proc, FRAMELESS_SUBCLASS_ID);
            let _ = SUBCLASSED_HWND.compare_exchange(
                hwnd as isize,
                0,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        _ => DefSubclassProc(hwnd, msg, wparam, lparam),
    }
}

#[cfg(target_os = "windows")]
fn install_frameless_subclass(hwnd: Hwnd) {
    const GWL_STYLE: i32 = -16;

    #[link(name = "comctl32")]
    extern "system" {
        fn SetWindowSubclass(
            hwnd: Hwnd,
            proc: SubclassProc,
            id_subclass: usize,
            ref_data: usize,
        ) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongW(hwnd: Hwnd, index: i32) -> i32;
        fn SetWindowLongW(hwnd: Hwnd, index: i32, new_long: i32) -> i32;
    }

    let raw = hwnd as isize;
    if SUBCLASSED_HWND.load(Ordering::Acquire) != raw {
        // SAFETY: `hwnd` is a verified top-level window owned by the current process.
        let ok =
            unsafe { SetWindowSubclass(hwnd, frameless_subclass_proc, FRAMELESS_SUBCLASS_ID, 0) };
        if ok != 0 {
            SUBCLASSED_HWND.store(raw, Ordering::Release);
        }
    }

    if SUBCLASSED_HWND.load(Ordering::Acquire) == raw {
        // SAFETY: `hwnd` is owned by the current process and `GWL_STYLE` is a 32-bit bitmask.
        let cur_style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
        let desired_style = enforce_overlapped_window_style(cur_style);
        if desired_style != cur_style {
            // SAFETY: Clearing `WS_POPUP` and enforcing `REQUIRED_OVERLAPPED_STYLE` restores
            // DWM overlapped-window frame semantics while `WM_NCCALCSIZE` keeps it frameless.
            unsafe {
                SetWindowLongW(hwnd, GWL_STYLE, desired_style as i32);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn apply_win_chrome_to_hwnd(hwnd: Hwnd, dark: bool, maximized: bool) -> WinChromeStatus {
    const DWMWA_NCRENDERING_POLICY: u32 = 2;
    const DWMNCRP_ENABLED: u32 = 2;
    const DWMWA_USE_IMMERSIVE_DARK_MODE_PRE20H1: u32 = 19;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWCP_DONOTROUND: u32 = 1;
    const DWMWCP_ROUND: u32 = 2;
    const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
    // Win32 COLORREF uses 0x00BBGGRR layout: Dark #2C3340, Light #D0CED8.
    const DWM_BORDER_DARK_BGR: u32 = 0x0040_332C;
    const DWM_BORDER_LIGHT_BGR: u32 = 0x00D8_CED0;

    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    #[repr(C)]
    struct DwmMargins {
        cx_left_width: i32,
        cx_right_width: i32,
        cy_top_height: i32,
        cy_bottom_height: i32,
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: Hwnd,
            dw_attribute: u32,
            pv_attribute: *const core::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: Hwnd, p_mar_inset: *const DwmMargins) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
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

    install_frameless_subclass(hwnd);

    let ncrp: u32 = DWMNCRP_ENABLED;
    let dark_val: u32 = u32::from(dark);
    let corner_pref: u32 = if maximized {
        DWMWCP_DONOTROUND
    } else {
        DWMWCP_ROUND
    };
    let border_color: u32 = if maximized {
        DWMWA_COLOR_NONE
    } else if dark {
        DWM_BORDER_DARK_BGR
    } else {
        DWM_BORDER_LIGHT_BGR
    };
    let margins = DwmMargins {
        cx_left_width: 0,
        cx_right_width: 0,
        cy_top_height: 0,
        cy_bottom_height: if maximized { 0 } else { 1 },
    };

    // SAFETY: `hwnd` is owned by the current process and each pointer matches the Win32 DWM ABI.
    let (corner_hr, border_hr) = unsafe {
        // 1. Ensure DWM non-client rendering is enabled.
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            (&raw const ncrp).cast::<core::ffi::c_void>(),
            core::mem::size_of::<u32>() as u32,
        );
        // 2. Immersive dark mode (20, fallback 19 on Win10 pre-20H1).
        let dark_hr = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark_val).cast::<core::ffi::c_void>(),
            core::mem::size_of::<u32>() as u32,
        );
        if dark_hr != 0 {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE_PRE20H1,
                (&raw const dark_val).cast::<core::ffi::c_void>(),
                core::mem::size_of::<u32>() as u32,
            );
        }
        // 3. Rounded corners (Win11+).
        let corner_hr = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner_pref).cast::<core::ffi::c_void>(),
            core::mem::size_of::<u32>() as u32,
        );
        // 4. Subtle outer border color (Win11+).
        let border_hr = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&raw const border_color).cast::<core::ffi::c_void>(),
            core::mem::size_of::<u32>() as u32,
        );
        // 5. Extend 1px bottom margin when unmaximized so DWM draws native drop shadows.
        let _ = DwmExtendFrameIntoClientArea(hwnd, &raw const margins);
        // 6. Trigger frame recalculation immediately.
        let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(hwnd, core::ptr::null_mut(), 0, 0, 0, 0, flags);
        (corner_hr, border_hr)
    };

    WinChromeStatus {
        applied: true,
        native_dwm_border: corner_hr == 0 && border_hr == 0,
    }
}

/// OS-backed guard that keeps the single-instance lock alive until dropped.
#[derive(Debug)]
pub struct SingleInstanceGuard {
    #[cfg(target_os = "windows")]
    mutex_handle: isize,
    #[cfg(unix)]
    _lock_file: Option<std::fs::File>,
}

#[cfg(target_os = "windows")]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        if self.mutex_handle != 0 {
            // SAFETY: `mutex_handle` is a valid Win32 mutex handle owned by this guard.
            unsafe {
                CloseHandle(self.mutex_handle as *mut core::ffi::c_void);
            }
            self.mutex_handle = 0;
        }
    }
}

/// Outcome of attempting to acquire the application single-instance lock.
#[derive(Debug)]
pub enum SingleInstanceOutcome {
    /// This process is the primary instance; keep the guard alive for the process lifetime.
    Primary(SingleInstanceGuard),
    /// Another instance is already running (and was focused when supported by the OS).
    AlreadyRunning,
}

/// Acquires the process-wide single-instance lock (`gemini-dock`), focusing the existing window
/// and returning [`SingleInstanceOutcome::AlreadyRunning`] if another instance is already active.
pub fn acquire_single_instance() -> SingleInstanceOutcome {
    #[cfg(target_os = "windows")]
    {
        acquire_single_instance_windows(r"Local\gemini-dock-single-instance-v1", true)
    }
    #[cfg(unix)]
    {
        acquire_single_instance_unix("gemini-dock")
    }
    #[cfg(not(any(target_os = "windows", unix)))]
    {
        SingleInstanceOutcome::Primary(SingleInstanceGuard {})
    }
}

#[cfg(target_os = "windows")]
fn acquire_single_instance_windows(
    mutex_name: &str,
    focus_existing: bool,
) -> SingleInstanceOutcome {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};

    let mut wide: Vec<u16> = mutex_name.encode_utf16().collect();
    wide.push(0);

    // SAFETY: `wide` is NUL-terminated UTF-16 and security attributes are null (default).
    let handle = unsafe { CreateMutexW(core::ptr::null(), 0, wide.as_ptr()) };
    if handle.is_null() {
        return SingleInstanceOutcome::Primary(SingleInstanceGuard { mutex_handle: 0 });
    }

    // SAFETY: `GetLastError` immediately inspects the result of `CreateMutexW`.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if focus_existing {
            // SAFETY: `GetCurrentProcessId` has no preconditions.
            let my_pid = unsafe { GetCurrentProcessId() };
            focus_existing_gemini_dock_window(my_pid);
        }
        // SAFETY: `handle` is a valid mutex handle we are releasing immediately.
        unsafe {
            CloseHandle(handle);
        }
        return SingleInstanceOutcome::AlreadyRunning;
    }

    SingleInstanceOutcome::Primary(SingleInstanceGuard {
        mutex_handle: handle as isize,
    })
}

#[cfg(target_os = "windows")]
fn focus_existing_gemini_dock_window(my_pid: u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    #[link(name = "user32")]
    extern "system" {
        fn IsZoomed(hwnd: Hwnd) -> i32;
    }

    struct SearchState {
        my_pid: u32,
        found: Hwnd,
    }

    unsafe extern "system" fn enum_proc(hwnd: Hwnd, lparam: isize) -> i32 {
        if hwnd.is_null() || lparam == 0 {
            return 1;
        }
        // SAFETY: `lparam` points to caller's stack-pinned `SearchState` during `EnumWindows`.
        let state = &mut *(lparam as *mut SearchState);
        let mut win_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &raw mut win_pid);
        if win_pid == 0 || win_pid == state.my_pid {
            return 1;
        }
        let mut title_buf = [0u16; 128];
        let len = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
        if len > 0 {
            let title = String::from_utf16_lossy(&title_buf[..len as usize]);
            if title.eq_ignore_ascii_case("gemini-dock") {
                state.found = hwnd;
                return 0;
            }
        }
        1
    }

    let mut state = SearchState {
        my_pid,
        found: core::ptr::null_mut(),
    };
    // SAFETY: `enum_proc` borrows `state` only for the synchronous duration of `EnumWindows`.
    unsafe {
        EnumWindows(Some(enum_proc), (&raw mut state) as isize);
    }
    if !state.found.is_null() {
        // SAFETY: `state.found` is a top-level HWND returned by `EnumWindows`.
        unsafe {
            if IsIconic(state.found) != 0
                || IsWindowVisible(state.found) == 0
                || IsZoomed(state.found) == 0
            {
                ShowWindow(state.found, SW_RESTORE);
            } else {
                ShowWindow(state.found, SW_SHOW);
            }
            SetForegroundWindow(state.found);
        }
    }
}

#[cfg(unix)]
fn acquire_single_instance_unix(lock_stem: &str) -> SingleInstanceOutcome {
    use std::fs::OpenOptions;
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::AsRawFd;

    let lock_path = std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .map(|v| PathBuf::from(v.trim()))
        .filter(|p| !p.as_os_str().is_empty() && p.is_dir())
        .map(|dir| dir.join(format!("{lock_stem}.lock")))
        .unwrap_or_else(|| {
            // SAFETY: `geteuid` has no preconditions.
            let uid = unsafe { libc::geteuid() };
            PathBuf::from(format!("/tmp/{lock_stem}-{uid}.lock"))
        });

    let file = match OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .open(&lock_path)
    {
        Ok(f) => f,
        Err(_) => return SingleInstanceOutcome::Primary(SingleInstanceGuard { _lock_file: None }),
    };

    // SAFETY: `file.as_raw_fd()` is a valid open file descriptor.
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc == 0 {
        return SingleInstanceOutcome::Primary(SingleInstanceGuard {
            _lock_file: Some(file),
        });
    }

    let err = std::io::Error::last_os_error();
    if err.kind() == std::io::ErrorKind::WouldBlock {
        SingleInstanceOutcome::AlreadyRunning
    } else {
        SingleInstanceOutcome::Primary(SingleInstanceGuard { _lock_file: None })
    }
}

/// Opens a native OS folder selection dialog and returns the selected directory path.
///
/// Blocking call — invoke from a background thread when calling from an immediate-mode UI loop.
pub fn pick_folder_dialog(initial_dir: Option<&Path>, title: &str) -> Option<PathBuf> {
    pick_dialog_impl(DialogKind::Folder, initial_dir, Some(title))
        .ok()
        .flatten()
}

/// Opens a native OS folder selection dialog, distinguishing user cancellation (`Ok(None)`)
/// from missing/unavailable OS dialog tools (`Err(reason)`).
///
/// Blocking call — invoke from a background thread when calling from an immediate-mode UI loop.
pub fn pick_folder_dialog_checked(initial_dir: Option<&Path>) -> Result<Option<PathBuf>, String> {
    pick_dialog_impl(DialogKind::Folder, initial_dir, None)
}

/// Opens a native OS file selection dialog, distinguishing user cancellation (`Ok(None)`)
/// from missing/unavailable OS dialog tools (`Err(reason)`).
///
/// Blocking call — invoke from a background thread when calling from an immediate-mode UI loop.
pub fn pick_file_dialog_checked(initial_dir: Option<&Path>) -> Result<Option<PathBuf>, String> {
    pick_dialog_impl(DialogKind::File, initial_dir, None)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DialogKind {
    Folder,
    File,
}

fn pick_dialog_impl(
    kind: DialogKind,
    initial_dir: Option<&Path>,
    title: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    let clean_title = title
        .map(|t| t.replace(['\r', '\n'], " "))
        .unwrap_or_default();
    let trimmed_title = clean_title.trim();

    #[cfg(target_os = "windows")]
    {
        use crate::apply_no_window_std;
        use std::process::{Command, Stdio};

        const FOLDER_SCRIPT_PARTS: &[&str] = &[
            "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); ",
            "Add-Type -AssemblyName System.Windows.Forms; ",
            "[System.Windows.Forms.Application]::EnableVisualStyles(); ",
            "$dlg = New-Object System.Windows.Forms.FolderBrowserDialog; ",
            "$dlg.ShowNewFolderButton = $true; ",
            "if ($dlg.PSObject.Properties['AutoUpgradeEnabled']) { ",
            "$dlg.AutoUpgradeEnabled = $true }; ",
            "if ($dlg.PSObject.Properties['UseDescriptionForTitle']) { ",
            "$dlg.UseDescriptionForTitle = $true }; ",
            "if ($env:GEMINI_DOCK_DIALOG_TITLE) { ",
            "$dlg.Description = $env:GEMINI_DOCK_DIALOG_TITLE }; ",
            "if ($env:GEMINI_DOCK_DIALOG_INIT -and ",
            "(Test-Path -LiteralPath $env:GEMINI_DOCK_DIALOG_INIT)) { ",
            "$dlg.SelectedPath = $env:GEMINI_DOCK_DIALOG_INIT }; ",
            "$owner = New-Object System.Windows.Forms.Form -Property @{ TopMost = $true }; ",
            "if ($dlg.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK ",
            "-and $dlg.SelectedPath) { [Console]::Out.Write($dlg.SelectedPath) }; ",
            "$owner.Dispose(); $dlg.Dispose()",
        ];

        const FILE_SCRIPT_PARTS: &[&str] = &[
            "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); ",
            "Add-Type -AssemblyName System.Windows.Forms; ",
            "[System.Windows.Forms.Application]::EnableVisualStyles(); ",
            "$dlg = New-Object System.Windows.Forms.OpenFileDialog; ",
            "$dlg.CheckFileExists = $true; ",
            "$dlg.Multiselect = $false; ",
            "if ($env:GEMINI_DOCK_DIALOG_TITLE) { ",
            "$dlg.Title = $env:GEMINI_DOCK_DIALOG_TITLE }; ",
            "if ($env:GEMINI_DOCK_DIALOG_INIT -and ",
            "(Test-Path -LiteralPath $env:GEMINI_DOCK_DIALOG_INIT)) { ",
            "$dlg.InitialDirectory = $env:GEMINI_DOCK_DIALOG_INIT }; ",
            "$owner = New-Object System.Windows.Forms.Form -Property @{ TopMost = $true }; ",
            "if ($dlg.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK ",
            "-and $dlg.FileName) { [Console]::Out.Write($dlg.FileName) }; ",
            "$owner.Dispose(); $dlg.Dispose()",
        ];

        let ps_script = match kind {
            DialogKind::Folder => FOLDER_SCRIPT_PARTS.concat(),
            DialogKind::File => FILE_SCRIPT_PARTS.concat(),
        };

        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-STA", "-Command", &ps_script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        if !trimmed_title.is_empty() {
            cmd.env("GEMINI_DOCK_DIALOG_TITLE", trimmed_title);
        } else {
            cmd.env_remove("GEMINI_DOCK_DIALOG_TITLE");
        }
        if let Some(dir) = initial_dir.filter(|p| p.exists()) {
            cmd.env("GEMINI_DOCK_DIALOG_INIT", dir);
        } else {
            cmd.env_remove("GEMINI_DOCK_DIALOG_INIT");
        }
        apply_no_window_std(&mut cmd);

        let out = cmd
            .output()
            .map_err(|e| format!("Failed to launch Windows file dialog: {e}"))?;
        if !out.status.success() {
            let err_msg = String::from_utf8_lossy(&out.stderr);
            let detail = err_msg.trim();
            return if detail.is_empty() {
                let status = out.status;
                Err(format!("Windows file dialog exited with status {status}"))
            } else {
                Err(format!("Windows file dialog failed: {detail}"))
            };
        }
        Ok(parse_dialog_output_bytes(true, &out.stdout))
    }

    #[cfg(target_os = "linux")]
    {
        use std::process::{Command, Stdio};

        let prefer_kde = std::env::var("XDG_CURRENT_DESKTOP")
            .map(|v| v.to_ascii_lowercase().contains("kde"))
            .unwrap_or(false);
        let candidates: [&str; 4] = if prefer_kde {
            ["kdialog", "qarma", "zenity", "yad"]
        } else {
            ["zenity", "yad", "kdialog", "qarma"]
        };

        let mut last_err: Option<String> = None;

        for tool in candidates {
            let mut cmd = Command::new(tool);
            match tool {
                "zenity" | "qarma" => {
                    cmd.arg("--file-selection");
                    if kind == DialogKind::Folder {
                        cmd.arg("--directory");
                    }
                    if !trimmed_title.is_empty() {
                        cmd.arg(format!("--title={trimmed_title}"));
                    }
                    if let Some(dir) = initial_dir.filter(|p| p.exists()) {
                        let mut dir_str = dir.to_string_lossy().into_owned();
                        if !dir_str.ends_with('/') {
                            dir_str.push('/');
                        }
                        cmd.arg(format!("--filename={dir_str}"));
                    }
                }
                "yad" => {
                    cmd.arg("--file");
                    if kind == DialogKind::Folder {
                        cmd.arg("--directory");
                    }
                    if !trimmed_title.is_empty() {
                        cmd.arg(format!("--title={trimmed_title}"));
                    }
                    if let Some(dir) = initial_dir.filter(|p| p.exists()) {
                        let mut dir_str = dir.to_string_lossy().into_owned();
                        if !dir_str.ends_with('/') {
                            dir_str.push('/');
                        }
                        cmd.arg(format!("--filename={dir_str}"));
                    }
                }
                "kdialog" => {
                    let mode = match kind {
                        DialogKind::Folder => "--getexistingdirectory",
                        DialogKind::File => "--getopenfilename",
                    };
                    cmd.arg(mode);
                    if let Some(dir) = initial_dir.filter(|p| p.exists()) {
                        cmd.arg(dir);
                    } else {
                        cmd.arg(".");
                    }
                    if !trimmed_title.is_empty() {
                        cmd.args(["--title", trimmed_title]);
                    }
                }
                _ => continue,
            }

            cmd.stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());

            match cmd.output() {
                Ok(out) => {
                    return Ok(parse_dialog_output_bytes(out.status.success(), &out.stdout));
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(err) => {
                    last_err = Some(format!("{tool}: {err}"));
                }
            }
        }

        match last_err {
            Some(detail) => Err(format!(
                "No native file dialog found (install zenity or kdialog): {detail}"
            )),
            None => Err("No native file dialog found (install zenity or kdialog)".to_string()),
        }
    }

    #[cfg(target_os = "macos")]
    {
        use std::process::{Command, Stdio};

        let verb = match kind {
            DialogKind::Folder => "choose folder",
            DialogKind::File => "choose file",
        };
        let script = format!(
            "set initDir to system attribute \"GEMINI_DOCK_DIALOG_INIT\"\n\
             set dlgTitle to system attribute \"GEMINI_DOCK_DIALOG_TITLE\"\n\
             if initDir is not \"\" and dlgTitle is not \"\" then\n\
                 POSIX path of ({verb} with prompt dlgTitle default location (POSIX file initDir))\n\
             else if initDir is not \"\" then\n\
                 POSIX path of ({verb} default location (POSIX file initDir))\n\
             else if dlgTitle is not \"\" then\n\
                 POSIX path of ({verb} with prompt dlgTitle)\n\
             else\n\
                 POSIX path of ({verb})\n\
             end if"
        );

        let mut cmd = Command::new("osascript");
        cmd.args(["-e", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        if !trimmed_title.is_empty() {
            cmd.env("GEMINI_DOCK_DIALOG_TITLE", trimmed_title);
        } else {
            cmd.env("GEMINI_DOCK_DIALOG_TITLE", "");
        }
        if let Some(dir) = initial_dir.filter(|p| p.exists()) {
            cmd.env("GEMINI_DOCK_DIALOG_INIT", dir);
        } else {
            cmd.env("GEMINI_DOCK_DIALOG_INIT", "");
        }

        let out = cmd
            .output()
            .map_err(|e| format!("Failed to launch macOS file dialog: {e}"))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            if stderr.contains("-128") || stderr.to_ascii_lowercase().contains("cancel") {
                return Ok(None);
            }
            return Err(format!("macOS file dialog failed: {}", stderr.trim()));
        }
        Ok(parse_dialog_output_bytes(true, &out.stdout))
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = (kind, initial_dir, trimmed_title);
        Err("Native file dialog is not supported on this platform".to_string())
    }
}

#[allow(dead_code)]
fn parse_dialog_output_bytes(success: bool, stdout: &[u8]) -> Option<PathBuf> {
    if !success {
        return None;
    }
    let raw = String::from_utf8_lossy(stdout);
    let trimmed = raw.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

#[cfg(any(target_os = "windows", test))]
fn strip_windows_verbatim_prefix(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let stripped = if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(clean) = raw.strip_prefix(r"\\?\") {
        clean.to_string()
    } else {
        raw.into_owned()
    };
    stripped.replace('/', r"\")
}

/// Opens a directory in the OS file manager, or reveals/highlights a file in its parent folder.
///
/// - Windows: absolutizes the path, strips `\\?\` verbatim prefixes, normalizes `/` -> `\`,
///   and launches `explorer.exe /select,"<path>"` for files (falling back to opening the parent
///   folder when the file path contains a comma `,`, which breaks Explorer's `/select` parser),
///   or `explorer.exe "<dir>"` for folders.
/// - macOS: `open -R <file>` or `open <dir>`.
/// - Linux/other Unix: `xdg-open <dir>` (opens the parent directory when given a file).
pub fn open_in_file_manager(path: &Path) -> Result<(), PlatformError> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};

        let abs = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        };
        let resolved = std::fs::canonicalize(&abs).unwrap_or(abs);

        let mut cmd = Command::new("explorer.exe");
        if resolved.is_file() {
            let clean = strip_windows_verbatim_prefix(&resolved).replace('"', "");
            if clean.contains(',') {
                if let Some(parent) = resolved.parent() {
                    cmd.arg(strip_windows_verbatim_prefix(parent));
                } else {
                    cmd.arg(clean);
                }
            } else {
                cmd.raw_arg(format!("/select,\"{clean}\""));
            }
        } else if resolved.is_dir() {
            let clean = strip_windows_verbatim_prefix(&resolved);
            cmd.arg(clean);
        } else if let Some(parent) = resolved.parent().filter(|p| p.is_dir()) {
            let clean = strip_windows_verbatim_prefix(parent);
            cmd.arg(clean);
        } else {
            return Err(PlatformError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("path does not exist: {}", path.display()),
            )));
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(PlatformError::Io)?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        use std::process::{Command, Stdio};

        let mut cmd = Command::new("open");
        if path.is_file() {
            cmd.arg("-R").arg(path);
        } else if path.is_dir() {
            cmd.arg(path);
        } else if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
            cmd.arg(parent);
        } else {
            return Err(PlatformError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("path does not exist: {}", path.display()),
            )));
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(PlatformError::Io)?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::process::{Command, Stdio};

        let target = if path.is_file() {
            path.parent().unwrap_or(path)
        } else if path.is_dir() {
            path
        } else if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
            parent
        } else {
            return Err(PlatformError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("path does not exist: {}", path.display()),
            )));
        };
        Command::new("xdg-open")
            .arg(target)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(PlatformError::Io)?;
        Ok(())
    }

    #[cfg(not(any(target_os = "windows", unix)))]
    {
        let _ = path;
        Err(PlatformError::SpawnFailed(
            "file manager launch not supported on this platform".to_string(),
        ))
    }
}

/// Returns `true` when running inside a Linux Wayland session (`WAYLAND_DISPLAY` or
/// `XDG_SESSION_TYPE=wayland`), where compositors restrict global hotkeys and window placement.
pub fn is_wayland_session() -> bool {
    #[cfg(target_os = "linux")]
    {
        let has_display = std::env::var("WAYLAND_DISPLAY")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
        let is_type = std::env::var("XDG_SESSION_TYPE")
            .map(|v| v.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false);
        has_display || is_type
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Detects whether another application (e.g. fullscreen game or presentation) is currently
/// running in exclusive/presentation fullscreen mode so `gemini-dock` can yield Always-on-top.
pub fn is_other_app_fullscreen() -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::Shell::{
            SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
        };
        let mut state: i32 = 0;
        // SAFETY: `state` is a valid out-parameter pointer for `SHQueryUserNotificationState`.
        let hr = unsafe { SHQueryUserNotificationState(&raw mut state) };
        if hr == 0 {
            return state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE;
        }
        false
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Manages customizable global hotkey registration for toggling the sidebar.
///
/// Automatically unregisters the hotkey on [`Drop`] so re-registering a new or
/// identical shortcut from Settings never fails with a duplicate registration error.
pub struct GlobalHotkeyHandle {
    manager: GlobalHotKeyManager,
    hotkey: HotKey,
    spec: String,
}

impl GlobalHotkeyHandle {
    /// Registers the default `Alt+Space` global shortcut.
    pub fn register_default() -> Result<Self, PlatformError> {
        Self::register("Alt+Space")
    }

    /// Registers a custom shortcut string (e.g. `"Alt+Space"`, `"Ctrl+Shift+G"`, `"F9"`).
    pub fn register(spec: &str) -> Result<Self, PlatformError> {
        let hotkey = parse_hotkey_spec(spec)
            .ok_or_else(|| PlatformError::HotkeyFailed(format!("unsupported hotkey: {spec}")))?;
        let manager =
            GlobalHotKeyManager::new().map_err(|e| PlatformError::HotkeyFailed(e.to_string()))?;
        manager
            .register(hotkey)
            .map_err(|e| PlatformError::HotkeyFailed(e.to_string()))?;
        Ok(Self {
            manager,
            hotkey,
            spec: spec.to_string(),
        })
    }

    /// Rebinds this handle in-place to a new shortcut string, rolling back if registration fails.
    pub fn rebind(&mut self, new_spec: &str) -> Result<u32, PlatformError> {
        let next = parse_hotkey_spec(new_spec).ok_or_else(|| {
            PlatformError::HotkeyFailed(format!("unsupported hotkey: {new_spec}"))
        })?;
        let prev = self.hotkey;
        let _ = self.manager.unregister(prev);
        if let Err(e) = self.manager.register(next) {
            let _ = self.manager.register(prev);
            return Err(PlatformError::HotkeyFailed(e.to_string()));
        }
        self.hotkey = next;
        self.spec = new_spec.to_string();
        Ok(self.hotkey.id())
    }

    pub fn hotkey_id(&self) -> u32 {
        self.hotkey.id()
    }

    pub fn spec(&self) -> &str {
        &self.spec
    }
}

impl Drop for GlobalHotkeyHandle {
    fn drop(&mut self) {
        let _ = self.manager.unregister(self.hotkey);
    }
}

/// Non-blocking poll for a `Pressed` global hotkey event matching `hotkey_id`.
///
/// Drains any queued events and returns `true` if the target hotkey was pressed.
pub fn try_recv_hotkey_event(hotkey_id: u32) -> bool {
    let rx = GlobalHotKeyEvent::receiver();
    let mut matched = false;
    while let Ok(ev) = rx.try_recv() {
        if ev.id == hotkey_id && ev.state == HotKeyState::Pressed {
            matched = true;
        }
    }
    matched
}

/// Handle to a background global-hotkey listener thread consuming 0% CPU while idle.
pub struct HotkeyListener {
    active_id: Arc<AtomicU32>,
    stopped: Arc<AtomicBool>,
}

impl HotkeyListener {
    /// Updates the hotkey ID that wakes the listener callback (`0` disables triggering).
    pub fn set_hotkey_id(&self, hotkey_id: u32) {
        self.active_id.store(hotkey_id, Ordering::SeqCst);
    }

    /// Disables further callback invocations.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.active_id.store(0, Ordering::SeqCst);
    }
}

impl Drop for HotkeyListener {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Spawns a lightweight background thread blocked on `GlobalHotKeyEvent::receiver().recv()`.
///
/// Consumes 0% idle CPU and invokes `on_trigger` only on `HotKeyState::Pressed` matching
/// the currently active hotkey ID, allowing a hidden or minimized window to wake immediately.
pub fn spawn_hotkey_listener<F>(initial_hotkey_id: u32, on_trigger: F) -> HotkeyListener
where
    F: Fn() + Send + 'static,
{
    let active_id = Arc::new(AtomicU32::new(initial_hotkey_id));
    let stopped = Arc::new(AtomicBool::new(false));
    let id_ref = Arc::clone(&active_id);
    let stop_ref = Arc::clone(&stopped);

    let _ = std::thread::Builder::new()
        .name("gemini-dock-hotkey".into())
        .spawn(move || {
            let rx = GlobalHotKeyEvent::receiver();
            while let Ok(ev) = rx.recv() {
                if stop_ref.load(Ordering::SeqCst) {
                    break;
                }
                let expected = id_ref.load(Ordering::SeqCst);
                if expected != 0 && ev.id == expected && ev.state == HotKeyState::Pressed {
                    on_trigger();
                }
            }
        });

    HotkeyListener { active_id, stopped }
}

pub fn parse_hotkey_spec(spec: &str) -> Option<HotKey> {
    let mut mods = Modifiers::empty();
    let mut code: Option<Code> = None;

    for raw_part in spec.split('+') {
        let part = raw_part.trim().to_ascii_lowercase();
        if part.is_empty() {
            return None;
        }
        match part.as_str() {
            "alt" => mods |= Modifiers::ALT,
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "shift" => mods |= Modifiers::SHIFT,
            "super" | "win" | "meta" | "cmd" => mods |= Modifiers::SUPER,
            key => {
                if code.is_some() {
                    return None;
                }
                code = Some(parse_key_code(key)?);
            }
        }
    }

    let key = code?;
    let mods_opt = if mods.is_empty() { None } else { Some(mods) };
    Some(HotKey::new(mods_opt, key))
}

fn parse_key_code(key: &str) -> Option<Code> {
    let c = match key {
        "a" => Code::KeyA,
        "b" => Code::KeyB,
        "c" => Code::KeyC,
        "d" => Code::KeyD,
        "e" => Code::KeyE,
        "f" => Code::KeyF,
        "g" => Code::KeyG,
        "h" => Code::KeyH,
        "i" => Code::KeyI,
        "j" => Code::KeyJ,
        "k" => Code::KeyK,
        "l" => Code::KeyL,
        "m" => Code::KeyM,
        "n" => Code::KeyN,
        "o" => Code::KeyO,
        "p" => Code::KeyP,
        "q" => Code::KeyQ,
        "r" => Code::KeyR,
        "s" => Code::KeyS,
        "t" => Code::KeyT,
        "u" => Code::KeyU,
        "v" => Code::KeyV,
        "w" => Code::KeyW,
        "x" => Code::KeyX,
        "y" => Code::KeyY,
        "z" => Code::KeyZ,
        "0" => Code::Digit0,
        "1" => Code::Digit1,
        "2" => Code::Digit2,
        "3" => Code::Digit3,
        "4" => Code::Digit4,
        "5" => Code::Digit5,
        "6" => Code::Digit6,
        "7" => Code::Digit7,
        "8" => Code::Digit8,
        "9" => Code::Digit9,
        "f1" => Code::F1,
        "f2" => Code::F2,
        "f3" => Code::F3,
        "f4" => Code::F4,
        "f5" => Code::F5,
        "f6" => Code::F6,
        "f7" => Code::F7,
        "f8" => Code::F8,
        "f9" => Code::F9,
        "f10" => Code::F10,
        "f11" => Code::F11,
        "f12" => Code::F12,
        "space" => Code::Space,
        "tab" => Code::Tab,
        "enter" | "return" => Code::Enter,
        "escape" | "esc" => Code::Escape,
        "backspace" => Code::Backspace,
        "delete" | "del" => Code::Delete,
        "insert" | "ins" => Code::Insert,
        "home" => Code::Home,
        "end" => Code::End,
        "pageup" | "pgup" => Code::PageUp,
        "pagedown" | "pgdn" => Code::PageDown,
        "up" | "arrowup" => Code::ArrowUp,
        "down" | "arrowdown" => Code::ArrowDown,
        "left" | "arrowleft" => Code::ArrowLeft,
        "right" | "arrowright" => Code::ArrowRight,
        "backquote" | "`" | "tilde" => Code::Backquote,
        "minus" | "-" => Code::Minus,
        "equal" | "=" => Code::Equal,
        "bracketleft" | "[" => Code::BracketLeft,
        "bracketright" | "]" => Code::BracketRight,
        "backslash" | "\\" => Code::Backslash,
        "semicolon" | ";" => Code::Semicolon,
        "quote" | "'" => Code::Quote,
        "comma" | "," => Code::Comma,
        "period" | "." => Code::Period,
        "slash" | "/" => Code::Slash,
        _ => return None,
    };
    Some(c)
}

/// Computes the right-edge sidebar rectangle in **logical points** for the current monitor's
/// work area, properly accounting for Per-Monitor DPI scaling (`pixels_per_point`).
///
/// On Windows, resolves the monitor under the cursor via `MonitorFromPoint` + `GetMonitorInfoW`
/// and falls back to `SPI_GETWORKAREA`, converting physical work-area pixels into logical points
/// so `ViewportCommand::OuterPosition` / `InnerSize` docks flush to the right edge at 100%,
/// 125%, 150%, and 200% scaling without overflowing off-screen.
pub fn right_dock_rect(width_pt: f32, docked: bool, pixels_per_point: f32) -> SidebarRect {
    right_dock_rect_for_monitor(width_pt, docked, pixels_per_point, None)
}

/// Computes the right-edge sidebar rectangle in logical points, honoring an optional viewport
/// `monitor_size_pt` (`(width, height)` in logical points) on Linux/non-Windows so 1366x768,
/// 1080p@150% DPI, and 4K screens never fall back to a hardcoded `1920x1040` rect.
pub fn right_dock_rect_for_monitor(
    width_pt: f32,
    docked: bool,
    pixels_per_point: f32,
    monitor_size_pt: Option<(f32, f32)>,
) -> SidebarRect {
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.25 {
        pixels_per_point
    } else {
        1.0
    };

    #[cfg(target_os = "windows")]
    {
        if let Some((left, top, right, bottom, monitor_ppp)) =
            query_current_monitor_work_area_and_dpi()
        {
            let target_ppp = monitor_ppp.unwrap_or(ppp);
            return compute_right_dock_from_work_area_px(
                WorkAreaPx {
                    left: left as f32,
                    top: top as f32,
                    right: right as f32,
                    bottom: bottom as f32,
                },
                width_pt,
                docked,
                target_ppp,
            );
        }
    }

    let (mon_w_pt, mon_h_pt) = match monitor_size_pt {
        Some((w, h)) if w.is_finite() && h.is_finite() && w >= 400.0 && h >= 400.0 => {
            (w, (h - 40.0).max(480.0))
        }
        _ => (1920.0, 1040.0),
    };

    compute_right_dock_from_work_area_px(
        WorkAreaPx {
            left: 0.0,
            top: 0.0,
            right: mon_w_pt * ppp,
            bottom: mon_h_pt * ppp,
        },
        width_pt,
        docked,
        ppp,
    )
}

#[derive(Debug, Clone, Copy)]
struct WorkAreaPx {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

fn compute_right_dock_from_work_area_px(
    work: WorkAreaPx,
    width_pt: f32,
    docked: bool,
    pixels_per_point: f32,
) -> SidebarRect {
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.25 {
        pixels_per_point
    } else {
        1.0
    };
    let left_pt = work.left / ppp;
    let top_pt = work.top / ppp;
    let right_pt = work.right / ppp;
    let bottom_pt = work.bottom / ppp;

    let work_w_pt = (right_pt - left_pt).max(360.0);
    let work_h_pt = (bottom_pt - top_pt).max(480.0);

    let margin = if docked { 0.0 } else { 12.0 };
    let max_fit_w = (work_w_pt - margin * 2.0).max(360.0);
    let width = width_pt.clamp(360.0, 460.0).min(max_fit_w);
    let height = (work_h_pt - margin * 2.0).max(480.0);
    let x = (right_pt - width - margin).max(left_pt);
    let y = top_pt + margin;

    SidebarRect {
        x,
        y,
        width,
        height,
    }
}

#[cfg(target_os = "windows")]
fn query_current_monitor_work_area_and_dpi() -> Option<(i32, i32, i32, i32, Option<f32>)> {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, SystemParametersInfoW, SPI_GETWORKAREA,
    };

    const MONITOR_DEFAULTTONEAREST: u32 = 2;

    #[link(name = "user32")]
    extern "system" {
        fn MonitorFromPoint(pt: POINT, dw_flags: u32) -> *mut core::ffi::c_void;
        fn GetMonitorInfoW(hmonitor: *mut core::ffi::c_void, lpmi: *mut MonitorInfo) -> i32;
    }

    let mut pt = POINT { x: 0, y: 0 };
    // SAFETY: `pt` is valid writable memory for `GetCursorPos`.
    let got_cursor = unsafe { GetCursorPos(&raw mut pt) };
    if got_cursor != 0 {
        // SAFETY: `MonitorFromPoint` accepts any screen point and returns a valid HMONITOR or null.
        let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
        if !hmon.is_null() {
            let mut info = MonitorInfo {
                cb_size: core::mem::size_of::<MonitorInfo>() as u32,
                rc_monitor: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                rc_work: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                dw_flags: 0,
            };
            // SAFETY: `info.cb_size` is set to `size_of::<MonitorInfo>()` and `hmon` is non-null.
            let ok = unsafe { GetMonitorInfoW(hmon, &raw mut info) };
            if ok != 0
                && info.rc_work.right > info.rc_work.left
                && info.rc_work.bottom > info.rc_work.top
            {
                let dpi = get_dpi_for_monitor_safe(hmon);
                let monitor_ppp = (dpi as f32 / 96.0).clamp(0.5, 8.0);
                return Some((
                    info.rc_work.left,
                    info.rc_work.top,
                    info.rc_work.right,
                    info.rc_work.bottom,
                    Some(monitor_ppp),
                ));
            }
        }
    }

    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    // SAFETY: `rect` is valid writable memory matching `SPI_GETWORKAREA`.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            (&raw mut rect).cast::<core::ffi::c_void>(),
            0,
        )
    };
    if ok != 0 && rect.right > rect.left && rect.bottom > rect.top {
        return Some((rect.left, rect.top, rect.right, rect.bottom, None));
    }

    None
}

struct MetricsCache {
    last_sample: Option<Instant>,
    cached: SystemMetrics,
}

/// Native sidebar window operations and 2-second cached metrics sampler.
pub struct NativeWindowOps {
    cache: Mutex<MetricsCache>,
}

impl Default for NativeWindowOps {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeWindowOps {
    pub fn new() -> Self {
        Self {
            cache: Mutex::new(MetricsCache {
                last_sample: None,
                cached: SystemMetrics::default(),
            }),
        }
    }

    /// Computes the DPI-aware right-docked rectangle in logical points.
    pub fn compute_sidebar_rect_dpi(
        &self,
        width_pt: f32,
        docked: bool,
        pixels_per_point: f32,
    ) -> SidebarRect {
        right_dock_rect(width_pt, docked, pixels_per_point)
    }
}

impl SidebarWindowOps for NativeWindowOps {
    fn compute_sidebar_rect(&self, width_px: f32, docked: bool) -> SidebarRect {
        right_dock_rect(width_px, docked, 1.0)
    }

    fn apply_window_mode(&self, hwnd_raw: Option<isize>, rect: SidebarRect, always_on_top: bool) {
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW,
            };

            if let Some(hwnd) = hwnd_raw {
                if hwnd != 0 {
                    let effective_top = always_on_top && !is_other_app_fullscreen();
                    let insert_after = if effective_top {
                        HWND_TOPMOST
                    } else {
                        HWND_NOTOPMOST
                    };
                    // SAFETY: Caller supplies a valid native HWND.
                    unsafe {
                        SetWindowPos(
                            hwnd as *mut core::ffi::c_void,
                            insert_after,
                            rect.x as i32,
                            rect.y as i32,
                            rect.width as i32,
                            rect.height as i32,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    }
                }
            }
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = (hwnd_raw, rect, always_on_top);
        }
    }

    fn sample_metrics(&self) -> SystemMetrics {
        let mut guard = match self.cache.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(last) = guard.last_sample {
            if last.elapsed() < Duration::from_secs(2) {
                return guard.cached;
            }
        }

        let metrics = SystemMetrics {
            process_ram_mb: read_process_ram_mb(),
            process_cpu_pct: 0.0,
            gpu_util_pct: None,
        };
        guard.last_sample = Some(Instant::now());
        guard.cached = metrics;
        metrics
    }
}

fn read_process_ram_mb() -> f32 {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;

        let mut counters: PROCESS_MEMORY_COUNTERS = unsafe { core::mem::zeroed() };
        counters.cb = core::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        // SAFETY: `GetCurrentProcess()` returns a valid pseudo-handle and `counters` is initialized.
        let ok =
            unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &raw mut counters, counters.cb) };
        if ok != 0 {
            return counters.WorkingSetSize as f32 / (1024.0 * 1024.0);
        }
        0.0
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(statm) = std::fs::read_to_string("/proc/self/statm") {
            let mut parts = statm.split_whitespace();
            let _total_pages = parts.next();
            if let Some(rss_pages_str) = parts.next() {
                if let Ok(rss_pages) = rss_pages_str.parse::<u64>() {
                    // SAFETY: `_SC_PAGESIZE` is a standard POSIX sysconf query.
                    let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as u64;
                    return (rss_pages * page_size) as f32 / (1024.0 * 1024.0);
                }
            }
        }
        0.0
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_rect_clamps_width() {
        let ops = NativeWindowOps::new();
        let rect = ops.compute_sidebar_rect(400.0, true);
        assert!((rect.width - 400.0).abs() < f32::EPSILON);
        assert!(rect.height >= 480.0);
    }

    #[test]
    fn right_dock_rect_scales_across_dpis() {
        let fhd = WorkAreaPx {
            left: 0.0,
            top: 0.0,
            right: 1920.0,
            bottom: 1040.0,
        };
        // 1920x1040 @ 100% DPI -> logical 1920x1040, right-docked 390pt -> x = 1530
        let r100 = compute_right_dock_from_work_area_px(fhd, 390.0, true, 1.0);
        assert!((r100.x - 1530.0).abs() < 0.01);
        assert!((r100.width - 390.0).abs() < 0.01);
        assert!((r100.height - 1040.0).abs() < 0.01);

        // 1920x1040 @ 125% DPI -> logical 1536x832, right-docked 390pt -> x = 1146
        let r125 = compute_right_dock_from_work_area_px(fhd, 390.0, true, 1.25);
        assert!((r125.x - 1146.0).abs() < 0.01);
        assert!(((r125.x + r125.width) * 1.25 - 1920.0).abs() < 0.1);
        assert!((r125.height - 832.0).abs() < 0.01);

        // 2560x1380 @ 150% DPI -> logical 1706.67x920, right-docked 390pt -> flush right
        let qhd = WorkAreaPx {
            left: 0.0,
            top: 0.0,
            right: 2560.0,
            bottom: 1380.0,
        };
        let r150 = compute_right_dock_from_work_area_px(qhd, 390.0, true, 1.5);
        assert!(((r150.x + r150.width) * 1.5 - 2560.0).abs() < 0.1);
        assert!((r150.height - 920.0).abs() < 0.01);

        // 3840x2080 @ 200% DPI -> logical 1920x1040
        let uhd = WorkAreaPx {
            left: 0.0,
            top: 0.0,
            right: 3840.0,
            bottom: 2080.0,
        };
        let r200 = compute_right_dock_from_work_area_px(uhd, 390.0, true, 2.0);
        assert!((r200.x - 1530.0).abs() < 0.01);
        assert!((r200.height - 1040.0).abs() < 0.01);

        // Secondary monitor shifted right (1920..3840 @ 100%)
        let secondary = WorkAreaPx {
            left: 1920.0,
            top: 0.0,
            right: 3840.0,
            bottom: 1040.0,
        };
        let r_sec = compute_right_dock_from_work_area_px(secondary, 390.0, true, 1.0);
        assert!((r_sec.x - 3450.0).abs() < 0.01);
    }

    #[test]
    fn parses_expanded_custom_hotkeys() {
        assert!(parse_hotkey_spec("Alt+Space").is_some());
        assert!(parse_hotkey_spec("Ctrl+Shift+G").is_some());
        assert!(parse_hotkey_spec("Alt+G").is_some());
        assert!(parse_hotkey_spec("Ctrl+Alt+A").is_some());
        assert!(parse_hotkey_spec("Ctrl+Shift+Z").is_some());
        assert!(parse_hotkey_spec("Alt+0").is_some());
        assert!(parse_hotkey_spec("Ctrl+9").is_some());
        assert!(parse_hotkey_spec("F1").is_some());
        assert!(parse_hotkey_spec("Ctrl+F12").is_some());
        assert!(parse_hotkey_spec("Alt+Tab").is_some());
        assert!(parse_hotkey_spec("Ctrl+`").is_some());
        assert!(parse_hotkey_spec("Super+Shift+Backquote").is_some());

        assert!(parse_hotkey_spec("InvalidKey").is_none());
        assert!(parse_hotkey_spec("Alt+UnknownKey").is_none());
        assert!(parse_hotkey_spec("Alt+").is_none());
        assert!(parse_hotkey_spec("Ctrl+A+B").is_none());
    }

    #[test]
    fn metrics_sample_returns_non_negative_ram() {
        let ops = NativeWindowOps::new();
        let m = ops.sample_metrics();
        assert!(m.process_ram_mb >= 0.0);
    }

    #[test]
    fn parse_dialog_output_handles_utf8_and_cancel() {
        assert_eq!(
            parse_dialog_output_bytes(true, "D:\\프로젝트\\workspace\r\n".as_bytes()),
            Some(PathBuf::from("D:\\프로젝트\\workspace"))
        );
        assert_eq!(
            parse_dialog_output_bytes(true, "\u{feff}C:\\Users\\dev\\Docs\n".as_bytes()),
            Some(PathBuf::from("C:\\Users\\dev\\Docs"))
        );
        assert_eq!(parse_dialog_output_bytes(true, b"   \n"), None);
        assert_eq!(parse_dialog_output_bytes(false, b"C:\\Users\\dev"), None);
    }

    #[test]
    fn apply_win11_window_chrome_is_safe_without_window() {
        let _ = apply_win11_window_chrome(true);
        let _ = apply_win11_window_chrome_ex(false, true);
        let status = install_and_apply_win_chrome(0, true, false);
        assert_eq!(status, WinChromeStatus::default());
        assert!(!set_window_outer_rect_px(0, 0, 0, 400, 600));
    }

    #[test]
    fn enforce_overlapped_window_style_clears_popup_and_sets_required_flags() {
        let popup_only = WS_POPUP_STYLE | 0x1000_0000; // WS_POPUP | WS_VISIBLE
        let fixed = enforce_overlapped_window_style(popup_only);
        assert_eq!(fixed & WS_POPUP_STYLE, 0);
        assert_eq!(fixed & REQUIRED_OVERLAPPED_STYLE, REQUIRED_OVERLAPPED_STYLE);
        assert_ne!(fixed & 0x1000_0000, 0); // preserves WS_VISIBLE
    }

    #[cfg(any(target_os = "windows", unix))]
    #[test]
    fn single_instance_lock_detects_second_holder_and_releases_on_drop() {
        let unique = format!("gemini-dock-test-lock-{}", std::process::id());
        #[cfg(target_os = "windows")]
        let acquire = || acquire_single_instance_windows(&format!(r"Local\{unique}"), false);
        #[cfg(unix)]
        let acquire = || acquire_single_instance_unix(&unique);

        let first = acquire();
        assert!(matches!(first, SingleInstanceOutcome::Primary(_)));

        let second = acquire();
        assert!(matches!(second, SingleInstanceOutcome::AlreadyRunning));

        drop(first);

        let third = acquire();
        assert!(matches!(third, SingleInstanceOutcome::Primary(_)));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn primary_monitor_work_area_pt_returns_positive_bounds() {
        let (w, h) = primary_monitor_work_area_pt().expect("primary monitor work area");
        assert!(w >= 320.0 && h >= 240.0);
    }

    #[test]
    fn classify_resize_hit_covers_all_eight_edges_and_interior() {
        let rect = (100, 200, 900, 800);
        let hit = |x, y| classify_resize_hit(x, y, rect, 8);

        // Four corners
        assert_eq!(hit(100, 200), Some(HTTOPLEFT));
        assert_eq!(hit(107, 207), Some(HTTOPLEFT));
        assert_eq!(hit(899, 200), Some(HTTOPRIGHT));
        assert_eq!(hit(892, 207), Some(HTTOPRIGHT));
        assert_eq!(hit(100, 799), Some(HTBOTTOMLEFT));
        assert_eq!(hit(107, 792), Some(HTBOTTOMLEFT));
        assert_eq!(hit(899, 799), Some(HTBOTTOMRIGHT));
        assert_eq!(hit(892, 792), Some(HTBOTTOMRIGHT));

        // Four cardinal edges
        assert_eq!(hit(100, 500), Some(HTLEFT));
        assert_eq!(hit(107, 500), Some(HTLEFT));
        assert_eq!(hit(899, 500), Some(HTRIGHT));
        assert_eq!(hit(892, 500), Some(HTRIGHT));
        assert_eq!(hit(500, 200), Some(HTTOP));
        assert_eq!(hit(500, 207), Some(HTTOP));
        assert_eq!(hit(500, 799), Some(HTBOTTOM));
        assert_eq!(hit(500, 792), Some(HTBOTTOM));

        // Client interior (center + 1px inside every border)
        assert_eq!(hit(500, 500), None);
        assert_eq!(hit(108, 208), None);
        assert_eq!(hit(891, 208), None);
        assert_eq!(hit(108, 791), None);
        assert_eq!(hit(891, 791), None);

        // Outside window rect and degenerate inputs
        assert_eq!(hit(99, 500), None);
        assert_eq!(hit(901, 500), None);
        assert_eq!(hit(500, 199), None);
        assert_eq!(hit(500, 801), None);
        assert_eq!(classify_resize_hit(500, 500, rect, 0), None);
        let inverted = (900, 200, 100, 800);
        assert_eq!(classify_resize_hit(500, 500, inverted, 8), None);
    }

    #[test]
    fn classify_resize_hit_handles_negative_multimonitor_coords_and_dpi() {
        let left_monitor = (-1920, -1080, -800, -320);
        let hit = |x, y| classify_resize_hit(x, y, left_monitor, 10);

        assert_eq!(hit(-1920, -1080), Some(HTTOPLEFT));
        assert_eq!(hit(-801, -321), Some(HTBOTTOMRIGHT));
        assert_eq!(hit(-1915, -700), Some(HTLEFT));
        assert_eq!(hit(-1360, -700), None);

        assert_eq!(scaled_resize_border_px(0), 6);
        assert_eq!(scaled_resize_border_px(96), 6);
        assert_eq!(scaled_resize_border_px(120), 8);
        assert_eq!(scaled_resize_border_px(144), 9);
        assert_eq!(scaled_resize_border_px(192), 12);
    }

    #[test]
    fn strip_windows_verbatim_prefix_handles_drive_unc_and_unicode() {
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\D:\프로젝트\workspace\AGENTS.md")),
            r"D:\프로젝트\workspace\AGENTS.md"
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\UNC\server\share\skills")),
            r"\\server\share\skills"
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"C:/Users/dev/.gemini/skills")),
            r"C:\Users\dev\.gemini\skills"
        );
    }

    #[test]
    fn open_in_file_manager_rejects_missing_path() {
        let missing = Path::new("/definitely/nonexistent/gemini_dock_missing_dir_xyz/file.md");
        assert!(open_in_file_manager(missing).is_err());
    }
}
