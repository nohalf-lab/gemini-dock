//! OS abstraction layer for `gemini-dock`.
//!
//! Provides cross-platform process sandboxing (Windows Job Objects / Linux process groups + rlimits),
//! `CREATE_NO_WINDOW` focus-steal prevention, fullscreen auto-yield detection, customizable global
//! hotkeys, right-edge sidebar docking, and lightweight resource metrics without WMI.

pub mod embedded_web;
pub mod sandbox;
pub mod web_bridge;
pub mod window;

use std::path::Path;
use thiserror::Error;

pub use embedded_web::EmbeddedGeminiWeb;
pub use sandbox::{
    apply_no_window_std, apply_no_window_tokio, ChildHandle, GuardedOutput, NativeSandbox,
    CREATE_NO_WINDOW_FLAG, DEFAULT_SANDBOX_MAX_MEM_MB,
};
pub use web_bridge::{
    detect_chromium_browser, focus_web_window, launch_or_focus_gemini_web, snap_paired_windows,
    BrowserKind, DetectedBrowser, LaunchSnapResult, SnapOutcome, WebWindowHandle,
};
pub use window::{
    acquire_single_instance, apply_win11_window_chrome, apply_win11_window_chrome_ex,
    install_and_apply_win_chrome, is_other_app_fullscreen, is_wayland_session,
    open_in_file_manager, parse_hotkey_spec, pick_file_dialog_checked, pick_folder_dialog,
    pick_folder_dialog_checked, primary_monitor_work_area_pt, right_dock_rect,
    right_dock_rect_for_monitor, set_window_outer_rect_px, spawn_hotkey_listener,
    try_recv_hotkey_event, GlobalHotKeyEvent, GlobalHotkeyHandle, HotKeyState, HotkeyListener,
    NativeWindowOps, SidebarRect, SingleInstanceGuard, SingleInstanceOutcome, SystemMetrics,
    WinChromeStatus, DEFAULT_SIDEBAR_WIDTH,
};

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("failed to spawn guarded process: {0}")]
    SpawnFailed(String),
    #[error("failed to configure OS sandbox limits: {0}")]
    SandboxSetupFailed(String),
    #[error("process timed out after {0} ms")]
    TimedOut(u64),
    #[error("process terminated by user or signal")]
    Terminated,
    #[error("hotkey registration failed: {0}")]
    HotkeyFailed(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Cross-platform guarded subprocess execution with memory/CPU bounds and 1ms tree termination.
pub trait PlatformSandbox: Send + Sync {
    /// Spawn a command inside an OS-level process guard.
    fn spawn_guarded(
        &self,
        cmd: &str,
        cwd: &Path,
        max_mem_mb: u64,
        timeout_ms: u64,
    ) -> Result<ChildHandle, PlatformError>;
}

/// Cross-platform sidebar docking, always-on-top control, and lightweight resource telemetry.
pub trait SidebarWindowOps: Send + Sync {
    /// Compute the right-edge sidebar rectangle using the monitor work area.
    fn compute_sidebar_rect(&self, width_px: f32, docked: bool) -> SidebarRect;

    /// Apply native window positioning / always-on-top mode when an OS handle is available.
    fn apply_window_mode(&self, hwnd_raw: Option<isize>, rect: SidebarRect, always_on_top: bool);

    /// Read lightweight process RAM / CPU and optional GPU utilization without WMI.
    fn sample_metrics(&self) -> SystemMetrics;
}
