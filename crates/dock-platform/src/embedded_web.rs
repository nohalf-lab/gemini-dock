//! Native single-window embedded Gemini Web (`https://gemini.google.com/app`) engine.
//!
//! On Windows, embeds Microsoft Edge WebView2 via `wry` as a native child `HWND` with a
//! persistent profile directory (`%LOCALAPPDATA%\gemini-dock\webview`) so Google Sign-In
//! persists across restarts. On Linux and macOS, compiles cleanly with zero GTK/WebKitGTK
//! dependencies and reports [`EmbeddedGeminiWeb::is_supported`] as `false` so callers fall back
//! to the standalone Chromium `--app` bridge.

use std::path::PathBuf;

#[cfg(target_os = "windows")]
use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
#[cfg(target_os = "windows")]
use std::num::NonZeroIsize;

/// Default Gemini Web home URL loaded inside the embedded WebView.
pub const GEMINI_WEB_HOME_URL: &str = crate::web_bridge::GEMINI_WEB_URL;

/// Google authentication and Gemini domains allowed to open WebView popups (e.g. OAuth / 2FA /
/// Passkey flows) inside the same persistent WebView2 profile.
#[cfg(any(target_os = "windows", test))]
const ALLOWED_POPUP_HOSTS: &[&str] = &[
    "accounts.google.com",
    "accounts.google.co.kr",
    "gemini.google.com",
    "gds.google.com",
    "myaccount.google.com",
    "aistudio.google.com",
    "accounts.youtube.com",
    "consent.google.com",
    "ogs.google.com",
    "workspace.google.com",
    "apis.google.com",
    "content.googleapis.com",
    "oauth2.googleapis.com",
    "play.google.com",
    "google.com",
    "www.google.com",
    "google.co.kr",
    "www.google.co.kr",
];

/// Google-owned registrable domains whose subdomains may be opened as sign-in popups
/// (e.g. `ssl.gstatic.com`, `lh3.googleusercontent.com` on the account chooser).
/// Matching requires an exact domain or a dot boundary (`host == d || host.ends_with(".d")`),
/// so look-alikes such as `evil-google.com` or `accounts.google.com.evil.com` stay blocked.
#[cfg(any(target_os = "windows", test))]
const ALLOWED_POPUP_DOMAINS: &[&str] = &[
    "google.com",
    "google.co.kr",
    "gstatic.com",
    "googleusercontent.com",
];

/// Returns `true` when `url` uses `http://` or `https://` scheme.
#[cfg(any(target_os = "windows", test))]
fn is_http_or_https_url(url: &str) -> bool {
    let trimmed = url.trim();
    strip_http_scheme(trimmed).is_some()
}

/// Strips a case-insensitive `https://` or `http://` prefix from `url`.
#[cfg(any(target_os = "windows", test))]
fn strip_http_scheme(url: &str) -> Option<&str> {
    if url.len() >= 8 && url[..8].eq_ignore_ascii_case("https://") {
        Some(&url[8..])
    } else if url.len() >= 7 && url[..7].eq_ignore_ascii_case("http://") {
        Some(&url[7..])
    } else {
        None
    }
}

/// Strips a case-insensitive `https://` prefix from `url`; plain `http://` is rejected.
#[cfg(any(target_os = "windows", test))]
fn strip_https_scheme(url: &str) -> Option<&str> {
    if url.len() >= 8 && url[..8].eq_ignore_ascii_case("https://") {
        Some(&url[8..])
    } else {
        None
    }
}

/// Returns `true` if `url` is an allowlisted `https://` Google auth or Gemini URL.
/// Plain `http://` is never treated as allowlisted.
#[cfg(any(target_os = "windows", test))]
fn is_google_auth_or_gemini_url(url: &str) -> bool {
    let Some(rest) = strip_https_scheme(url.trim()) else {
        return false;
    };

    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = host_port
        .split(':')
        .next()
        .unwrap_or("")
        .trim_end_matches('.')
        .to_ascii_lowercase();

    if ALLOWED_POPUP_HOSTS.contains(&host.as_str()) {
        return true;
    }
    ALLOWED_POPUP_DOMAINS.iter().any(|domain| {
        host == *domain
            || host
                .strip_suffix(domain)
                .is_some_and(|prefix| prefix.ends_with('.'))
    })
}

/// Decides whether a same-window WebView2 navigation may stay inside the embedded WebView.
/// Only allowlisted `https://` Google auth / Gemini URLs pass (plus `about:blank` for blank
/// child frames); every other URL is blocked in place. Callers hand external `http(s)://`
/// URLs to the system browser instead of loading them inside the privileged WebView.
#[cfg(any(target_os = "windows", test))]
fn is_allowed_same_window_navigation(url: &str) -> bool {
    let trimmed = url.trim();
    is_google_auth_or_gemini_url(trimmed) || trimmed.eq_ignore_ascii_case("about:blank")
}

/// Builds a self-contained JavaScript IIFE that safely inserts `text` into Gemini's visible prompt
/// input box without auto-submitting (100% human-in-the-loop).
#[cfg(any(target_os = "windows", test))]
fn build_prompt_injection_js(text: &str) -> Result<String, String> {
    let serialized = serde_json::to_string(text)
        .map_err(|err| format!("failed to serialize prompt text: {err}"))?
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");

    Ok(format!(
        r#"(() => {{
  if (location.protocol !== 'https:' || location.hostname !== 'gemini.google.com') {{
    return;
  }}
  const text = {serialized};
  const selectors = [
    'div.ql-editor[contenteditable="true"]',
    'rich-textarea [contenteditable="true"]',
    '[role="textbox"][contenteditable="true"]',
    'textarea'
  ];
  const isVisible = (el) => {{
    if (!el) return false;
    const rect = el.getBoundingClientRect();
    const style = window.getComputedStyle(el);
    return (
      rect.width > 0 &&
      rect.height > 0 &&
      style.visibility !== 'hidden' &&
      style.display !== 'none'
    );
  }};
  let target = null;
  for (const sel of selectors) {{
    const nodes = document.querySelectorAll(sel);
    for (const node of nodes) {{
      if (isVisible(node)) {{
        target = node;
        break;
      }}
    }}
    if (target) break;
  }}
  if (!target) return;
  target.scrollIntoView({{ behavior: 'smooth', block: 'center' }});
  target.focus();
  if (target.tagName === 'TEXTAREA') {{
    const desc = Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, 'value');
    if (desc && desc.set) {{
      desc.set.call(target, text);
    }} else {{
      target.value = text;
    }}
    target.dispatchEvent(
      new InputEvent('input', {{ bubbles: true, inputType: 'insertText', data: text }})
    );
    return;
  }}
  const selection = window.getSelection();
  if (selection) {{
    const range = document.createRange();
    range.selectNodeContents(target);
    selection.removeAllRanges();
    selection.addRange(range);
  }}
  let inserted = false;
  try {{
    inserted = document.execCommand('insertText', false, text);
  }} catch (_err) {{
    inserted = false;
  }}
  if (!inserted) {{
    target.innerText = text;
    target.dispatchEvent(
      new InputEvent('input', {{ bubbles: true, inputType: 'insertText', data: text }})
    );
  }}
}})();"#
    ))
}

#[cfg(target_os = "windows")]
struct RawWin32Parent(NonZeroIsize);

#[cfg(target_os = "windows")]
impl HasWindowHandle for RawWin32Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = RawWindowHandle::Win32(Win32WindowHandle::new(self.0));
        // SAFETY: `self.0` is a valid non-zero parent `HWND` owned by the caller while
        // `WebViewBuilder::build_as_child` attaches the child WebView2 window.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

#[cfg(target_os = "windows")]
fn open_external_url(url: &str) {
    const SW_SHOWNORMAL: i32 = 1;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut core::ffi::c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    let mut op: Vec<u16> = "open".encode_utf16().collect();
    op.push(0);
    let mut target: Vec<u16> = url.encode_utf16().collect();
    target.push(0);

    // SAFETY: `op` and `target` are NUL-terminated UTF-16 buffers passed to `ShellExecuteW`.
    let rc = unsafe {
        ShellExecuteW(
            core::ptr::null_mut(),
            op.as_ptr(),
            target.as_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if rc <= 32 {
        tracing::warn!("ShellExecuteW failed ({rc}) for external URL: {url}");
    }
}

/// Embedded Gemini WebView controller (`wry` / Edge WebView2 on Windows; stub on other OSes).
#[cfg(target_os = "windows")]
pub struct EmbeddedGeminiWeb {
    // Field drop order is significant: `webview` MUST be dropped before `_web_context`.
    webview: wry::WebView,
    _web_context: wry::WebContext,
    last_bounds: (i32, i32, u32, u32),
    last_visible: bool,
}

/// Stub embedded Gemini WebView controller on non-Windows platforms.
#[cfg(not(target_os = "windows"))]
pub struct EmbeddedGeminiWeb {
    _private: (),
}

impl EmbeddedGeminiWeb {
    /// Returns `true` when native embedded WebView support is available (`true` on Windows).
    pub fn is_supported() -> bool {
        cfg!(target_os = "windows")
    }

    /// Returns the persistent WebView profile directory (`<data_local_dir>/gemini-dock/webview`).
    pub fn profile_dir() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("gemini-dock")
            .join("webview")
    }

    /// Creates a child embedded Gemini WebView inside `parent_hwnd` at physical pixel bounds
    /// `(x_px, y_px, w_px, h_px)`.
    pub fn create(
        parent_hwnd: isize,
        x_px: i32,
        y_px: i32,
        w_px: u32,
        h_px: u32,
        visible: bool,
    ) -> Result<Self, String> {
        #[cfg(target_os = "windows")]
        {
            let hwnd = NonZeroIsize::new(parent_hwnd)
                .ok_or_else(|| "invalid parent window handle (HWND is 0)".to_string())?;
            let parent = RawWin32Parent(hwnd);

            let profile = Self::profile_dir();
            let _ = std::fs::create_dir_all(&profile);
            let mut web_context = wry::WebContext::new(Some(profile));

            let safe_w = w_px.max(1);
            let safe_h = h_px.max(1);
            let bounds = wry::Rect {
                position: wry::dpi::PhysicalPosition::new(x_px, y_px).into(),
                size: wry::dpi::PhysicalSize::new(safe_w, safe_h).into(),
            };

            let webview = wry::WebViewBuilder::with_web_context(&mut web_context)
                .with_url(GEMINI_WEB_HOME_URL)
                .with_visible(visible)
                .with_clipboard(true)
                .with_bounds(bounds)
                .with_navigation_handler(|url| {
                    if is_allowed_same_window_navigation(&url) {
                        return true;
                    }
                    if is_http_or_https_url(&url) {
                        open_external_url(&url);
                    }
                    false
                })
                .with_new_window_req_handler(|url| {
                    if is_google_auth_or_gemini_url(&url) {
                        return true;
                    }
                    if is_http_or_https_url(&url) {
                        open_external_url(&url);
                    }
                    false
                })
                .build_as_child(&parent)
                .map_err(|err| format!("failed to initialize embedded WebView2: {err}"))?;

            Ok(Self {
                webview,
                _web_context: web_context,
                last_bounds: (x_px, y_px, safe_w, safe_h),
                last_visible: visible,
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (parent_hwnd, x_px, y_px, w_px, h_px, visible);
            Err("embedded Gemini WebView is only supported on Windows".to_string())
        }
    }

    /// Updates the child WebView position and size in physical pixels (no-op if unchanged).
    pub fn set_bounds_px(&mut self, x_px: i32, y_px: i32, w_px: u32, h_px: u32) {
        #[cfg(target_os = "windows")]
        {
            let next = (x_px, y_px, w_px.max(1), h_px.max(1));
            if self.last_bounds == next {
                return;
            }
            let bounds = wry::Rect {
                position: wry::dpi::PhysicalPosition::new(next.0, next.1).into(),
                size: wry::dpi::PhysicalSize::new(next.2, next.3).into(),
            };
            if let Err(err) = self.webview.set_bounds(bounds) {
                tracing::debug!("failed to update embedded WebView bounds: {err}");
            } else {
                self.last_bounds = next;
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (x_px, y_px, w_px, h_px);
        }
    }

    /// Shows or hides the child WebView (no-op if visibility is unchanged).
    pub fn set_visible(&mut self, visible: bool) {
        #[cfg(target_os = "windows")]
        {
            if self.last_visible == visible {
                return;
            }
            if let Err(err) = self.webview.set_visible(visible) {
                tracing::debug!("failed to update embedded WebView visibility: {err}");
            } else {
                self.last_visible = visible;
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = visible;
        }
    }

    /// Navigates the embedded WebView to `url`.
    pub fn navigate(&self, url: &str) {
        #[cfg(target_os = "windows")]
        {
            if let Err(err) = self.webview.load_url(url) {
                tracing::debug!("failed to navigate embedded WebView to {url}: {err}");
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = url;
        }
    }

    /// Reloads the current page inside the embedded WebView.
    pub fn reload(&self) {
        #[cfg(target_os = "windows")]
        {
            if let Err(err) = self.webview.reload() {
                tracing::debug!("failed to reload embedded WebView: {err}");
            }
        }
    }

    /// Navigates the embedded WebView back to `https://gemini.google.com/app`.
    pub fn go_home(&self) {
        self.navigate(GEMINI_WEB_HOME_URL);
    }

    /// Moves keyboard focus into the embedded WebView.
    pub fn focus(&self) {
        #[cfg(target_os = "windows")]
        {
            if let Err(err) = self.webview.focus() {
                tracing::debug!("failed to focus embedded WebView: {err}");
            }
        }
    }

    /// Injects `text` directly into Gemini's active prompt input box without submitting.
    pub fn inject_prompt(&self, text: &str) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            let js = build_prompt_injection_js(text)?;
            self.webview
                .evaluate_script(&js)
                .map_err(|err| format!("failed to inject prompt into embedded Gemini Web: {err}"))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = text;
            Err("embedded Gemini WebView is only supported on Windows".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_prompt_injection_js_escapes_special_chars() {
        let mut prompt = String::from("Line 1 \"quoted\" 'single' `backtick` ${expr}\n");
        prompt.push_str("Line 2 \\path\\to\\file\r\n");
        prompt.push_str("\u{D55C}\u{AE00} \u{2028}\u{2029} </script>");
        let js = build_prompt_injection_js(&prompt).expect("prompt serialization should succeed");

        assert!(js.starts_with("(() => {"));
        assert!(
            js.contains(
                "if (location.protocol !== 'https:' || location.hostname !== 'gemini.google.com')"
            ),
            "prompt injection must be gated on the https://gemini.google.com origin"
        );
        assert!(js.contains("div.ql-editor[contenteditable=\"true\"]"));
        assert!(js.contains("rich-textarea [contenteditable=\"true\"]"));
        assert!(js.contains("[role=\"textbox\"][contenteditable=\"true\"]"));
        assert!(js.contains("document.execCommand('insertText', false, text)"));
        assert!(js.contains("new InputEvent('input'"));
        assert!(!js.contains('\u{2028}'));
        assert!(!js.contains('\u{2029}'));
        assert!(js.contains("\\u2028"));
        assert!(js.contains("\\u2029"));
        assert!(js.contains("\\\"quoted\\\""));
        assert!(js.contains("\\\\path\\\\to\\\\file"));
        assert!(js.contains("\\nLine 2"));
        assert!(!js.contains(".click("));
    }

    #[test]
    fn is_google_auth_or_gemini_url_allows_google_and_blocks_external() {
        let allowed = [
            "https://accounts.google.com/o/oauth2/v2/auth?client_id=123",
            "https://gemini.google.com/app",
            "https://gds.google.com/web/chip",
            "https://myaccount.google.com/security",
            "https://aistudio.google.com/app/prompts",
            "https://accounts.youtube.com/accounts/CheckConnection",
            "https://consent.google.com/m",
            "https://ogs.google.com/widget/app",
            "https://workspace.google.com/",
            "HTTPS://ACCOUNTS.GOOGLE.COM/ServiceLogin",
            "https://accounts.google.co.kr/ServiceLogin?continue=https://gemini.google.com/app",
            "https://apis.google.com/js/api.js",
            "https://ssl.gstatic.com/accounts/ui/avatar.png",
            "https://lh3.googleusercontent.com/a/default-user",
            "https://play.google.com/log",
        ];
        for url in allowed {
            assert!(
                is_google_auth_or_gemini_url(url),
                "expected allowlisted Google/Gemini URL: {url}"
            );
        }

        let blocked = [
            "https://github.com/nohalf-lab/gemini-dock",
            "https://example.com/docs",
            "https://accounts.google.com.evil.com/phish",
            "https://accounts.google.com@evil.com/phish",
            "https://evil-google.com/phish",
            "https://notgoogle.com/phish",
            "https://gstatic.com.evil.com/x",
            "http://accounts.google.com/o/oauth2/v2/auth",
            "http://gemini.google.com/app",
            "http://accounts.google.co.kr/ServiceLogin",
            "http://ssl.gstatic.com/accounts/ui/avatar.png",
            "javascript:alert(1)",
            "about:blank",
            "",
        ];
        for url in blocked {
            assert!(
                !is_google_auth_or_gemini_url(url),
                "expected blocked external/unsafe URL: {url}"
            );
        }

        assert!(is_http_or_https_url(
            "https://github.com/nohalf-lab/gemini-dock"
        ));
        assert!(is_http_or_https_url("http://localhost:8080"));
        assert!(!is_http_or_https_url("javascript:void(0)"));
        assert!(!is_http_or_https_url("about:blank"));
    }

    #[test]
    fn same_window_navigation_allows_only_https_google_and_blank() {
        assert!(is_allowed_same_window_navigation(
            "https://gemini.google.com/app"
        ));
        assert!(is_allowed_same_window_navigation(
            "https://accounts.google.com/o/oauth2/v2/auth"
        ));
        assert!(is_allowed_same_window_navigation("about:blank"));

        for blocked in [
            "http://gemini.google.com/app",
            "http://accounts.google.com/ServiceLogin",
            "https://github.com/nohalf-lab/gemini-dock",
            "https://accounts.google.com.evil.com/phish",
            "https://example.com/",
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "data:text/html,<h1>x</h1>",
            "about:srcdoc",
            "",
        ] {
            assert!(
                !is_allowed_same_window_navigation(blocked),
                "expected blocked same-window navigation: {blocked}"
            );
        }
    }
}
