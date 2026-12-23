//! Gemini Web (`--app=https://gemini.google.com/app`) cross-platform browser bridge.
//!
//! Launches a genuine, user-installed Chromium-based browser in standalone PWA `--app` mode using
//! the user's normal default profile (no `--user-data-dir`, no `--remote-debugging-port`, no
//! automation flags, detached from any sandbox Job Object) and pairs it side-by-side with
//! `gemini-dock` on the active monitor.

use std::path::PathBuf;
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
use std::process::{Command, Stdio};

/// Target Gemini Web application URL (skips marketing landing redirect when signed in).
pub const GEMINI_WEB_URL: &str = "https://gemini.google.com/app";

/// Supported Chromium-based browser families (plus OS default browser fallback).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserKind {
    Chrome,
    Edge,
    Brave,
    Chromium,
    DefaultFallback,
}

impl BrowserKind {
    fn display_name(self) -> &'static str {
        match self {
            Self::Chrome => "Google Chrome",
            Self::Edge => "Microsoft Edge",
            Self::Brave => "Brave",
            Self::Chromium => "Chromium",
            Self::DefaultFallback => "Default Browser",
        }
    }
}

/// A detected local Chromium-family browser installation capable of `--app=` mode.
#[derive(Debug, Clone)]
pub struct DetectedBrowser {
    pub kind: BrowserKind,
    pub display_name: String,
    pub executable: PathBuf,
    pub flatpak_app_id: Option<String>,
}

/// Opaque handle to the paired Gemini Web window (Win32 `HWND` cast to `u64`, or X11 XID).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebWindowHandle(pub u64);

/// Outcome of attempting to pair-snap the Gemini Web window alongside `gemini-dock`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapOutcome {
    Snapped,
    FocusedOnly,
    WaylandManualHint,
    FallbackDefaultBrowser,
}

/// Result returned by [`launch_or_focus_gemini_web`].
#[derive(Debug, Clone)]
pub struct LaunchSnapResult {
    pub handle: Option<WebWindowHandle>,
    pub browser_name: String,
    pub snap_outcome: SnapOutcome,
}

/// Physical pixel rectangle `(x, y, width, height)`.
#[cfg(any(target_os = "windows", target_os = "linux", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PixelRect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// Ordered probe list respecting explicit user preference first, then the OS default Chromium
/// browser (so Chrome users do not open signed-out Edge), then standard fallbacks.
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos", test))]
fn browser_probe_order(
    preferred: Option<BrowserKind>,
    os_default: Option<BrowserKind>,
) -> Vec<BrowserKind> {
    const FALLBACK_ORDER: [BrowserKind; 4] = [
        BrowserKind::Chrome,
        BrowserKind::Edge,
        BrowserKind::Brave,
        BrowserKind::Chromium,
    ];

    let mut order = Vec::with_capacity(FALLBACK_ORDER.len());
    let mut push_unique = |kind: BrowserKind| {
        if kind != BrowserKind::DefaultFallback && !order.contains(&kind) {
            order.push(kind);
        }
    };

    if let Some(pref) = preferred {
        push_unique(pref);
    }
    if let Some(def) = os_default {
        push_unique(def);
    }
    for kind in FALLBACK_ORDER {
        push_unique(kind);
    }
    order
}

/// Computes flush side-by-side physical-pixel rectangles `(web_rect, dock_rect)` within a
/// monitor work area `(work_left, work_top, work_right, work_bottom)` at scale factor `ppp`.
#[cfg(any(target_os = "windows", target_os = "linux", test))]
fn compute_paired_split_rects(
    work_left: i32,
    work_top: i32,
    work_right: i32,
    work_bottom: i32,
    dock_w_pt: f32,
    ppp: f32,
) -> Option<(PixelRect, PixelRect)> {
    let work_w = work_right.saturating_sub(work_left);
    let work_h = work_bottom.saturating_sub(work_top);
    if work_w <= 1 || work_h <= 0 {
        return None;
    }

    let ppp_safe = if ppp.is_finite() && ppp > 0.0_f32 {
        ppp.clamp(0.5_f32, 8.0_f32)
    } else {
        1.0_f32
    };
    let work_w_pt = work_w as f32 / ppp_safe;

    let mut clamped_dock_pt = if dock_w_pt.is_finite() && dock_w_pt > 0.0_f32 {
        dock_w_pt.clamp(390.0_f32, 460.0_f32)
    } else {
        390.0_f32
    };
    if work_w_pt < 1100.0_f32 {
        let narrow_cap = (work_w_pt * 0.42_f32).max(360.0_f32);
        clamped_dock_pt = clamped_dock_pt.min(narrow_cap);
    }

    let max_dock_px = (work_w / 2).max(1);
    let dock_w_px = ((clamped_dock_pt * ppp_safe).round() as i32).clamp(1, max_dock_px);
    let web_w_px = work_w.saturating_sub(dock_w_px).max(1);
    let dock_x = work_left.saturating_add(web_w_px);
    let actual_dock_w = work_right.saturating_sub(dock_x).max(1);

    let web_rect = PixelRect {
        x: work_left,
        y: work_top,
        w: web_w_px,
        h: work_h,
    };
    let dock_rect = PixelRect {
        x: dock_x,
        y: work_top,
        w: actual_dock_w,
        h: work_h,
    };
    Some((web_rect, dock_rect))
}

/// Strips zero-width format characters (e.g. Edge's `U+200B` in `Microsoft\u{200b} Edge`).
#[cfg(any(target_os = "windows", target_os = "linux", test))]
fn strip_zero_width(input: &str) -> String {
    input
        .chars()
        .filter(|&c| !matches!(c, '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}'))
        .collect()
}

/// Scores a Chromium top-level window title for Gemini `--app` matching.
///
/// Higher score = stronger match (`0` = not a match):
/// - `100`: newly spawned `--app` window with Gemini title (no browser brand suffix)
/// - `85`: pre-existing `--app` window with Gemini title (no browser brand suffix)
/// - `60`: newly spawned `--app` window in cold-load or Google login state (no brand suffix)
/// - `40`: newly spawned brandless `--app` window (e.g. already navigated to a chat title)
/// - `20`: tabbed browser window with Gemini active tab (only when `allow_tabbed_fallback`)
#[cfg(any(target_os = "windows", target_os = "linux", test))]
fn score_gemini_window_title(title: &str, is_new: bool, allow_tabbed_fallback: bool) -> i32 {
    const BRAND_SUFFIXES: &[&str] = &[
        "- google chrome",
        "- chrome",
        "- microsoft edge",
        "- edge",
        "- brave",
        "- chromium",
        "- vivaldi",
        "\u{2014} google chrome",
        "\u{2014} chrome",
        "\u{2014} microsoft edge",
        "\u{2014} edge",
        "\u{2014} brave",
        "\u{2014} chromium",
        "\u{2014} vivaldi",
    ];
    const BRAND_SUBSTRINGS: &[&str] = &[
        " - chrome",
        " - google chrome",
        " - microsoft edge",
        " - edge",
        " - brave",
        " - chromium",
        " - vivaldi",
        "\u{2014} google chrome",
        "\u{2014} microsoft edge",
        "\u{2014} chrome",
        "\u{2014} edge",
        "\u{2014} brave",
        "\u{2014} chromium",
        "\u{2014} vivaldi",
        "- google chrome (",
        " - chrome (",
        "- microsoft edge (",
        " - edge (",
    ];

    let cleaned = strip_zero_width(title);
    let lower = cleaned.trim().to_lowercase();
    if lower.is_empty() {
        return 0;
    }

    // Never hijack repo / IDE / browser tabs referencing gemini-dock or GitHub.
    if lower.contains("gemini-dock") || lower.contains("github") {
        return 0;
    }

    let has_browser_brand = BRAND_SUFFIXES.iter().any(|sfx| lower.ends_with(sfx))
        || BRAND_SUBSTRINGS.iter().any(|sub| lower.contains(sub));
    let is_gemini = lower.contains("gemini");
    let is_loading_or_login = lower.contains("gemini.google.com")
        || lower == "untitled"
        || lower == "\u{C81C}\u{BAA9} \u{C5C6}\u{C74C}"
        || lower.contains("google accounts")
        || lower.contains("accounts.google.com")
        || lower.contains("sign in")
        || lower.contains("\u{B85C}\u{ADF8}\u{C778}");

    if !has_browser_brand {
        if is_gemini {
            return if is_new { 100 } else { 85 };
        }
        if is_new && is_loading_or_login {
            return 60;
        }
        if is_new {
            return 40;
        }
        return 0;
    }

    if allow_tabbed_fallback && is_gemini {
        20
    } else {
        0
    }
}

#[cfg(any(target_os = "windows", test))]
fn parse_windows_prog_id(prog_id: &str) -> Option<BrowserKind> {
    let lower = prog_id.trim().to_ascii_lowercase();
    if lower.starts_with("chromium") {
        Some(BrowserKind::Chromium)
    } else if lower.starts_with("chromehtml") || lower.starts_with("chrome") {
        Some(BrowserKind::Chrome)
    } else if lower.starts_with("msedgehtm") || lower.starts_with("msedge") {
        Some(BrowserKind::Edge)
    } else if lower.starts_with("bravehtml") || lower.starts_with("brave") {
        Some(BrowserKind::Brave)
    } else {
        None
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_linux_desktop_browser(desktop_entry: &str) -> Option<BrowserKind> {
    let lower = desktop_entry.trim().to_ascii_lowercase();
    if lower.contains("google-chrome") || lower.contains("com.google.chrome") {
        Some(BrowserKind::Chrome)
    } else if lower.contains("microsoft-edge") || lower.contains("com.microsoft.edge") {
        Some(BrowserKind::Edge)
    } else if lower.contains("brave") {
        Some(BrowserKind::Brave)
    } else if lower.contains("chromium") {
        Some(BrowserKind::Chromium)
    } else {
        None
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_xprop_workarea(output: &str) -> Option<(i32, i32, i32, i32)> {
    let values = output.split('=').nth(1)?;
    let nums: Vec<i32> = values
        .split(',')
        .filter_map(|part| part.trim().parse::<i32>().ok())
        .collect();
    if nums.len() >= 4 && nums[2] > 0 && nums[3] > 0 {
        Some((nums[0], nums[1], nums[2], nums[3]))
    } else {
        None
    }
}

/// Detects the best installed Chromium-family browser capable of `--app=` mode.
///
/// Honors `preferred` first (returning `None` for `BrowserKind::DefaultFallback`), then promotes
/// the user's OS default browser when it is Chromium-based so their signed-in Google session is
/// preserved automatically.
pub fn detect_chromium_browser(preferred: Option<BrowserKind>) -> Option<DetectedBrowser> {
    if preferred == Some(BrowserKind::DefaultFallback) {
        return None;
    }

    #[cfg(target_os = "windows")]
    {
        win::detect_chromium_browser_win(preferred)
    }
    #[cfg(target_os = "linux")]
    {
        linux::detect_chromium_browser_linux(preferred)
    }
    #[cfg(target_os = "macos")]
    {
        macos::detect_chromium_browser_macos(preferred)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = preferred;
        None
    }
}

/// Launches or re-focuses a standalone Gemini Web (`--app=https://gemini.google.com/app`)
/// window and pairs it side-by-side with `gemini-dock` on the active monitor.
///
/// Blocking call (may poll up to ~3.5s on cold launch) — run off the UI thread.
pub fn launch_or_focus_gemini_web(
    dock_hwnd: Option<isize>,
    dock_w_pt: f32,
    cached: Option<WebWindowHandle>,
    preferred: Option<BrowserKind>,
) -> Result<LaunchSnapResult, String> {
    #[cfg(target_os = "windows")]
    {
        win::launch_or_focus_gemini_web_win(dock_hwnd, dock_w_pt, cached, preferred)
    }
    #[cfg(target_os = "linux")]
    {
        linux::launch_or_focus_gemini_web_linux(dock_hwnd, dock_w_pt, cached, preferred)
    }
    #[cfg(target_os = "macos")]
    {
        macos::launch_or_focus_gemini_web_macos(dock_hwnd, dock_w_pt, cached, preferred)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = (dock_hwnd, dock_w_pt, cached, preferred);
        Err("Gemini Web launch is not supported on this operating system".to_string())
    }
}

/// Arranges `web_handle` (left) and `dock_hwnd` (right) flush across the monitor work area.
pub fn snap_paired_windows(
    dock_hwnd: Option<isize>,
    web_handle: WebWindowHandle,
    dock_w_pt: f32,
) -> SnapOutcome {
    #[cfg(target_os = "windows")]
    {
        win::snap_paired_windows_win(dock_hwnd, web_handle, dock_w_pt)
    }
    #[cfg(target_os = "linux")]
    {
        linux::snap_paired_windows_linux(dock_hwnd, web_handle, dock_w_pt)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (dock_hwnd, web_handle, dock_w_pt);
        SnapOutcome::FocusedOnly
    }
}

/// Restores (if minimized) and raises `handle` to foreground focus.
pub fn focus_web_window(handle: WebWindowHandle) -> bool {
    #[cfg(target_os = "windows")]
    {
        win::focus_web_window_win(handle)
    }
    #[cfg(target_os = "linux")]
    {
        linux::focus_web_window_linux(handle)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = handle;
        false
    }
}

/// Spawns the detected Chromium browser detached using the user's normal default profile.
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
fn launch_chromium_detached(
    browser: &DetectedBrowser,
    initial_bounds_dip: Option<(i32, i32, i32, i32)>,
) -> Result<(), String> {
    let mut cmd = Command::new(&browser.executable);
    if let Some(app_id) = &browser.flatpak_app_id {
        cmd.arg("run").arg(app_id);
    }
    cmd.arg(format!("--app={GEMINI_WEB_URL}"));
    if let Some((x, y, w, h)) = initial_bounds_dip {
        cmd.arg(format!("--window-position={x},{y}"));
        cmd.arg(format!("--window-size={w},{h}"));
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("failed to launch {}: {err}", browser.display_name))
}

#[cfg(target_os = "windows")]
mod win {
    use super::*;
    use std::collections::HashSet;
    use std::path::Path;
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, POINT, RECT};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::Shell::{
        SHAppBarMessage, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETSTATE, ABM_GETTASKBARPOS,
        ABS_AUTOHIDE, APPBARDATA,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindow, GetWindowTextW, GetWindowThreadProcessId,
        IsIconic, IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindow, GW_OWNER,
        SWP_NOACTIVATE, SWP_NOZORDER, SW_RESTORE,
    };

    type Hwnd = *mut core::ffi::c_void;
    type Hkey = *mut core::ffi::c_void;

    const HKEY_CURRENT_USER: Hkey = (-0x7FFF_FFFF_isize) as Hkey;
    const HKEY_LOCAL_MACHINE: Hkey = (-0x7FFF_FFFE_isize) as Hkey;
    const KEY_READ: u32 = 0x0002_0019;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;

    const MONITOR_DEFAULTTOPRIMARY: u32 = 1;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOPMOST: i32 = 0x0000_0008;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SW_SHOWNORMAL: i32 = 1;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    const CHROMIUM_EXES: &[&str] = &[
        "chrome.exe",
        "msedge.exe",
        "brave.exe",
        "chromium.exe",
        "vivaldi.exe",
    ];

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: RECT,
        rc_work: RECT,
        dw_flags: u32,
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hkey: Hkey,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut Hkey,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: Hkey,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegCloseKey(hkey: Hkey) -> i32;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmGetWindowAttribute(
            hwnd: Hwnd,
            dw_attribute: u32,
            pv_attribute: *mut core::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: Hwnd,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    #[link(name = "user32")]
    extern "system" {
        fn IsWindow(hwnd: Hwnd) -> i32;
        fn IsZoomed(hwnd: Hwnd) -> i32;
        fn GetClassNameW(hwnd: Hwnd, lp_class_name: *mut u16, n_max_count: i32) -> i32;
        fn GetWindowRect(hwnd: Hwnd, lp_rect: *mut RECT) -> i32;
        fn MonitorFromWindow(hwnd: Hwnd, dw_flags: u32) -> *mut core::ffi::c_void;
        fn MonitorFromPoint(pt: POINT, dw_flags: u32) -> *mut core::ffi::c_void;
        fn GetMonitorInfoW(hmonitor: *mut core::ffi::c_void, lpmi: *mut MonitorInfo) -> i32;
        fn GetWindowLongW(hwnd: Hwnd, index: i32) -> i32;
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
        fn BringWindowToTop(hwnd: Hwnd) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn ExpandEnvironmentStringsW(lp_src: *const u16, lp_dst: *mut u16, n_size: u32) -> u32;
        fn GetCurrentThreadId() -> u32;
        fn OpenProcess(
            dw_desired_access: u32,
            b_inherit_handle: i32,
            dw_process_id: u32,
        ) -> *mut core::ffi::c_void;
        fn QueryFullProcessImageNameW(
            h_process: *mut core::ffi::c_void,
            dw_flags: u32,
            lp_exe_name: *mut u16,
            lpdw_size: *mut u32,
        ) -> i32;
    }

    fn encode_wide(s: &str) -> Vec<u16> {
        let mut wide: Vec<u16> = s.encode_utf16().collect();
        wide.push(0);
        wide
    }

    fn expand_env_string(raw: &str) -> String {
        if !raw.contains('%') {
            return raw.to_string();
        }
        let src = encode_wide(raw);
        let mut buf = vec![0u16; 1024];
        let cap = buf.len() as u32;
        // SAFETY: `src` is NUL-terminated UTF-16 and `buf` has capacity `cap`.
        let len = unsafe { ExpandEnvironmentStringsW(src.as_ptr(), buf.as_mut_ptr(), cap) };
        if len == 0 || len as usize > buf.len() {
            return raw.to_string();
        }
        let usable = (len as usize).saturating_sub(1);
        String::from_utf16_lossy(&buf[..usable])
    }

    fn read_registry_string(root: Hkey, sub_key: &str, value_name: Option<&str>) -> Option<String> {
        let sub_key_w = encode_wide(sub_key);
        let mut hkey: Hkey = core::ptr::null_mut();
        // SAFETY: `sub_key_w` is NUL-terminated UTF-16 and `hkey` is a valid out-pointer.
        let open_rc =
            unsafe { RegOpenKeyExW(root, sub_key_w.as_ptr(), 0, KEY_READ, &raw mut hkey) };
        if open_rc != 0 || hkey.is_null() {
            return None;
        }

        let value_w = value_name.map(encode_wide);
        let value_ptr = value_w.as_ref().map_or(core::ptr::null(), Vec::as_ptr);

        let mut reg_type: u32 = 0;
        let mut byte_len: u32 = 0;
        // SAFETY: Querying size only with null data pointer on open `hkey`.
        let size_rc = unsafe {
            RegQueryValueExW(
                hkey,
                value_ptr,
                core::ptr::null_mut(),
                &raw mut reg_type,
                core::ptr::null_mut(),
                &raw mut byte_len,
            )
        };
        if size_rc != 0
            || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ)
            || byte_len == 0
            || byte_len > 65_536
        {
            // SAFETY: `hkey` was successfully opened above.
            unsafe {
                RegCloseKey(hkey);
            }
            return None;
        }

        let mut wide_buf = vec![0u16; (byte_len as usize).div_ceil(2)];
        let mut read_bytes = (wide_buf.len() * 2) as u32;
        // SAFETY: `wide_buf` is allocated with `read_bytes` writable bytes.
        let read_rc = unsafe {
            RegQueryValueExW(
                hkey,
                value_ptr,
                core::ptr::null_mut(),
                &raw mut reg_type,
                wide_buf.as_mut_ptr().cast::<u8>(),
                &raw mut read_bytes,
            )
        };
        // SAFETY: Always close `hkey`.
        unsafe {
            RegCloseKey(hkey);
        }
        if read_rc != 0 {
            return None;
        }

        let units = (read_bytes as usize / 2).min(wide_buf.len());
        let slice = &wide_buf[..units];
        let trimmed_end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        let text = String::from_utf16_lossy(&slice[..trimmed_end]);
        let expanded = if reg_type == REG_EXPAND_SZ {
            expand_env_string(&text)
        } else {
            text
        };
        let cleaned = expanded.trim().to_string();
        if cleaned.is_empty() {
            None
        } else {
            Some(cleaned)
        }
    }

    fn detect_default_chromium_kind_win() -> Option<BrowserKind> {
        let prog_id = read_registry_string(
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
            Some("ProgId"),
        )?;
        parse_windows_prog_id(&prog_id)
    }

    fn probe_app_paths(exe_name: &str) -> Option<PathBuf> {
        let paths = [
            (
                HKEY_CURRENT_USER,
                format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}"),
            ),
            (
                HKEY_LOCAL_MACHINE,
                format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}"),
            ),
            (
                HKEY_LOCAL_MACHINE,
                format!(
                    r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}"
                ),
            ),
        ];
        for (root, sub_key) in &paths {
            if let Some(raw) = read_registry_string(*root, sub_key, None) {
                let unquoted = raw.trim().trim_matches('"');
                let candidate = PathBuf::from(unquoted);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }

    fn probe_browser_kind_win(kind: BrowserKind) -> Option<DetectedBrowser> {
        let (exe_name, rel_paths): (&str, &[&str]) = match kind {
            BrowserKind::Chrome => ("chrome.exe", &[r"Google\Chrome\Application\chrome.exe"]),
            BrowserKind::Edge => ("msedge.exe", &[r"Microsoft\Edge\Application\msedge.exe"]),
            BrowserKind::Brave => (
                "brave.exe",
                &[r"BraveSoftware\Brave-Browser\Application\brave.exe"],
            ),
            BrowserKind::Chromium => (
                "chromium.exe",
                &[
                    r"Chromium\Application\chrome.exe",
                    r"Chromium\Application\chromium.exe",
                ],
            ),
            BrowserKind::DefaultFallback => return None,
        };

        if let Some(exe) = probe_app_paths(exe_name) {
            return Some(DetectedBrowser {
                kind,
                display_name: kind.display_name().to_string(),
                executable: exe,
                flatpak_app_id: None,
            });
        }

        for env_var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(env_var) {
                let base_path = PathBuf::from(base);
                for rel in rel_paths {
                    let candidate = base_path.join(rel);
                    if candidate.is_file() {
                        return Some(DetectedBrowser {
                            kind,
                            display_name: kind.display_name().to_string(),
                            executable: candidate,
                            flatpak_app_id: None,
                        });
                    }
                }
            }
        }

        if let Some(exe) = which::which(exe_name).ok().filter(|p| p.is_file()) {
            return Some(DetectedBrowser {
                kind,
                display_name: kind.display_name().to_string(),
                executable: exe,
                flatpak_app_id: None,
            });
        }

        None
    }

    pub(super) fn detect_chromium_browser_win(
        preferred: Option<BrowserKind>,
    ) -> Option<DetectedBrowser> {
        if preferred == Some(BrowserKind::DefaultFallback) {
            return None;
        }
        let os_default = detect_default_chromium_kind_win();
        for kind in browser_probe_order(preferred, os_default) {
            if let Some(found) = probe_browser_kind_win(kind) {
                return Some(found);
            }
        }
        None
    }

    fn open_default_browser_win() -> Result<(), String> {
        let op = encode_wide("open");
        let url = encode_wide(GEMINI_WEB_URL);
        // SAFETY: `op` and `url` are NUL-terminated UTF-16 strings (`ShellExecuteW` > 32 = ok).
        let rc = unsafe {
            ShellExecuteW(
                core::ptr::null_mut(),
                op.as_ptr(),
                url.as_ptr(),
                core::ptr::null(),
                core::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if rc > 32 {
            return Ok(());
        }

        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "start", "", GEMINI_WEB_URL])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        crate::apply_no_window_std(&mut cmd);
        cmd.spawn()
            .map(|_| ())
            .map_err(|err| format!("failed to open default browser: {err}"))
    }

    fn get_dpi_for_monitor_safe(hmon: *mut core::ffi::c_void) -> u32 {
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
            let module_name = encode_wide("shcore.dll");
            // SAFETY: NUL-terminated UTF-16 module name.
            let mut hmod = unsafe { GetModuleHandleW(module_name.as_ptr()) };
            if hmod.is_null() {
                // SAFETY: Loading `shcore.dll` (Win8.1+); kept loaded for process lifetime.
                hmod = unsafe { LoadLibraryW(module_name.as_ptr()) };
            }
            if hmod.is_null() {
                return None;
            }
            // SAFETY: `hmod` is valid and `c"GetDpiForMonitor"` is NUL-terminated ASCII.
            let sym = unsafe { GetProcAddress(hmod, c"GetDpiForMonitor".as_ptr()) };
            if sym.is_null() {
                None
            } else {
                // SAFETY: `GetDpiForMonitor` matches `GetDpiForMonitorFn`.
                Some(unsafe {
                    core::mem::transmute::<*const core::ffi::c_void, GetDpiForMonitorFn>(sym)
                })
            }
        });

        if let Some(get_dpi) = f {
            let mut dpi_x: u32 = 0;
            let mut dpi_y: u32 = 0;
            // SAFETY: `hmon` is valid and out-pointers are writable.
            let hr = unsafe { get_dpi(hmon, MDT_EFFECTIVE_DPI, &raw mut dpi_x, &raw mut dpi_y) };
            if hr == 0 && dpi_x > 0 {
                return dpi_x;
            }
        }
        96
    }

    fn query_monitor_work_area(
        dock_hwnd: Option<isize>,
    ) -> Option<(*mut core::ffi::c_void, RECT, f32)> {
        let hmon = match dock_hwnd {
            Some(raw) if raw != 0 => {
                // SAFETY: `MonitorFromWindow` safely handles any HWND and falls back to nearest.
                unsafe { MonitorFromWindow(raw as Hwnd, MONITOR_DEFAULTTONEAREST) }
            }
            _ => {
                // SAFETY: Primary monitor lookup via `MonitorFromPoint`.
                unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) }
            }
        };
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
        // SAFETY: `info.cb_size` matches `size_of::<MonitorInfo>()` and `hmon` is non-null.
        if unsafe { GetMonitorInfoW(hmon, &raw mut info) } == 0 {
            return None;
        }

        let mut work = info.rc_work;
        if work.right <= work.left || work.bottom <= work.top {
            return None;
        }

        // Preserve 2px auto-hide taskbar hover strip when `rc_work == rc_monitor`.
        if work.left == info.rc_monitor.left
            && work.top == info.rc_monitor.top
            && work.right == info.rc_monitor.right
            && work.bottom == info.rc_monitor.bottom
        {
            // SAFETY: `APPBARDATA` is a plain C struct safe to zero-initialize.
            let mut abd: APPBARDATA = unsafe { core::mem::zeroed() };
            abd.cbSize = core::mem::size_of::<APPBARDATA>() as u32;
            // SAFETY: `abd.cbSize` is initialized.
            let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &raw mut abd) };
            if (state & (ABS_AUTOHIDE as usize)) != 0 {
                // SAFETY: Querying taskbar edge position.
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

        let dpi = get_dpi_for_monitor_safe(hmon);
        let ppp = (dpi as f32 / 96.0_f32).clamp(0.5_f32, 8.0_f32);
        Some((hmon, work, ppp))
    }

    fn process_exe_basename(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        // SAFETY: `PROCESS_QUERY_LIMITED_INFORMATION` is read-only metadata access.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }

        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        // SAFETY: `handle` is open and `buf` holds `len` UTF-16 code units.
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &raw mut len) };
        // SAFETY: Always close process handle.
        unsafe {
            CloseHandle(handle);
        }
        if ok == 0 || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&full)
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_ascii_lowercase)
    }

    fn is_chromium_exe_basename(basename: &str) -> bool {
        CHROMIUM_EXES.contains(&basename)
    }

    fn display_name_for_exe(basename: &str) -> &'static str {
        match basename {
            "chrome.exe" => BrowserKind::Chrome.display_name(),
            "msedge.exe" => BrowserKind::Edge.display_name(),
            "brave.exe" => BrowserKind::Brave.display_name(),
            "chromium.exe" => BrowserKind::Chromium.display_name(),
            "vivaldi.exe" => "Vivaldi",
            _ => BrowserKind::DefaultFallback.display_name(),
        }
    }

    fn expected_exe_for_kind(kind: BrowserKind) -> Option<&'static str> {
        match kind {
            BrowserKind::Chrome => Some("chrome.exe"),
            BrowserKind::Edge => Some("msedge.exe"),
            BrowserKind::Brave => Some("brave.exe"),
            BrowserKind::Chromium => Some("chromium.exe"),
            BrowserKind::DefaultFallback => None,
        }
    }

    fn window_class_name(hwnd: Hwnd) -> Option<String> {
        let mut buf = [0u16; 128];
        // SAFETY: `buf` is valid writable UTF-16 storage.
        let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }

    fn window_title(hwnd: Hwnd) -> String {
        let mut buf = [0u16; 512];
        // SAFETY: `buf` is valid writable UTF-16 storage.
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len as usize])
    }

    #[derive(Debug, Clone)]
    struct ChromiumWindowInfo {
        hwnd: u64,
        exe_basename: String,
        title: String,
    }

    fn is_valid_cached_chromium_hwnd(handle: WebWindowHandle, current_pid: u32) -> Option<String> {
        if handle.0 == 0 {
            return None;
        }
        let hwnd = handle.0 as usize as Hwnd;
        // SAFETY: Win32 window inspection calls safely reject invalid HWNDs.
        unsafe {
            if IsWindow(hwnd) == 0 || IsWindowVisible(hwnd) == 0 {
                return None;
            }
            if !GetWindow(hwnd, GW_OWNER).is_null() {
                return None;
            }
        }
        let mut pid: u32 = 0;
        // SAFETY: `pid` is a valid stack out-parameter.
        unsafe {
            GetWindowThreadProcessId(hwnd, &raw mut pid);
        }
        if pid == 0 || pid == current_pid {
            return None;
        }
        if window_class_name(hwnd).as_deref() != Some("Chrome_WidgetWin_1") {
            return None;
        }
        process_exe_basename(pid).filter(|exe| is_chromium_exe_basename(exe))
    }

    fn enumerate_chromium_windows(current_pid: u32) -> Vec<ChromiumWindowInfo> {
        struct EnumCtx {
            current_pid: u32,
            results: Vec<ChromiumWindowInfo>,
        }

        unsafe extern "system" fn enum_proc(hwnd: Hwnd, lparam: isize) -> i32 {
            if hwnd.is_null() || lparam == 0 {
                return 1;
            }
            // SAFETY: `lparam` points to caller's stack-pinned `EnumCtx` during `EnumWindows`.
            let ctx = &mut *(lparam as *mut EnumCtx);
            if IsWindowVisible(hwnd) == 0 || !GetWindow(hwnd, GW_OWNER).is_null() {
                return 1;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &raw mut pid);
            if pid == 0 || pid == ctx.current_pid {
                return 1;
            }
            if window_class_name(hwnd).as_deref() != Some("Chrome_WidgetWin_1") {
                return 1;
            }
            if let Some(exe) = process_exe_basename(pid).filter(|e| is_chromium_exe_basename(e)) {
                let title = window_title(hwnd);
                ctx.results.push(ChromiumWindowInfo {
                    hwnd: hwnd as usize as u64,
                    exe_basename: exe,
                    title,
                });
            }
            1
        }

        let mut ctx = EnumCtx {
            current_pid,
            results: Vec::new(),
        };
        // SAFETY: `enum_proc` borrows `ctx` only for the synchronous duration of `EnumWindows`.
        unsafe {
            EnumWindows(Some(enum_proc), (&raw mut ctx) as isize);
        }
        ctx.results
    }

    fn query_dwm_frame_insets(hwnd: Hwnd, ppp: f32) -> (i32, i32, i32, i32) {
        let mut win_rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let mut ext_rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: Both `win_rect` and `ext_rect` are valid writable `RECT` values.
        let (got_win, dwm_hr) = unsafe {
            (
                GetWindowRect(hwnd, &raw mut win_rect) != 0,
                DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    (&raw mut ext_rect).cast::<core::ffi::c_void>(),
                    core::mem::size_of::<RECT>() as u32,
                ),
            )
        };
        if !got_win
            || dwm_hr != 0
            || ext_rect.right <= ext_rect.left
            || ext_rect.bottom <= ext_rect.top
        {
            return (0, 0, 0, 0);
        }

        let max_inset = (24.0_f32 * ppp.ceil()).round() as i32;
        let left = (ext_rect.left - win_rect.left).clamp(0, max_inset);
        let top = (ext_rect.top - win_rect.top).clamp(0, max_inset);
        let right = (win_rect.right - ext_rect.right).clamp(0, max_inset);
        let bottom = (win_rect.bottom - ext_rect.bottom).clamp(0, max_inset);
        (left, top, right, bottom)
    }

    pub(super) fn snap_paired_windows_win(
        dock_hwnd: Option<isize>,
        web_handle: WebWindowHandle,
        dock_w_pt: f32,
    ) -> SnapOutcome {
        if web_handle.0 == 0 {
            return SnapOutcome::FocusedOnly;
        }
        let web_hwnd = web_handle.0 as usize as Hwnd;
        // SAFETY: `IsWindow` safely validates arbitrary HWND values.
        if unsafe { IsWindow(web_hwnd) } == 0 {
            return SnapOutcome::FocusedOnly;
        }

        let Some((target_hmon, work, ppp)) = query_monitor_work_area(dock_hwnd) else {
            return SnapOutcome::FocusedOnly;
        };
        let split = compute_paired_split_rects(
            work.left,
            work.top,
            work.right,
            work.bottom,
            dock_w_pt,
            ppp,
        );
        let Some((web_rect, dock_rect)) = split else {
            return SnapOutcome::FocusedOnly;
        };

        // Restore minimized or maximized browser window before snapping.
        // SAFETY: `web_hwnd` was validated via `IsWindow`.
        unsafe {
            if IsIconic(web_hwnd) != 0 || IsZoomed(web_hwnd) != 0 {
                ShowWindow(web_hwnd, SW_RESTORE);
            }
        }

        // SAFETY: `web_hwnd` is valid; check whether this moves across monitors (mixed-DPI).
        let prev_hmon = unsafe { MonitorFromWindow(web_hwnd, MONITOR_DEFAULTTONEAREST) };

        let apply_web_rect = |insets: (i32, i32, i32, i32)| -> bool {
            let (il, it, ir, ib) = insets;
            // SAFETY: `web_hwnd` is validated and coordinates are integer physical pixels.
            unsafe {
                SetWindowPos(
                    web_hwnd,
                    core::ptr::null_mut(),
                    web_rect.x - il,
                    web_rect.y - it,
                    web_rect.w + il + ir,
                    web_rect.h + it + ib,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                ) != 0
            }
        };

        let insets1 = query_dwm_frame_insets(web_hwnd, ppp);
        let mut ok = apply_web_rect(insets1);

        // 2-pass mixed-DPI snap: after moving to a different monitor, re-read DWM frame insets
        // at the destination monitor's DPI and re-apply exact visible alignment.
        if ok && !core::ptr::eq(prev_hmon, target_hmon) {
            let insets2 = query_dwm_frame_insets(web_hwnd, ppp);
            if insets2 != insets1 {
                ok = apply_web_rect(insets2);
            }
        }

        if let Some(dh) = dock_hwnd.filter(|&h| h != 0) {
            let dock_ptr = dh as Hwnd;
            // SAFETY: `dock_ptr` is the caller's process window handle.
            unsafe {
                if IsIconic(dock_ptr) != 0 || IsZoomed(dock_ptr) != 0 {
                    ShowWindow(dock_ptr, SW_RESTORE);
                }
            }
            let _ = crate::window::set_window_outer_rect_px(
                dh,
                dock_rect.x,
                dock_rect.y,
                dock_rect.w,
                dock_rect.h,
            );
            // If `gemini-dock` is not topmost, raise it to `HWND_TOP` without activating so both
            // paired windows sit together above background apps while respecting Always-on-Top.
            // SAFETY: Reading extended window style of process-owned `dock_ptr`.
            let ex_style = unsafe { GetWindowLongW(dock_ptr, GWL_EXSTYLE) };
            if (ex_style & WS_EX_TOPMOST) == 0 {
                // SAFETY: `HWND_TOP` is null pointer (`0`); `SWP_NOACTIVATE` preserves focus.
                unsafe {
                    SetWindowPos(
                        dock_ptr,
                        core::ptr::null_mut(),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }

        if ok {
            SnapOutcome::Snapped
        } else {
            SnapOutcome::FocusedOnly
        }
    }

    pub(super) fn focus_web_window_win(handle: WebWindowHandle) -> bool {
        if handle.0 == 0 {
            return false;
        }
        let hwnd = handle.0 as usize as Hwnd;
        // SAFETY: `IsWindow` safely validates the handle.
        if unsafe { IsWindow(hwnd) } == 0 {
            return false;
        }

        // SAFETY: Restore minimized window and try direct `SetForegroundWindow` first.
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            if SetForegroundWindow(hwnd) != 0 {
                return true;
            }

            // Safe `AttachThreadInput` fallback when foreground lock belongs to another thread.
            let cur_tid = GetCurrentThreadId();
            let fg_hwnd = GetForegroundWindow();
            let fg_tid = if fg_hwnd.is_null() {
                0
            } else {
                GetWindowThreadProcessId(fg_hwnd, core::ptr::null_mut())
            };
            let target_tid = GetWindowThreadProcessId(hwnd, core::ptr::null_mut());

            let attached_fg =
                fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0;
            let attached_target = target_tid != 0
                && target_tid != cur_tid
                && target_tid != fg_tid
                && AttachThreadInput(cur_tid, target_tid, 1) != 0;

            BringWindowToTop(hwnd);
            let focused = SetForegroundWindow(hwnd) != 0 || GetForegroundWindow() == hwnd;

            if attached_target {
                AttachThreadInput(cur_tid, target_tid, 0);
            }
            if attached_fg {
                AttachThreadInput(cur_tid, fg_tid, 0);
            }
            focused
        }
    }

    pub(super) fn launch_or_focus_gemini_web_win(
        dock_hwnd: Option<isize>,
        dock_w_pt: f32,
        cached: Option<WebWindowHandle>,
        preferred: Option<BrowserKind>,
    ) -> Result<LaunchSnapResult, String> {
        if preferred == Some(BrowserKind::DefaultFallback) {
            open_default_browser_win()?;
            return Ok(LaunchSnapResult {
                handle: None,
                browser_name: BrowserKind::DefaultFallback.display_name().to_string(),
                snap_outcome: SnapOutcome::FallbackDefaultBrowser,
            });
        }

        // SAFETY: `GetCurrentProcessId` has no preconditions.
        let current_pid = unsafe { GetCurrentProcessId() };
        let preferred_exe = preferred.and_then(expected_exe_for_kind);

        // 1. Fast-path: reuse cached HWND if it is still a live, visible Chromium window.
        let cached_match = cached
            .and_then(|h| is_valid_cached_chromium_hwnd(h, current_pid).map(|exe| (h, exe)))
            .filter(|(_, exe)| preferred_exe.is_none_or(|want| want == exe));
        if let Some((handle, exe)) = cached_match {
            let outcome = snap_paired_windows_win(dock_hwnd, handle, dock_w_pt);
            let _ = focus_web_window_win(handle);
            return Ok(LaunchSnapResult {
                handle: Some(handle),
                browser_name: display_name_for_exe(&exe).to_string(),
                snap_outcome: outcome,
            });
        }

        // 2. Reuse an already-open Gemini `--app` window instead of spawning duplicates.
        let pre_windows = enumerate_chromium_windows(current_pid);
        if let Some(existing) = pre_windows
            .iter()
            .filter(|w| preferred_exe.is_none_or(|want| w.exe_basename == want))
            .max_by_key(|w| score_gemini_window_title(&w.title, false, false))
            .filter(|w| score_gemini_window_title(&w.title, false, false) >= 85)
        {
            let handle = WebWindowHandle(existing.hwnd);
            let outcome = snap_paired_windows_win(dock_hwnd, handle, dock_w_pt);
            let _ = focus_web_window_win(handle);
            return Ok(LaunchSnapResult {
                handle: Some(handle),
                browser_name: display_name_for_exe(&existing.exe_basename).to_string(),
                snap_outcome: outcome,
            });
        }

        // 3. Detect Chromium browser; fall back cleanly to OS default browser if none installed.
        let Some(browser) = detect_chromium_browser_win(preferred) else {
            open_default_browser_win()?;
            return Ok(LaunchSnapResult {
                handle: None,
                browser_name: BrowserKind::DefaultFallback.display_name().to_string(),
                snap_outcome: SnapOutcome::FallbackDefaultBrowser,
            });
        };

        // Compute pre-aligned logical DIP bounds for cold-start first paint.
        let initial_bounds_dip = query_monitor_work_area(dock_hwnd).and_then(|(_, work, ppp)| {
            let (web_rect, _) = compute_paired_split_rects(
                work.left,
                work.top,
                work.right,
                work.bottom,
                dock_w_pt,
                ppp,
            )?;
            let x_dip = (web_rect.x as f32 / ppp).round() as i32;
            let y_dip = (web_rect.y as f32 / ppp).round() as i32;
            let w_dip = (web_rect.w as f32 / ppp).round().max(320.0_f32) as i32;
            let h_dip = (web_rect.h as f32 / ppp).round().max(240.0_f32) as i32;
            Some((x_dip, y_dip, w_dip, h_dip))
        });

        let launched_exe = browser
            .executable
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_ascii_lowercase);

        launch_chromium_detached(&browser, initial_bounds_dip)?;

        // 4. Poll up to 3.5s (100ms step) for the new Gemini `--app` window to appear.
        let pre_set: HashSet<u64> = pre_windows.iter().map(|w| w.hwnd).collect();
        let deadline = Instant::now() + Duration::from_millis(3500);
        let mut tentative_match: Option<(u64, Instant)> = None;
        let mut discovered: Option<WebWindowHandle> = None;

        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
            let now_windows = enumerate_chromium_windows(current_pid);

            let best = now_windows
                .iter()
                .map(|w| {
                    let is_new = !pre_set.contains(&w.hwnd);
                    let base = score_gemini_window_title(&w.title, is_new, false);
                    let exe_bonus = if base > 0
                        && launched_exe
                            .as_deref()
                            .is_some_and(|want| want == w.exe_basename)
                    {
                        5
                    } else {
                        0
                    };
                    (w, base, base + exe_bonus)
                })
                .filter(|(_, base, _)| *base > 0)
                .max_by_key(|(_, _, total)| *total);

            if let Some((win_info, base_score, _)) = best {
                if base_score >= 85 {
                    discovered = Some(WebWindowHandle(win_info.hwnd));
                    break;
                }
                if base_score >= 40 {
                    match tentative_match {
                        Some((prev_hwnd, first_seen)) if prev_hwnd == win_info.hwnd => {
                            if first_seen.elapsed() >= Duration::from_millis(400) {
                                discovered = Some(WebWindowHandle(win_info.hwnd));
                                break;
                            }
                        }
                        _ => {
                            tentative_match = Some((win_info.hwnd, Instant::now()));
                        }
                    }
                }
            }
        }

        if discovered.is_none() {
            discovered = tentative_match.map(|(hwnd, _)| WebWindowHandle(hwnd));
        }

        if let Some(handle) = discovered {
            let outcome = snap_paired_windows_win(dock_hwnd, handle, dock_w_pt);
            let _ = focus_web_window_win(handle);
            Ok(LaunchSnapResult {
                handle: Some(handle),
                browser_name: browser.display_name,
                snap_outcome: outcome,
            })
        } else {
            Ok(LaunchSnapResult {
                handle: None,
                browser_name: browser.display_name,
                snap_outcome: SnapOutcome::FocusedOnly,
            })
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::collections::HashSet;
    use std::path::Path;
    use std::time::{Duration, Instant};

    fn parse_hex_xid(raw: &str) -> Option<u64> {
        let stripped = raw
            .strip_prefix("0x")
            .or_else(|| raw.strip_prefix("0X"))
            .unwrap_or(raw);
        u64::from_str_radix(stripped, 16).ok()
    }

    fn detect_default_chromium_kind_linux() -> Option<BrowserKind> {
        let xdg_out = Command::new("xdg-settings")
            .args(["get", "default-web-browser"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|out| out.status.success());
        if let Some(out) = xdg_out {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(kind) = parse_linux_desktop_browser(&text) {
                return Some(kind);
            }
        }

        let config_dir = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));

        let mimeapps_content =
            config_dir.and_then(|d| std::fs::read_to_string(d.join("mimeapps.list")).ok());
        if let Some(content) = mimeapps_content {
            for line in content.lines() {
                let trimmed = line.trim();
                let handler_val = trimmed
                    .strip_prefix("x-scheme-handler/https=")
                    .or_else(|| trimmed.strip_prefix("x-scheme-handler/http="));
                if let Some(val) = handler_val {
                    for entry in val.split(';') {
                        if let Some(kind) = parse_linux_desktop_browser(entry) {
                            return Some(kind);
                        }
                    }
                }
            }
        }

        None
    }

    fn flatpak_app_installed(app_id: &str) -> bool {
        let system_dir = Path::new("/var/lib/flatpak/app").join(app_id);
        if system_dir.is_dir() {
            return true;
        }
        let Some(home) = std::env::var_os("HOME") else {
            return false;
        };
        let mut user_dir = PathBuf::from(home);
        user_dir.push(".local/share/flatpak/app");
        user_dir.push(app_id);
        user_dir.is_dir()
    }

    fn probe_browser_kind_linux(kind: BrowserKind) -> Option<DetectedBrowser> {
        let (path_bins, snap_bins, flatpak_id): (&[&str], &[&str], &str) = match kind {
            BrowserKind::Chrome => (
                &["google-chrome-stable", "google-chrome"],
                &[],
                "com.google.Chrome",
            ),
            BrowserKind::Edge => (
                &["microsoft-edge-stable", "microsoft-edge"],
                &[],
                "com.microsoft.Edge",
            ),
            BrowserKind::Brave => (
                &["brave-browser", "brave-browser-stable"],
                &["/snap/bin/brave"],
                "com.brave.Browser",
            ),
            BrowserKind::Chromium => (
                &["chromium", "chromium-browser"],
                &["/snap/bin/chromium"],
                "org.chromium.Chromium",
            ),
            BrowserKind::DefaultFallback => return None,
        };

        for bin in path_bins {
            if let Some(exe) = which::which(bin).ok().filter(|p| p.is_file()) {
                return Some(DetectedBrowser {
                    kind,
                    display_name: kind.display_name().to_string(),
                    executable: exe,
                    flatpak_app_id: None,
                });
            }
        }

        for snap in snap_bins {
            let p = PathBuf::from(snap);
            if p.is_file() {
                return Some(DetectedBrowser {
                    kind,
                    display_name: kind.display_name().to_string(),
                    executable: p,
                    flatpak_app_id: None,
                });
            }
        }

        let flatpak_bin = flatpak_app_installed(flatpak_id)
            .then(|| which::which("flatpak").ok())
            .flatten();
        if let Some(exe) = flatpak_bin {
            return Some(DetectedBrowser {
                kind,
                display_name: kind.display_name().to_string(),
                executable: exe,
                flatpak_app_id: Some(flatpak_id.to_string()),
            });
        }

        None
    }

    pub(super) fn detect_chromium_browser_linux(
        preferred: Option<BrowserKind>,
    ) -> Option<DetectedBrowser> {
        if preferred == Some(BrowserKind::DefaultFallback) {
            return None;
        }
        let os_default = detect_default_chromium_kind_linux();
        for kind in browser_probe_order(preferred, os_default) {
            if let Some(found) = probe_browser_kind_linux(kind) {
                return Some(found);
            }
        }
        None
    }

    fn open_default_browser_linux() -> Result<(), String> {
        Command::new("xdg-open")
            .arg(GEMINI_WEB_URL)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("failed to launch xdg-open: {err}"))
    }

    fn query_x11_workarea() -> Option<(i32, i32, i32, i32)> {
        let out = Command::new("xprop")
            .args(["-root", "_NET_WORKAREA"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())?;
        let text = String::from_utf8_lossy(&out.stdout);
        parse_xprop_workarea(&text)
    }

    fn list_x11_gemini_windows() -> Vec<(u64, bool, String)> {
        let mut found = Vec::new();
        let wmctrl_out = Command::new("wmctrl")
            .arg("-lx")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success());
        if let Some(out) = wmctrl_out {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                let mut parts = line.split_whitespace();
                let Some(id_hex) = parts.next() else {
                    continue;
                };
                let Some(_desktop) = parts.next() else {
                    continue;
                };
                let Some(wm_class) = parts.next() else {
                    continue;
                };
                let Some(_host) = parts.next() else {
                    continue;
                };
                let title = parts.collect::<Vec<_>>().join(" ");
                if let Some(xid) = parse_hex_xid(id_hex) {
                    let wm_lower = wm_class.to_ascii_lowercase();
                    let class_match = wm_lower.contains("gemini.google.com");
                    if class_match || score_gemini_window_title(&title, false, false) >= 85 {
                        found.push((xid, class_match, title));
                    }
                }
            }
            return found;
        }

        let xdotool_out = Command::new("xdotool")
            .args(["search", "--classname", "gemini.google.com"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success());
        if let Some(out) = xdotool_out {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                if let Ok(xid) = line.trim().parse::<u64>() {
                    found.push((xid, true, String::new()));
                }
            }
        }

        found
    }

    fn x11_window_exists(handle: WebWindowHandle) -> bool {
        if handle.0 == 0 {
            return false;
        }
        let wmctrl_out = Command::new("wmctrl")
            .arg("-l")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success());
        if let Some(out) = wmctrl_out {
            let stdout = String::from_utf8_lossy(&out.stdout);
            return stdout
                .lines()
                .filter_map(|line| line.split_whitespace().next())
                .any(|id_hex| parse_hex_xid(id_hex) == Some(handle.0));
        }

        Command::new("xdotool")
            .args(["getwindowname", &handle.0.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    pub(super) fn focus_web_window_linux(handle: WebWindowHandle) -> bool {
        if handle.0 == 0 || crate::window::is_wayland_session() {
            return false;
        }
        let hex = format!("0x{:x}", handle.0);
        let wmctrl_ok = Command::new("wmctrl")
            .args(["-i", "-a", &hex])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if wmctrl_ok {
            return true;
        }

        Command::new("xdotool")
            .args(["windowactivate", &handle.0.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    pub(super) fn snap_paired_windows_linux(
        _dock_hwnd: Option<isize>,
        web_handle: WebWindowHandle,
        dock_w_pt: f32,
    ) -> SnapOutcome {
        if crate::window::is_wayland_session() {
            return SnapOutcome::WaylandManualHint;
        }
        if web_handle.0 == 0 {
            return SnapOutcome::FocusedOnly;
        }

        let Some((wx, wy, ww, wh)) = query_x11_workarea() else {
            let _ = focus_web_window_linux(web_handle);
            return SnapOutcome::FocusedOnly;
        };
        let split = compute_paired_split_rects(wx, wy, wx + ww, wy + wh, dock_w_pt, 1.0_f32);
        let Some((web_rect, _dock_rect)) = split else {
            return SnapOutcome::FocusedOnly;
        };

        let hex = format!("0x{:x}", web_handle.0);
        if which::which("wmctrl").is_ok() {
            let unmax = "remove,maximized_vert,maximized_horz";
            let _ = Command::new("wmctrl")
                .args(["-i", "-r", &hex, "-b", unmax])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let (x, y, w, h) = (web_rect.x, web_rect.y, web_rect.w, web_rect.h);
            let geom = format!("0,{x},{y},{w},{h}");
            let moved = Command::new("wmctrl")
                .args(["-i", "-r", &hex, "-e", &geom])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            let _ = focus_web_window_linux(web_handle);
            return if moved {
                SnapOutcome::Snapped
            } else {
                SnapOutcome::FocusedOnly
            };
        }

        if which::which("xdotool").is_ok() {
            let id_str = web_handle.0.to_string();
            let moved = Command::new("xdotool")
                .args([
                    "windowmove",
                    &id_str,
                    &web_rect.x.to_string(),
                    &web_rect.y.to_string(),
                    "windowsize",
                    &id_str,
                    &web_rect.w.to_string(),
                    &web_rect.h.to_string(),
                    "windowactivate",
                    &id_str,
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            return if moved {
                SnapOutcome::Snapped
            } else {
                SnapOutcome::FocusedOnly
            };
        }

        SnapOutcome::FocusedOnly
    }

    pub(super) fn launch_or_focus_gemini_web_linux(
        dock_hwnd: Option<isize>,
        dock_w_pt: f32,
        cached: Option<WebWindowHandle>,
        preferred: Option<BrowserKind>,
    ) -> Result<LaunchSnapResult, String> {
        if preferred == Some(BrowserKind::DefaultFallback) {
            open_default_browser_linux()?;
            return Ok(LaunchSnapResult {
                handle: None,
                browser_name: BrowserKind::DefaultFallback.display_name().to_string(),
                snap_outcome: SnapOutcome::FallbackDefaultBrowser,
            });
        }

        let on_wayland = crate::window::is_wayland_session();

        if !on_wayland {
            let fallback_name = || BrowserKind::Chrome.display_name().to_string();
            if let Some(handle) = cached.filter(|&h| x11_window_exists(h)) {
                let outcome = snap_paired_windows_linux(dock_hwnd, handle, dock_w_pt);
                let _ = focus_web_window_linux(handle);
                let browser_name = detect_chromium_browser_linux(preferred)
                    .map_or_else(fallback_name, |b| b.display_name);
                return Ok(LaunchSnapResult {
                    handle: Some(handle),
                    browser_name,
                    snap_outcome: outcome,
                });
            }

            let existing = list_x11_gemini_windows();
            if let Some(&(xid, _, _)) = existing.first() {
                let handle = WebWindowHandle(xid);
                let outcome = snap_paired_windows_linux(dock_hwnd, handle, dock_w_pt);
                let _ = focus_web_window_linux(handle);
                let browser_name = detect_chromium_browser_linux(preferred)
                    .map_or_else(fallback_name, |b| b.display_name);
                return Ok(LaunchSnapResult {
                    handle: Some(handle),
                    browser_name,
                    snap_outcome: outcome,
                });
            }
        }

        let Some(browser) = detect_chromium_browser_linux(preferred) else {
            open_default_browser_linux()?;
            return Ok(LaunchSnapResult {
                handle: None,
                browser_name: BrowserKind::DefaultFallback.display_name().to_string(),
                snap_outcome: SnapOutcome::FallbackDefaultBrowser,
            });
        };

        let initial_bounds_dip = if on_wayland {
            None
        } else {
            query_x11_workarea().and_then(|(wx, wy, ww, wh)| {
                let (web_rect, _) =
                    compute_paired_split_rects(wx, wy, wx + ww, wy + wh, dock_w_pt, 1.0_f32)?;
                Some((web_rect.x, web_rect.y, web_rect.w, web_rect.h))
            })
        };

        if on_wayland {
            launch_chromium_detached(&browser, initial_bounds_dip)?;
            return Ok(LaunchSnapResult {
                handle: None,
                browser_name: browser.display_name,
                snap_outcome: SnapOutcome::WaylandManualHint,
            });
        }

        let has_x11_tool = which::which("wmctrl").is_ok() || which::which("xdotool").is_ok();
        let pre_ids: HashSet<u64> = if has_x11_tool {
            list_x11_gemini_windows()
                .into_iter()
                .map(|(id, _, _)| id)
                .collect()
        } else {
            HashSet::new()
        };

        launch_chromium_detached(&browser, initial_bounds_dip)?;

        if !has_x11_tool {
            return Ok(LaunchSnapResult {
                handle: None,
                browser_name: browser.display_name,
                snap_outcome: SnapOutcome::FocusedOnly,
            });
        }

        let deadline = Instant::now() + Duration::from_millis(3500);
        let mut discovered: Option<WebWindowHandle> = None;
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
            let now = list_x11_gemini_windows();
            if let Some(&(xid, _, _)) = now.iter().find(|(id, _, _)| !pre_ids.contains(id)) {
                discovered = Some(WebWindowHandle(xid));
                break;
            }
            if let Some(&(xid, _, _)) = now.first() {
                discovered = Some(WebWindowHandle(xid));
                break;
            }
        }

        if let Some(handle) = discovered {
            let outcome = snap_paired_windows_linux(dock_hwnd, handle, dock_w_pt);
            let _ = focus_web_window_linux(handle);
            Ok(LaunchSnapResult {
                handle: Some(handle),
                browser_name: browser.display_name,
                snap_outcome: outcome,
            })
        } else {
            Ok(LaunchSnapResult {
                handle: None,
                browser_name: browser.display_name,
                snap_outcome: SnapOutcome::FocusedOnly,
            })
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;

    fn probe_browser_kind_macos(kind: BrowserKind) -> Option<DetectedBrowser> {
        let rel_path = match kind {
            BrowserKind::Chrome => "Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            BrowserKind::Edge => "Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            BrowserKind::Brave => "Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            BrowserKind::Chromium => "Applications/Chromium.app/Contents/MacOS/Chromium",
            BrowserKind::DefaultFallback => return None,
        };

        let sys_candidate = PathBuf::from("/").join(rel_path);
        if sys_candidate.is_file() {
            return Some(DetectedBrowser {
                kind,
                display_name: kind.display_name().to_string(),
                executable: sys_candidate,
                flatpak_app_id: None,
            });
        }

        let user_candidate = std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(rel_path))
            .filter(|p| p.is_file());
        if let Some(exe) = user_candidate {
            return Some(DetectedBrowser {
                kind,
                display_name: kind.display_name().to_string(),
                executable: exe,
                flatpak_app_id: None,
            });
        }

        None
    }

    pub(super) fn detect_chromium_browser_macos(
        preferred: Option<BrowserKind>,
    ) -> Option<DetectedBrowser> {
        if preferred == Some(BrowserKind::DefaultFallback) {
            return None;
        }
        for kind in browser_probe_order(preferred, None) {
            if let Some(found) = probe_browser_kind_macos(kind) {
                return Some(found);
            }
        }
        None
    }

    pub(super) fn launch_or_focus_gemini_web_macos(
        _dock_hwnd: Option<isize>,
        _dock_w_pt: f32,
        _cached: Option<WebWindowHandle>,
        preferred: Option<BrowserKind>,
    ) -> Result<LaunchSnapResult, String> {
        let Some(browser) = detect_chromium_browser_macos(preferred) else {
            Command::new("open")
                .arg(GEMINI_WEB_URL)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|err| format!("failed to launch default browser via open: {err}"))?;
            return Ok(LaunchSnapResult {
                handle: None,
                browser_name: BrowserKind::DefaultFallback.display_name().to_string(),
                snap_outcome: SnapOutcome::FallbackDefaultBrowser,
            });
        };

        launch_chromium_detached(&browser, None)?;
        Ok(LaunchSnapResult {
            handle: None,
            browser_name: browser.display_name,
            snap_outcome: SnapOutcome::FocusedOnly,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_paired_split_rects_flush_standard_hidpi_and_narrow() {
        // 1920x1040 @ 100% DPI with 420pt dock -> flush split at x = 1500.
        let (web, dock) =
            compute_paired_split_rects(0, 0, 1920, 1040, 420.0_f32, 1.0_f32).expect("valid split");
        assert_eq!((web.x, web.y, web.w, web.h), (0, 0, 1500, 1040));
        assert_eq!((dock.x, dock.y, dock.w, dock.h), (1500, 0, 420, 1040));
        assert_eq!(web.x + web.w, dock.x);
        assert_eq!(dock.x + dock.w, 1920);

        // 1920x1040 @ 150% DPI (1280pt >= 1100pt) with 400pt dock -> 600px dock, 1320px web.
        let (w2, d2) =
            compute_paired_split_rects(0, 0, 1920, 1040, 400.0_f32, 1.5_f32).expect("hidpi split");
        assert_eq!((w2.x, w2.y, w2.w, w2.h), (0, 0, 1320, 1040));
        assert_eq!((d2.x, d2.y, d2.w, d2.h), (1320, 0, 600, 1040));

        // Narrow 1024x720 @ 100% DPI (< 1100pt) requesting 460pt dock -> capped to 42% (430px).
        let (wn, dn) =
            compute_paired_split_rects(0, 0, 1024, 720, 460.0_f32, 1.0_f32).expect("narrow split");
        assert_eq!(dn.w, 430);
        assert_eq!(wn.w, 594);
        assert_eq!(wn.x + wn.w, dn.x);

        // Multi-monitor negative coordinates (left monitor: -1920..0).
        let (wl, dl) =
            compute_paired_split_rects(-1920, 40, 0, 1080, 400.0_f32, 1.0_f32).expect("neg split");
        assert_eq!((wl.x, wl.y, wl.w, wl.h), (-1920, 40, 1520, 1040));
        assert_eq!((dl.x, dl.y, dl.w, dl.h), (-400, 40, 400, 1040));

        // Degenerate zero-width work area returns None.
        assert!(compute_paired_split_rects(100, 0, 100, 1080, 400.0_f32, 1.0_f32).is_none());
    }

    #[test]
    fn score_gemini_window_title_ranks_app_mode_and_strips_edge_zwsp() {
        // Standalone --app window (no browser brand suffix) ranks highest.
        assert_eq!(score_gemini_window_title("Google Gemini", true, false), 100);
        assert_eq!(score_gemini_window_title("Google Gemini", false, false), 85);

        // Regular tabbed Chrome window must not hijack --app discovery unless fallback enabled.
        let chrome_tab = "Google Gemini - Google Chrome";
        assert_eq!(score_gemini_window_title(chrome_tab, false, false), 0);
        assert_eq!(score_gemini_window_title(chrome_tab, false, true), 20);

        // Microsoft Edge inserts U+200B zero-width space inside "Microsoft\u{200b} Edge".
        let edge_tab = "Google Gemini - Personal - Microsoft\u{200B} Edge";
        assert_eq!(score_gemini_window_title(edge_tab, false, false), 0);
        assert_eq!(score_gemini_window_title(edge_tab, true, false), 0);
        assert_eq!(score_gemini_window_title(edge_tab, false, true), 20);

        // Cold-load / login states on newly spawned --app windows score cleanly.
        assert_eq!(score_gemini_window_title("Untitled", true, false), 60);
        let url_title = "gemini.google.com";
        assert_eq!(score_gemini_window_title(url_title, true, false), 100);
        let ko_login = "\u{B85C}\u{ADF8}\u{C778} - Google \u{ACC4}\u{C815}";
        assert_eq!(score_gemini_window_title(ko_login, true, false), 60);

        // Pre-existing unrelated --app window never matches.
        assert_eq!(score_gemini_window_title("YouTube Music", false, false), 0);
    }

    #[test]
    fn score_gemini_window_title_never_hijacks_repo_or_profiled_browser_tabs() {
        // Genuine standalone --app windows still score 85 (existing) / 100 (new).
        assert_eq!(score_gemini_window_title("Google Gemini", false, false), 85);
        assert_eq!(score_gemini_window_title("Google Gemini", true, false), 100);
        assert_eq!(score_gemini_window_title("Gemini", false, false), 85);
        assert_eq!(score_gemini_window_title("Gemini", true, false), 100);

        // Repo / GitHub / profiled Chrome & Edge tabs must NEVER hijack --app discovery.
        let hijack_cases = [
            "nohalf-lab/gemini-dock - Chrome",
            "gemini-dock - Google Chrome (\u{AC1C}\u{C778})",
            "Google Gemini - \u{AC1C}\u{C778} - Microsoft Edge",
            "GitHub - nohalf-lab/gemini-dock",
            "Google Gemini - Google Chrome (\u{AC1C}\u{C778})",
            "Google Gemini - Chrome (\u{AC1C}\u{C778})",
        ];
        for title in hijack_cases {
            assert_eq!(
                score_gemini_window_title(title, false, false),
                0,
                "existing window should score 0: {title}"
            );
            assert_eq!(
                score_gemini_window_title(title, true, false),
                0,
                "new window should score 0: {title}"
            );
        }

        // Repo/GitHub titles must score 0 even when tabbed fallback is enabled.
        for blocked in [
            "nohalf-lab/gemini-dock - Chrome",
            "gemini-dock - Google Chrome (\u{AC1C}\u{C778})",
            "GitHub - nohalf-lab/gemini-dock",
        ] {
            assert_eq!(
                score_gemini_window_title(blocked, false, true),
                0,
                "blocked title should score 0 even with tabbed fallback: {blocked}"
            );
        }
    }

    #[test]
    fn browser_probe_order_respects_default() {
        // Default Chrome/Edge/Brave/Chromium when neither preference nor OS default is set.
        assert_eq!(
            browser_probe_order(None, None),
            vec![
                BrowserKind::Chrome,
                BrowserKind::Edge,
                BrowserKind::Brave,
                BrowserKind::Chromium,
            ]
        );

        // OS default Edge gets promoted to index 0 when user preference is Auto (None).
        assert_eq!(
            browser_probe_order(None, Some(BrowserKind::Edge)),
            vec![
                BrowserKind::Edge,
                BrowserKind::Chrome,
                BrowserKind::Brave,
                BrowserKind::Chromium,
            ]
        );

        // Explicit user preference takes precedence over OS default without duplicates.
        assert_eq!(
            browser_probe_order(Some(BrowserKind::Brave), Some(BrowserKind::Edge)),
            vec![
                BrowserKind::Brave,
                BrowserKind::Edge,
                BrowserKind::Chrome,
                BrowserKind::Chromium,
            ]
        );

        // DefaultFallback is ignored in Chromium probe list.
        let fallback = Some(BrowserKind::DefaultFallback);
        let chromium = Some(BrowserKind::Chromium);
        assert_eq!(
            browser_probe_order(fallback, chromium),
            vec![
                BrowserKind::Chromium,
                BrowserKind::Chrome,
                BrowserKind::Edge,
                BrowserKind::Brave,
            ]
        );
    }

    #[test]
    fn prog_id_desktop_and_xprop_parsers_work() {
        assert_eq!(parse_windows_prog_id("MSEdgeHTM"), Some(BrowserKind::Edge));
        assert_eq!(parse_windows_prog_id("FirefoxURL-308046B0AF4A39CB"), None);
        let chrome_id = parse_windows_prog_id("ChromeHTML");
        assert_eq!(chrome_id, Some(BrowserKind::Chrome));
        let brave_id = parse_windows_prog_id("BraveHTML.ABC123");
        assert_eq!(brave_id, Some(BrowserKind::Brave));
        let chromium_id = parse_windows_prog_id("ChromiumHTM.XYZ");
        assert_eq!(chromium_id, Some(BrowserKind::Chromium));

        let chrome_d = parse_linux_desktop_browser("google-chrome.desktop\n");
        assert_eq!(chrome_d, Some(BrowserKind::Chrome));
        let edge_d = parse_linux_desktop_browser("microsoft-edge.desktop");
        assert_eq!(edge_d, Some(BrowserKind::Edge));
        let brave_d = parse_linux_desktop_browser("com.brave.Browser.desktop");
        assert_eq!(brave_d, Some(BrowserKind::Brave));
        let chromium_d = parse_linux_desktop_browser("chromium_chromium.desktop");
        assert_eq!(chromium_d, Some(BrowserKind::Chromium));
        assert_eq!(parse_linux_desktop_browser("firefox.desktop"), None);

        let xprop = "_NET_WORKAREA(CARDINAL) = 0, 27, 1920, 1053, 0, 27, 1920, 1053\n";
        assert_eq!(parse_xprop_workarea(xprop), Some((0, 27, 1920, 1053)));
        assert_eq!(parse_xprop_workarea("_NET_WORKAREA: not found."), None);
    }
}
