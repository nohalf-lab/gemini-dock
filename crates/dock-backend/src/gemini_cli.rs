use crate::openai_compat::wait_for_cancel;
use crate::{
    exponential_backoff, BackendError, BackendFuture, BackendKind, ChatRequest, ContextManager,
    ModelBackend, StreamEvent, TokenBucketRateLimiter,
};
use dock_platform::apply_no_window_tokio;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

pub const GEMINI_CLI_INSTALL_CMD: &str = "npm install -g @google/gemini-cli";
const MAX_STDERR_BYTES: usize = 16 * 1024;

/// High-level authentication readiness status for `@google/gemini-cli` / Gemini API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeminiAuthStatus {
    /// Concrete credentials/configuration were found (API key, ADC, Vertex/GCA flag,
    /// active Google account, or non-empty `oauth_creds.json`).
    Configured,
    /// `settings.json` selects an OAuth / cloud-auth mode whose token may reside in the
    /// OS keychain/credential manager rather than on disk.
    PossiblyKeyring,
    /// No authentication configuration was detected.
    Missing,
}

/// Resolves the installed official `gemini` CLI path via `PATH` or standard locations.
pub fn resolved_gemini_path() -> Option<PathBuf> {
    GeminiCliBackend::default().resolve_binary().ok()
}

/// Checks whether official Gemini CLI authentication is configured (returns `true` for
/// `Configured` or `PossiblyKeyring`, and `false` for `Missing`).
pub fn has_configured_gemini_auth(app_api_key: Option<&str>) -> bool {
    !matches!(
        probe_gemini_auth_status(app_api_key),
        GeminiAuthStatus::Missing
    )
}

/// Probes local official Gemini CLI & environment authentication state without ever
/// extracting or exposing OAuth token secrets.
pub fn probe_gemini_auth_status(app_api_key: Option<&str>) -> GeminiAuthStatus {
    let env_api_key = std::env::var("GEMINI_API_KEY").ok();
    let env_google_api_key = std::env::var("GOOGLE_API_KEY").ok();
    let env_adc = std::env::var("GOOGLE_APPLICATION_CREDENTIALS").ok();
    let env_vertex = std::env::var("GOOGLE_GENAI_USE_VERTEXAI").ok();
    let env_gca = std::env::var("GOOGLE_GENAI_USE_GCA").ok();
    let home_dir = resolve_gemini_home_dir();
    probe_gemini_auth_status_from(
        app_api_key,
        env_api_key.as_deref(),
        env_google_api_key.as_deref(),
        env_adc.as_deref(),
        env_vertex.as_deref(),
        env_gca.as_deref(),
        home_dir.as_deref(),
    )
}

fn resolve_gemini_home_dir() -> Option<PathBuf> {
    if let Ok(cli_home) = std::env::var("GEMINI_CLI_HOME") {
        let trimmed = cli_home.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("HOME").map(PathBuf::from)
    }
}

fn is_truthy_env_flag(val: Option<&str>) -> bool {
    match val.map(str::trim) {
        Some(v) if !v.is_empty() => !matches!(
            v.to_ascii_lowercase().as_str(),
            "0" | "false" | "no" | "off"
        ),
        _ => false,
    }
}

fn has_non_empty(val: Option<&str>) -> bool {
    val.is_some_and(|s| !s.trim().is_empty())
}

/// Strips JSONC `//` line comments, `/* ... */` block comments, and trailing commas
/// outside of double-quoted JSON strings so `serde_json` can parse `settings.json`.
pub(crate) fn strip_jsonc_comments(input: &str) -> String {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut no_comments = String::with_capacity(len);
    let mut i = 0usize;
    let mut in_string = false;

    while i < len {
        let ch = bytes[i];
        if in_string {
            if ch == b'\\' && i + 1 < len {
                no_comments.push(ch as char);
                no_comments.push(bytes[i + 1] as char);
                i += 2;
                continue;
            }
            if ch == b'"' {
                in_string = false;
            }
            // Copy UTF-8 character safely.
            let rest = &input[i..];
            if let Some(c) = rest.chars().next() {
                no_comments.push(c);
                i += c.len_utf8();
            } else {
                i += 1;
            }
            continue;
        }

        if ch == b'"' {
            in_string = true;
            no_comments.push('"');
            i += 1;
            continue;
        }
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }

        let rest = &input[i..];
        if let Some(c) = rest.chars().next() {
            no_comments.push(c);
            i += c.len_utf8();
        } else {
            i += 1;
        }
    }

    // Remove trailing commas immediately preceding `}` or `]` outside strings.
    let mut out = String::with_capacity(no_comments.len());
    let chars: Vec<char> = no_comments.chars().collect();
    let mut idx = 0usize;
    let mut inside_str = false;
    while idx < chars.len() {
        let c = chars[idx];
        if inside_str {
            if c == '\\' && idx + 1 < chars.len() {
                out.push(c);
                out.push(chars[idx + 1]);
                idx += 2;
                continue;
            }
            if c == '"' {
                inside_str = false;
            }
            out.push(c);
            idx += 1;
            continue;
        }
        if c == '"' {
            inside_str = true;
            out.push(c);
            idx += 1;
            continue;
        }
        if c == ',' {
            let mut look = idx + 1;
            while look < chars.len() && chars[look].is_whitespace() {
                look += 1;
            }
            if look < chars.len() && matches!(chars[look], '}' | ']') {
                idx += 1;
                continue;
            }
        }
        out.push(c);
        idx += 1;
    }
    out
}

fn parse_jsonc(raw: &str) -> Option<serde_json::Value> {
    let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
        return Some(val);
    }
    let cleaned = strip_jsonc_comments(trimmed);
    serde_json::from_str::<serde_json::Value>(&cleaned).ok()
}

fn env_file_has_gemini_auth(path: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let stripped = trimmed
            .strip_prefix("export ")
            .unwrap_or(trimmed)
            .trim_start();
        let Some((k, v)) = stripped.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let mut val = v.trim();
        if (val.starts_with('"') && val.ends_with('"') && val.len() >= 2)
            || (val.starts_with('\'') && val.ends_with('\'') && val.len() >= 2)
        {
            val = &val[1..val.len() - 1];
        }
        let is_key = matches!(
            key,
            "GEMINI_API_KEY" | "GOOGLE_API_KEY" | "GOOGLE_APPLICATION_CREDENTIALS"
        );
        let is_flag = matches!(key, "GOOGLE_GENAI_USE_VERTEXAI" | "GOOGLE_GENAI_USE_GCA");
        if (is_key && !val.trim().is_empty()) || (is_flag && is_truthy_env_flag(Some(val))) {
            return true;
        }
    }
    false
}

fn extract_selected_auth_type(val: &serde_json::Value) -> Option<&str> {
    if let Some(sel) = val
        .get("security")
        .and_then(|s| s.get("auth"))
        .and_then(|a| a.get("selectedType"))
        .and_then(|v| v.as_str())
    {
        let trimmed = sel.trim();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    if let Some(sel) = val.get("selectedAuthType").and_then(|v| v.as_str()) {
        let trimmed = sel.trim();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    None
}

fn probe_gemini_auth_status_from(
    app_api_key: Option<&str>,
    env_api_key: Option<&str>,
    env_google_api_key: Option<&str>,
    env_adc: Option<&str>,
    env_vertex: Option<&str>,
    env_gca: Option<&str>,
    home_dir: Option<&Path>,
) -> GeminiAuthStatus {
    if has_non_empty(app_api_key)
        || has_non_empty(env_api_key)
        || has_non_empty(env_google_api_key)
        || has_non_empty(env_adc)
        || is_truthy_env_flag(env_vertex)
        || is_truthy_env_flag(env_gca)
    {
        return GeminiAuthStatus::Configured;
    }

    let Some(home) = home_dir else {
        return GeminiAuthStatus::Missing;
    };
    let gemini_dir = home.join(".gemini");

    // 1. Official `~/.gemini/.env`
    if env_file_has_gemini_auth(&gemini_dir.join(".env")) {
        return GeminiAuthStatus::Configured;
    }

    // 2. Official `~/.gemini/google_accounts.json` (`"active"` non-empty)
    if let Ok(raw) = std::fs::read_to_string(gemini_dir.join("google_accounts.json")) {
        if let Some(parsed) = parse_jsonc(&raw) {
            if parsed
                .get("active")
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.trim().is_empty())
            {
                return GeminiAuthStatus::Configured;
            }
        }
    }

    // 3. Official `~/.gemini/oauth_creds.json` (parsed non-empty JSON object; never exposes values)
    if let Ok(raw) = std::fs::read_to_string(gemini_dir.join("oauth_creds.json")) {
        if let Some(parsed) = parse_jsonc(&raw) {
            if parsed.as_object().is_some_and(|m| !m.is_empty()) {
                return GeminiAuthStatus::Configured;
            }
        }
    }

    // 4. Official `~/.gemini/settings.json` exact `security.auth.selectedType` / `selectedAuthType`
    if let Ok(raw) = std::fs::read_to_string(gemini_dir.join("settings.json")) {
        if let Some(parsed) = parse_jsonc(&raw) {
            if let Some(sel) = extract_selected_auth_type(&parsed) {
                match sel.to_ascii_lowercase().as_str() {
                    "gemini-api-key" => {
                        // Requires an actual API key (already checked above).
                        return GeminiAuthStatus::Missing;
                    }
                    "oauth-personal"
                    | "login-with-google"
                    | "vertex-ai"
                    | "compute-default-credentials"
                    | "cloud-shell" => {
                        return GeminiAuthStatus::PossiblyKeyring;
                    }
                    _ => {}
                }
            }
        }
    }

    GeminiAuthStatus::Missing
}

/// Parses a Node/NVM version directory name like `"v22.11.0"` into `(major, minor, patch)`
/// so versions sort numerically rather than lexicographically (`v22` > `v9` > `v8`).
pub(crate) fn parse_semver_tuple(name: &str) -> (u64, u64, u64) {
    let trimmed = name.trim().trim_start_matches(['v', 'V']);
    let mut parts = trimmed.split('.');
    let major = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let minor = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let patch = parts
        .next()
        .and_then(|s| {
            let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u64>().ok()
        })
        .unwrap_or(0);
    (major, minor, patch)
}

/// Collects child version subdirectories under `nvm_root` sorted newest semver first.
pub(crate) fn sorted_semver_subdirs(nvm_root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(nvm_root) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort_by(|a, b| {
        let ka = a
            .file_name()
            .and_then(|n| n.to_str())
            .map(parse_semver_tuple)
            .unwrap_or((0, 0, 0));
        let kb = b
            .file_name()
            .and_then(|n| n.to_str())
            .map(parse_semver_tuple)
            .unwrap_or((0, 0, 0));
        kb.cmp(&ka).then_with(|| b.cmp(a))
    });
    dirs
}

/// Finds the directory containing the `node` runtime binary across `PATH` and common
/// Windows/Linux/macOS version managers (`nodejs`, `nvm`, `volta`, `scoop`, `fnm`, `homebrew`).
pub fn find_node_bin_dir() -> Option<PathBuf> {
    if let Ok(found) = which::which("node") {
        if let Some(parent) = found.parent() {
            return Some(parent.to_path_buf());
        }
    }

    #[cfg(target_os = "windows")]
    {
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Ok(pf) = std::env::var("ProgramFiles") {
            if !pf.trim().is_empty() {
                dirs.push(PathBuf::from(pf).join("nodejs"));
            }
        }
        dirs.push(PathBuf::from(r"C:\Program Files\nodejs"));
        if let Ok(nvm_sym) = std::env::var("NVM_SYMLINK") {
            if !nvm_sym.trim().is_empty() {
                dirs.push(PathBuf::from(nvm_sym));
            }
        }
        if let Ok(volta_home) = std::env::var("VOLTA_HOME") {
            if !volta_home.trim().is_empty() {
                dirs.push(PathBuf::from(volta_home).join("bin"));
            }
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if !local.trim().is_empty() {
                dirs.push(PathBuf::from(&local).join("Volta").join("bin"));
            }
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            if !home.trim().is_empty() {
                let h = PathBuf::from(&home);
                dirs.push(h.join(".volta").join("bin"));
                dirs.push(h.join("scoop").join("shims"));
            }
        }
        if let Ok(fnm) = std::env::var("FNM_DIR") {
            if !fnm.trim().is_empty() {
                let f = PathBuf::from(fnm);
                dirs.push(f.join("aliases").join("default"));
                for ver in sorted_semver_subdirs(&f.join("node-versions")) {
                    dirs.push(ver.join("installation"));
                }
            }
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                let f = PathBuf::from(appdata).join("fnm");
                dirs.push(f.join("aliases").join("default"));
                for ver in sorted_semver_subdirs(&f.join("node-versions")) {
                    dirs.push(ver.join("installation"));
                }
            }
        }
        if let Ok(nvm_home) = std::env::var("NVM_HOME") {
            if !nvm_home.trim().is_empty() {
                for ver in sorted_semver_subdirs(Path::new(&nvm_home)) {
                    dirs.push(ver);
                }
            }
        }
        if let Ok(choco) = std::env::var("ChocolateyInstall") {
            if !choco.trim().is_empty() {
                dirs.push(PathBuf::from(choco).join("bin"));
            }
        }
        for dir in dirs {
            if dir.join("node.exe").is_file() {
                return Some(dir);
            }
        }
        None
    }

    #[cfg(not(target_os = "windows"))]
    {
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Ok(nvm_bin) = std::env::var("NVM_BIN") {
            if !nvm_bin.trim().is_empty() {
                dirs.push(PathBuf::from(nvm_bin));
            }
        }
        if let Ok(volta_home) = std::env::var("VOLTA_HOME") {
            if !volta_home.trim().is_empty() {
                dirs.push(PathBuf::from(volta_home).join("bin"));
            }
        }
        if let Ok(fnm_dir) = std::env::var("FNM_DIR") {
            if !fnm_dir.trim().is_empty() {
                let f = PathBuf::from(fnm_dir);
                dirs.push(f.join("aliases").join("default").join("bin"));
                for ver in sorted_semver_subdirs(&f.join("node-versions")) {
                    dirs.push(ver.join("installation").join("bin"));
                }
            }
        }
        if let Ok(nvm_dir) = std::env::var("NVM_DIR") {
            if !nvm_dir.trim().is_empty() {
                let nvm_root = PathBuf::from(nvm_dir).join("versions").join("node");
                for ver in sorted_semver_subdirs(&nvm_root) {
                    dirs.push(ver.join("bin"));
                }
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                let h = PathBuf::from(home);
                dirs.push(h.join(".volta").join("bin"));
                dirs.push(
                    h.join(".local")
                        .join("share")
                        .join("fnm")
                        .join("aliases")
                        .join("default")
                        .join("bin"),
                );
                dirs.push(h.join(".asdf").join("shims"));
                dirs.push(h.join(".local").join("share").join("mise").join("shims"));
                for ver in sorted_semver_subdirs(&h.join(".nvm").join("versions").join("node")) {
                    dirs.push(ver.join("bin"));
                }
            }
        }
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/home/linuxbrew/.linuxbrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/usr/bin"));

        for dir in dirs {
            if dir.join("node").is_file() {
                return Some(dir);
            }
        }
        None
    }
}

/// Strips Windows `\\?\` verbatim prefixes so `cmd.exe` / `.cmd` shims accept `.current_dir(...)`.
pub(crate) fn clean_cli_working_dir(path: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let raw = path.to_string_lossy();
        if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
            PathBuf::from(format!(r"\\{unc}"))
        } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            PathBuf::from(stripped)
        } else {
            path.to_path_buf()
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        path.to_path_buf()
    }
}

/// Prepends both `binary.parent()` and `find_node_bin_dir()` to the child's `PATH`.
pub(crate) fn prepend_binary_and_node_to_path(cmd: &mut Command, binary: &Path) {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(parent) = binary.parent() {
        if !parent.as_os_str().is_empty() {
            dirs.push(parent.to_path_buf());
        }
    }
    if let Some(node_dir) = find_node_bin_dir() {
        if !dirs.iter().any(|d| d == &node_dir) {
            dirs.push(node_dir);
        }
    }
    if dirs.is_empty() {
        return;
    }
    if let Some(existing) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&existing));
    }
    if let Ok(joined) = std::env::join_paths(dirs) {
        cmd.env("PATH", joined);
    }
}

/// Drains stderr completely to EOF while retaining only the first `max_bytes` in memory.
/// Prevents `SIGPIPE` / `ERROR_BROKEN_PIPE` from killing healthy CLI processes when
/// MCP servers or Node tools emit >16 KiB to stderr.
pub(crate) async fn drain_bounded_stderr<R: AsyncRead + Unpin>(
    mut reader: R,
    max_bytes: usize,
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let remaining = max_bytes.saturating_sub(out.len());
                if remaining > 0 {
                    let take = n.min(remaining);
                    out.extend_from_slice(&chunk[..take]);
                }
            }
        }
    }
    out
}

/// Terminates the spawned CLI child and (on Windows) its entire process tree so cancelling
/// a `.cmd` shim never leaks orphaned `node.exe` processes.
pub(crate) async fn kill_child_tree(child: &mut Child) {
    #[cfg(target_os = "windows")]
    {
        if let Some(pid) = child.id() {
            let mut tk = Command::new("taskkill");
            tk.args(["/T", "/F", "/PID", &pid.to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            apply_no_window_tokio(&mut tk);
            let _ = tk.status().await;
        }
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}

fn is_auth_cli_error(exit_code: Option<i32>, detail: &str) -> bool {
    if exit_code == Some(41) {
        return true;
    }
    let lower = detail.to_ascii_lowercase();
    lower.contains("please set an auth method")
        || lower.contains("api key not valid")
        || lower.contains("api_key_invalid")
        || lower.contains("unauthenticated")
}

fn is_individual_oauth_deprecated_error(detail: &str) -> bool {
    let lower = detail.to_ascii_lowercase();
    lower.contains("no longer supported for gemini code assist")
        || lower.contains("migrate to the antigravity")
}

fn is_non_retryable_cli_error(exit_code: Option<i32>, detail: &str) -> bool {
    if matches!(exit_code, Some(41) | Some(55))
        || is_auth_cli_error(exit_code, detail)
        || is_individual_oauth_deprecated_error(detail)
    {
        return true;
    }
    let lower = detail.to_ascii_lowercase();
    lower.contains("not running in a trusted directory")
        || lower.contains("permission_denied")
        || lower.contains("unknown argument")
        || lower.contains("unknown option")
        || lower.contains("model not found")
        || lower.contains("not_found")
        || lower.contains("404")
}

fn format_cli_failure(exit_code: Option<i32>, status_text: &str, detail: &str) -> String {
    let base = if detail.is_empty() {
        format!("gemini CLI exited with status {status_text}")
    } else {
        format!("gemini CLI exited with status {status_text}: {detail}")
    };
    if is_individual_oauth_deprecated_error(detail) {
        format!(
            "{base} (Google ended individual Google login for Gemini CLI. \
             Paste a free official GEMINI_API_KEY from Google AI Studio in Settings — no terminal needed — \
             or switch to Antigravity (agy) / Local AI.)"
        )
    } else if is_auth_cli_error(exit_code, detail) {
        format!("{base} (Sign in via Official CLI Login or set GEMINI_API_KEY in Settings)")
    } else {
        base
    }
}

/// Official `@google/gemini-cli` subprocess backend.
///
/// Uses only the user's installed official `gemini` CLI binary and its authenticated session.
/// Never extracts OAuth tokens or calls private/undocumented endpoints.
pub struct GeminiCliBackend {
    custom_path: Option<PathBuf>,
    rate_limiter: TokenBucketRateLimiter,
    max_retries: u32,
}

impl Default for GeminiCliBackend {
    fn default() -> Self {
        Self::new(None)
    }
}

impl GeminiCliBackend {
    pub fn new(custom_path: Option<PathBuf>) -> Self {
        Self {
            custom_path,
            rate_limiter: TokenBucketRateLimiter::new(5.0, 0.5),
            max_retries: 2,
        }
    }

    /// Locates the `gemini` CLI binary via user override, system `PATH`, or standard install dirs.
    pub fn resolve_binary(&self) -> Result<PathBuf, BackendError> {
        if let Some(ref custom) = self.custom_path {
            if custom.is_file() {
                return Ok(custom.clone());
            }
        }
        if let Ok(found) = which::which("gemini") {
            return Ok(found);
        }
        #[cfg(target_os = "windows")]
        {
            for candidate in Self::windows_fallback_candidates() {
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
        #[cfg(unix)]
        {
            for candidate in Self::unix_fallback_candidates() {
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
        Err(BackendError::GeminiCliNotFound {
            install_cmd: GEMINI_CLI_INSTALL_CMD.to_string(),
        })
    }

    #[cfg(unix)]
    fn unix_fallback_candidates() -> Vec<PathBuf> {
        let mut paths = Vec::new();
        for env_key in ["NVM_BIN", "PNPM_HOME"] {
            if let Ok(dir) = std::env::var(env_key) {
                if !dir.trim().is_empty() {
                    paths.push(PathBuf::from(dir).join("gemini"));
                }
            }
        }
        for env_key in ["VOLTA_HOME", "BUN_INSTALL"] {
            if let Ok(dir) = std::env::var(env_key) {
                if !dir.trim().is_empty() {
                    paths.push(PathBuf::from(dir).join("bin").join("gemini"));
                }
            }
        }
        if let Ok(fnm_dir) = std::env::var("FNM_DIR") {
            if !fnm_dir.trim().is_empty() {
                let f = PathBuf::from(fnm_dir);
                paths.push(f.join("aliases").join("default").join("bin").join("gemini"));
                for ver in sorted_semver_subdirs(&f.join("node-versions")) {
                    paths.push(ver.join("installation").join("bin").join("gemini"));
                }
            }
        }
        if let Ok(nvm_dir) = std::env::var("NVM_DIR") {
            if !nvm_dir.trim().is_empty() {
                let nvm_root = PathBuf::from(nvm_dir).join("versions").join("node");
                for ver in sorted_semver_subdirs(&nvm_root) {
                    paths.push(ver.join("bin").join("gemini"));
                }
            }
        }
        if let Ok(xdg_data) = std::env::var("XDG_DATA_HOME") {
            if !xdg_data.trim().is_empty() {
                let x = PathBuf::from(xdg_data);
                paths.push(x.join("pnpm").join("gemini"));
                paths.push(
                    x.join("fnm")
                        .join("aliases")
                        .join("default")
                        .join("bin")
                        .join("gemini"),
                );
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                let h = PathBuf::from(home);
                paths.push(h.join(".local").join("bin").join("gemini"));
                paths.push(h.join(".npm-global").join("bin").join("gemini"));
                paths.push(h.join(".volta").join("bin").join("gemini"));
                paths.push(h.join(".bun").join("bin").join("gemini"));
                paths.push(h.join(".yarn").join("bin").join("gemini"));
                paths.push(h.join(".local").join("share").join("pnpm").join("gemini"));
                paths.push(
                    h.join(".local")
                        .join("share")
                        .join("fnm")
                        .join("aliases")
                        .join("default")
                        .join("bin")
                        .join("gemini"),
                );
                paths.push(h.join(".asdf").join("shims").join("gemini"));
                paths.push(
                    h.join(".local")
                        .join("share")
                        .join("mise")
                        .join("shims")
                        .join("gemini"),
                );
                let nvm_root = h.join(".nvm").join("versions").join("node");
                for ver in sorted_semver_subdirs(&nvm_root) {
                    paths.push(ver.join("bin").join("gemini"));
                }
            }
        }
        paths.push(PathBuf::from("/opt/homebrew/bin/gemini"));
        paths.push(PathBuf::from("/home/linuxbrew/.linuxbrew/bin/gemini"));
        paths.push(PathBuf::from("/usr/local/bin/gemini"));
        paths.push(PathBuf::from("/usr/bin/gemini"));
        paths.push(PathBuf::from("/snap/bin/gemini"));
        paths
    }

    #[cfg(any(target_os = "windows", test))]
    #[allow(clippy::too_many_arguments)]
    fn windows_fallback_candidates_from(
        appdata: Option<&str>,
        localappdata: Option<&str>,
        userprofile: Option<&str>,
        nvm_symlink: Option<&str>,
        program_files: Option<&str>,
        volta_home: Option<&str>,
        bun_install: Option<&str>,
        fnm_dir: Option<&str>,
        choco_install: Option<&str>,
        pnpm_home: Option<&str>,
        npm_prefix: Option<&str>,
    ) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        let push_win_bin = |list: &mut Vec<PathBuf>, dir: PathBuf, exe_first: bool| {
            if exe_first {
                list.push(dir.join("gemini.exe"));
                list.push(dir.join("gemini.cmd"));
            } else {
                list.push(dir.join("gemini.cmd"));
                list.push(dir.join("gemini.exe"));
            }
        };

        if let Some(dir) = npm_prefix.filter(|s| !s.trim().is_empty()) {
            push_win_bin(&mut paths, PathBuf::from(dir), false);
        }
        if let Some(dir) = appdata.filter(|s| !s.trim().is_empty()) {
            let base = PathBuf::from(dir);
            push_win_bin(&mut paths, base.join("npm"), false);
            push_win_bin(
                &mut paths,
                base.join("fnm").join("aliases").join("default"),
                false,
            );
        }
        if let Some(dir) = pnpm_home.filter(|s| !s.trim().is_empty()) {
            push_win_bin(&mut paths, PathBuf::from(dir), false);
        }
        if let Some(dir) = localappdata.filter(|s| !s.trim().is_empty()) {
            let base = PathBuf::from(dir);
            push_win_bin(&mut paths, base.join("Volta").join("bin"), true);
            push_win_bin(&mut paths, base.join("npm"), false);
            push_win_bin(&mut paths, base.join("pnpm"), false);
            push_win_bin(&mut paths, base.join("Yarn").join("bin"), false);
        }
        if let Some(dir) = volta_home.filter(|s| !s.trim().is_empty()) {
            push_win_bin(&mut paths, PathBuf::from(dir).join("bin"), true);
        }
        if let Some(dir) = bun_install.filter(|s| !s.trim().is_empty()) {
            push_win_bin(&mut paths, PathBuf::from(dir).join("bin"), true);
        }
        if let Some(dir) = fnm_dir.filter(|s| !s.trim().is_empty()) {
            push_win_bin(
                &mut paths,
                PathBuf::from(dir).join("aliases").join("default"),
                false,
            );
        }
        if let Some(dir) = nvm_symlink.filter(|s| !s.trim().is_empty()) {
            push_win_bin(&mut paths, PathBuf::from(dir), false);
        }
        if let Some(dir) = program_files.filter(|s| !s.trim().is_empty()) {
            push_win_bin(&mut paths, PathBuf::from(dir).join("nodejs"), false);
        }
        if let Some(dir) = choco_install.filter(|s| !s.trim().is_empty()) {
            push_win_bin(&mut paths, PathBuf::from(dir).join("bin"), true);
        }
        if let Some(home) = userprofile.filter(|s| !s.trim().is_empty()) {
            let home_path = PathBuf::from(home);
            push_win_bin(&mut paths, home_path.join(".volta").join("bin"), true);
            push_win_bin(&mut paths, home_path.join(".bun").join("bin"), true);
            push_win_bin(&mut paths, home_path.join("scoop").join("shims"), true);
        }
        paths
    }

    #[cfg(target_os = "windows")]
    fn windows_fallback_candidates() -> Vec<PathBuf> {
        let appdata = std::env::var("APPDATA").ok();
        let localappdata = std::env::var("LOCALAPPDATA").ok();
        let userprofile = std::env::var("USERPROFILE").ok();
        let nvm_symlink = std::env::var("NVM_SYMLINK").ok();
        let program_files = std::env::var("ProgramFiles").ok();
        let volta_home = std::env::var("VOLTA_HOME").ok();
        let bun_install = std::env::var("BUN_INSTALL").ok();
        let fnm_dir = std::env::var("FNM_DIR").ok();
        let choco_install = std::env::var("ChocolateyInstall").ok();
        let pnpm_home = std::env::var("PNPM_HOME").ok();
        let npm_prefix = std::env::var("npm_config_prefix").ok();
        Self::windows_fallback_candidates_from(
            appdata.as_deref(),
            localappdata.as_deref(),
            userprofile.as_deref(),
            nvm_symlink.as_deref(),
            program_files.as_deref(),
            volta_home.as_deref(),
            bun_install.as_deref(),
            fnm_dir.as_deref(),
            choco_install.as_deref(),
            pnpm_home.as_deref(),
            npm_prefix.as_deref(),
        )
    }

    fn build_cli_args(request: &ChatRequest) -> Vec<String> {
        // Use empty `-p ""` and pipe the full UTF-8 prompt over stdin so Windows `.cmd` shims
        // never hit Rust's CVE-2024-24576 newline rejection or `cmd.exe`'s 8 KB argument cap.
        let mut args = vec!["-p".to_string(), String::new()];
        if let Some(ref model) = request.model {
            let trimmed = model.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("auto") {
                args.push("-m".to_string());
                args.push(trimmed.to_string());
            }
        }
        if request.auto_edit {
            args.push("--approval-mode".to_string());
            args.push("auto_edit".to_string());
        }
        args
    }

    fn summarize_stderr(raw_bytes: &[u8], api_key: Option<&str>) -> String {
        let mut text = String::from_utf8_lossy(raw_bytes).into_owned();
        if let Some(key) = api_key {
            if !key.is_empty() {
                text = text.replace(key, "[REDACTED]");
            }
        }
        let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if compact.chars().count() > 400 {
            let truncated: String = compact.chars().take(400).collect();
            format!("{truncated}...")
        } else {
            compact
        }
    }

    fn unreferenced_attachments(request: &ChatRequest) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for p in &request.attachments {
            let raw = p.display().to_string();
            let normalized = raw.replace('\\', "/");
            if !seen.insert(normalized.clone()) {
                continue;
            }
            let already_in_prompt = request.messages.iter().any(|m| {
                let has_norm = normalized != raw && m.content.contains(&normalized);
                m.content.contains(&raw) || has_norm
            });
            if !already_in_prompt {
                out.push(raw);
            }
        }
        out
    }

    fn sanitized_api_key(request: &ChatRequest) -> Option<&str> {
        let key = request.gemini_api_key.as_deref()?.trim();
        (!key.is_empty()).then_some(key)
    }

    fn format_prompt(request: &ChatRequest) -> String {
        let mut out = String::new();
        let unreferenced = Self::unreferenced_attachments(request);
        if !unreferenced.is_empty() {
            out.push_str("[ATTACHMENTS]\n");
            for p in unreferenced {
                out.push_str(&format!("- {p}\n"));
            }
            out.push('\n');
        }
        for msg in &request.messages {
            let role = match msg.role {
                crate::MessageRole::System => "SYSTEM",
                crate::MessageRole::User => "USER",
                crate::MessageRole::Assistant => "ASSISTANT",
                crate::MessageRole::Tool => "TOOL",
            };
            out.push_str(&format!("[{role}]\n{}\n\n", msg.content));
        }
        out
    }
}

impl ModelBackend for GeminiCliBackend {
    fn name(&self) -> &str {
        "Gemini CLI (@google/gemini-cli)"
    }

    fn kind(&self) -> BackendKind {
        BackendKind::GeminiCli
    }

    fn send_message(
        &self,
        mut request: ChatRequest,
        tx: mpsc::Sender<StreamEvent>,
        cancel: Arc<AtomicBool>,
    ) -> BackendFuture<'_> {
        Box::pin(async move {
            let binary = self.resolve_binary()?;

            if let Err(wait) = self.rate_limiter.try_acquire() {
                tokio::select! {
                    biased;
                    _ = wait_for_cancel(&cancel) => return Err(BackendError::Cancelled),
                    _ = tokio::time::sleep(wait) => {}
                }
            }

            let mut ctx_mgr = ContextManager::new(request.context_limit);
            if let Some(compacted) = ctx_mgr.compact_if_needed(&mut request.messages, 4) {
                let _ = tx
                    .send(StreamEvent::CompactionNotice {
                        before_tokens: compacted.before_tokens,
                        after_tokens: compacted.after_tokens,
                        summary: compacted.summary,
                    })
                    .await;
            }

            let prompt = Self::format_prompt(&request);
            let input_est = ContextManager::estimate_tokens(&prompt);

            let mut last_err: Option<String> = None;

            for attempt in 0..=self.max_retries {
                if cancel.load(Ordering::SeqCst) {
                    return Err(BackendError::Cancelled);
                }

                let mut cmd = Command::new(&binary);
                cmd.args(Self::build_cli_args(&request))
                    .env("GEMINI_CLI_TRUST_WORKSPACE", "true")
                    .env("GEMINI_CLI_NO_RELAUNCH", "true")
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());
                prepend_binary_and_node_to_path(&mut cmd, &binary);

                if let Some(ref cwd) = request.working_dir {
                    let clean_cwd = clean_cli_working_dir(cwd);
                    if clean_cwd.is_dir() {
                        cmd.current_dir(clean_cwd);
                    }
                }
                let api_key = Self::sanitized_api_key(&request).map(str::to_string);
                if let Some(ref key) = api_key {
                    cmd.env("GEMINI_API_KEY", key);
                }
                apply_no_window_tokio(&mut cmd);

                let mut child = match cmd.spawn() {
                    Ok(c) => c,
                    Err(e) => {
                        last_err = Some(e.to_string());
                        if attempt < self.max_retries {
                            let delay = exponential_backoff(attempt, 400, 4_000);
                            tokio::select! {
                                biased;
                                _ = wait_for_cancel(&cancel) => return Err(BackendError::Cancelled),
                                _ = tokio::time::sleep(delay) => {}
                            }
                            continue;
                        }
                        break;
                    }
                };

                let stdin_task = child.stdin.take().map(|mut stdin| {
                    let bytes = prompt.as_bytes().to_vec();
                    tokio::spawn(async move {
                        let _ = stdin.write_all(&bytes).await;
                        let _ = stdin.shutdown().await;
                    })
                });

                let stderr_task = child.stderr.take().map(|stderr| {
                    let cap = MAX_STDERR_BYTES;
                    tokio::spawn(drain_bounded_stderr(stderr, cap))
                });

                let stdout = child.stdout.take();
                let mut output_chars = 0usize;

                if let Some(out) = stdout {
                    let mut reader = BufReader::new(out);
                    let mut line_buf: Vec<u8> = Vec::new();
                    loop {
                        line_buf.clear();
                        if cancel.load(Ordering::SeqCst) {
                            kill_child_tree(&mut child).await;
                            if let Some(ref h) = stdin_task {
                                h.abort();
                            }
                            if let Some(ref h) = stderr_task {
                                h.abort();
                            }
                            return Err(BackendError::Cancelled);
                        }

                        let read_res = tokio::select! {
                            biased;
                            _ = wait_for_cancel(&cancel) => {
                                kill_child_tree(&mut child).await;
                                if let Some(ref h) = stdin_task {
                                    h.abort();
                                }
                                if let Some(ref h) = stderr_task {
                                    h.abort();
                                }
                                return Err(BackendError::Cancelled);
                            }
                            res = reader.read_until(b'\n', &mut line_buf) => res,
                        };

                        match read_res {
                            Ok(0) => break,
                            Ok(_) => {
                                while matches!(line_buf.last(), Some(b'\n' | b'\r')) {
                                    line_buf.pop();
                                }
                                let mut delta = String::from_utf8_lossy(&line_buf).into_owned();
                                delta.push('\n');
                                output_chars += delta.len();
                                if tx.send(StreamEvent::TextDelta(delta)).await.is_err() {
                                    kill_child_tree(&mut child).await;
                                    if let Some(ref h) = stdin_task {
                                        h.abort();
                                    }
                                    if let Some(ref h) = stderr_task {
                                        h.abort();
                                    }
                                    return Ok(());
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }

                if let Some(h) = stdin_task {
                    let _ = h.await;
                }
                let stderr_bytes = match stderr_task {
                    Some(h) => h.await.unwrap_or_default(),
                    None => Vec::new(),
                };

                let status = tokio::select! {
                    biased;
                    _ = wait_for_cancel(&cancel) => {
                        kill_child_tree(&mut child).await;
                        return Err(BackendError::Cancelled);
                    }
                    res = child.wait() => res.map_err(|e| {
                        BackendError::Process(format!("failed waiting for gemini CLI: {e}"))
                    })?,
                };

                if status.success() {
                    let output_est = (output_chars.div_ceil(4)).max(1) as u64;
                    let _ = tx
                        .send(StreamEvent::TokenUsage {
                            input_tokens: input_est,
                            output_tokens: output_est,
                            context_limit: request.context_limit,
                        })
                        .await;
                    let _ = tx.send(StreamEvent::Done).await;
                    return Ok(());
                } else {
                    let detail = Self::summarize_stderr(&stderr_bytes, api_key.as_deref());
                    let exit_code = status.code();
                    let status_text = status.to_string();
                    let msg = format_cli_failure(exit_code, &status_text, &detail);
                    last_err = Some(msg);
                    // Never retry after partial output was already streamed to the UI.
                    if output_chars > 0 || is_non_retryable_cli_error(exit_code, &detail) {
                        break;
                    }
                    if attempt < self.max_retries {
                        let delay = exponential_backoff(attempt, 500, 5_000);
                        tokio::select! {
                            biased;
                            _ = wait_for_cancel(&cancel) => return Err(BackendError::Cancelled),
                            _ = tokio::time::sleep(delay) => {}
                        }
                        continue;
                    }
                }
            }

            let msg = last_err.unwrap_or_else(|| "unknown gemini CLI failure".to_string());
            Err(BackendError::Process(msg))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChatMessage;

    #[test]
    fn format_prompt_skips_already_referenced_attachments() {
        let req = ChatRequest {
            messages: vec![ChatMessage::user(
                "[Attached: src/main.rs]\nExplain this file",
            )],
            model: None,
            working_dir: None,
            context_limit: 128_000,
            attachments: vec![PathBuf::from("src/main.rs"), PathBuf::from("Cargo.toml")],
            auto_edit: false,
            gemini_api_key: None,
        };
        let prompt = GeminiCliBackend::format_prompt(&req);
        assert!(prompt.contains("[ATTACHMENTS]\n- Cargo.toml\n"));
        assert_eq!(prompt.matches("src/main.rs").count(), 1);
    }

    #[test]
    fn format_prompt_omits_attachments_block_when_all_present() {
        let req = ChatRequest {
            messages: vec![ChatMessage::user(
                "[Attached: E:\\repo\\clip.png]\nLook at this screenshot",
            )],
            model: None,
            working_dir: None,
            context_limit: 128_000,
            attachments: vec![
                PathBuf::from("E:\\repo\\clip.png"),
                PathBuf::from("E:\\repo\\clip.png"),
            ],
            auto_edit: false,
            gemini_api_key: None,
        };
        let prompt = GeminiCliBackend::format_prompt(&req);
        assert!(!prompt.contains("[ATTACHMENTS]"));
        assert_eq!(prompt.matches("E:\\repo\\clip.png").count(), 1);
    }

    #[test]
    fn build_cli_args_includes_auto_edit_flag_only_when_opted_in() {
        let mut req = ChatRequest::new(vec![ChatMessage::user("hi")], 128_000);
        req.model = Some("gemini-2.5-pro".to_string());
        let safe_args = GeminiCliBackend::build_cli_args(&req);
        assert_eq!(safe_args[0], "-p");
        assert_eq!(safe_args[1], "");
        assert!(!safe_args.iter().any(|a| a == "--approval-mode"));

        req.auto_edit = true;
        let edit_args = GeminiCliBackend::build_cli_args(&req);
        let has_auto_edit = edit_args
            .windows(2)
            .any(|w| w[0] == "--approval-mode" && w[1] == "auto_edit");
        assert!(has_auto_edit);
    }

    #[test]
    fn windows_fallback_candidates_cover_volta_bun_yarn_fnm_choco_scoop_and_npm() {
        let paths = GeminiCliBackend::windows_fallback_candidates_from(
            Some("C:\\Users\\dev\\AppData\\Roaming"),
            Some("C:\\Users\\dev\\AppData\\Local"),
            Some("C:\\Users\\dev"),
            Some("C:\\Program Files\\nodejs"),
            Some("C:\\Program Files"),
            Some("C:\\Volta"),
            Some("C:\\Users\\dev\\.bun"),
            Some("C:\\Users\\dev\\fnm"),
            Some("C:\\ProgramData\\chocolatey"),
            Some("C:\\pnpm"),
            Some("C:\\custom-npm"),
        );
        let volta = Path::new("Volta").join("bin").join("gemini.exe");
        let bun = Path::new(".bun").join("bin").join("gemini.exe");
        let yarn = Path::new("Yarn").join("bin").join("gemini.cmd");
        let scoop = Path::new("scoop").join("shims").join("gemini.exe");
        assert!(paths.iter().any(|p| p.ends_with(&volta)));
        assert!(paths.iter().any(|p| p.ends_with(&bun)));
        assert!(paths.iter().any(|p| p.ends_with(&yarn)));
        assert!(paths.iter().any(|p| p.ends_with(&scoop)));
        assert!(paths.iter().all(|p| {
            let s = p.to_string_lossy();
            s.ends_with("gemini.cmd") || s.ends_with("gemini.exe")
        }));
    }

    #[test]
    fn semver_tuple_sorts_node_versions_numerically() {
        let mut versions = vec!["v8.17.0", "v22.11.0", "v9.11.2", "v20.18.1"];
        versions.sort_by_key(|a| std::cmp::Reverse(parse_semver_tuple(a)));
        assert_eq!(versions, vec!["v22.11.0", "v20.18.1", "v9.11.2", "v8.17.0"]);
    }

    #[test]
    fn summarize_stderr_redacts_api_key_and_preserves_quota_signal() {
        let raw = b"Error 429 RESOURCE_EXHAUSTED for key AIzaSecret123456\n";
        let summary = GeminiCliBackend::summarize_stderr(raw, Some("AIzaSecret123456"));
        assert!(summary.contains("429"));
        assert!(summary.contains("[REDACTED]"));
        assert!(!summary.contains("AIzaSecret123456"));
    }

    #[test]
    fn sanitized_api_key_trims_and_ignores_blank_values() {
        let mut req = ChatRequest::new(vec![ChatMessage::user("hi")], 128_000);
        assert_eq!(GeminiCliBackend::sanitized_api_key(&req), None);

        req.gemini_api_key = Some("   ".to_string());
        assert_eq!(GeminiCliBackend::sanitized_api_key(&req), None);

        req.gemini_api_key = Some("  AIzaTestKey123  ".to_string());
        let key = GeminiCliBackend::sanitized_api_key(&req);
        assert_eq!(key, Some("AIzaTestKey123"));
    }

    #[test]
    fn probe_gemini_auth_status_handles_env_jsonc_accounts_keyring_and_false_positives() {
        let pid = std::process::id();
        let tmp = std::env::temp_dir().join(format!("gemini_dock_auth_probe_{pid}"));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create temp dir");

        // Empty -> Missing
        assert_eq!(
            probe_gemini_auth_status_from(None, None, None, None, None, None, Some(&tmp)),
            GeminiAuthStatus::Missing
        );
        // "no" / "off" / "0" / "false" rejected
        assert_eq!(
            probe_gemini_auth_status_from(
                None,
                None,
                None,
                None,
                Some("no"),
                Some("off"),
                Some(&tmp)
            ),
            GeminiAuthStatus::Missing
        );
        // GOOGLE_API_KEY & GOOGLE_APPLICATION_CREDENTIALS -> Configured
        assert_eq!(
            probe_gemini_auth_status_from(
                None,
                None,
                Some("AIzaGoogle"),
                None,
                None,
                None,
                Some(&tmp)
            ),
            GeminiAuthStatus::Configured
        );
        assert_eq!(
            probe_gemini_auth_status_from(
                None,
                None,
                None,
                Some("/path/to/adc.json"),
                None,
                None,
                Some(&tmp)
            ),
            GeminiAuthStatus::Configured
        );

        let gemini_dir = tmp.join(".gemini");
        std::fs::create_dir_all(&gemini_dir).expect("create .gemini dir");

        // Empty "{}\n" oauth_creds.json MUST NOT be a false positive.
        std::fs::write(gemini_dir.join("oauth_creds.json"), "{}\n").expect("write empty creds");
        assert_eq!(
            probe_gemini_auth_status_from(None, None, None, None, None, None, Some(&tmp)),
            GeminiAuthStatus::Missing
        );

        // settings.json with selectedType = gemini-api-key WITHOUT actual key -> Missing!
        std::fs::write(
            gemini_dir.join("settings.json"),
            "// JSONC comment\n{\"security\":{\"auth\":{\"selectedType\":\"gemini-api-key\",}},}\n",
        )
        .expect("write settings");
        assert_eq!(
            probe_gemini_auth_status_from(None, None, None, None, None, None, Some(&tmp)),
            GeminiAuthStatus::Missing
        );

        // settings.json with oauth-personal & no oauth_creds/google_accounts -> PossiblyKeyring
        let oauth_jsonc = concat!(
            "// OAuth with OS keychain\n",
            "{\"security\":{\"auth\":{\"selectedType\":\"oauth-personal\"}}}\n",
        );
        std::fs::write(gemini_dir.join("settings.json"), oauth_jsonc)
            .expect("write oauth settings");
        assert_eq!(
            probe_gemini_auth_status_from(None, None, None, None, None, None, Some(&tmp)),
            GeminiAuthStatus::PossiblyKeyring
        );

        // google_accounts.json with non-empty "active" -> Configured
        std::fs::write(
            gemini_dir.join("google_accounts.json"),
            r#"{"active":"dev@example.com","old":[]}"#,
        )
        .expect("write accounts");
        assert_eq!(
            probe_gemini_auth_status_from(None, None, None, None, None, None, Some(&tmp)),
            GeminiAuthStatus::Configured
        );

        // Remove google_accounts & settings, test ~/.gemini/.env
        let _ = std::fs::remove_file(gemini_dir.join("google_accounts.json"));
        let _ = std::fs::remove_file(gemini_dir.join("settings.json"));
        std::fs::write(
            gemini_dir.join(".env"),
            "GEMINI_API_KEY=\"AIzaFromDotEnv\"\n",
        )
        .expect("write .env");
        assert_eq!(
            probe_gemini_auth_status_from(None, None, None, None, None, None, Some(&tmp)),
            GeminiAuthStatus::Configured
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn drain_bounded_stderr_reads_to_eof_while_capping_buffer() {
        let large = vec![b'x'; 64 * 1024];
        let mut cursor = std::io::Cursor::new(large);
        let retained = drain_bounded_stderr(&mut cursor, MAX_STDERR_BYTES).await;
        assert_eq!(retained.len(), MAX_STDERR_BYTES);
        assert_eq!(cursor.position(), 64 * 1024);
    }

    #[test]
    fn auth_and_version_skew_errors_skip_retries_and_add_hint() {
        assert!(is_non_retryable_cli_error(Some(41), ""));
        assert!(is_non_retryable_cli_error(Some(55), ""));
        assert!(is_non_retryable_cli_error(
            Some(1),
            "Please set an Auth method"
        ));
        assert!(is_non_retryable_cli_error(
            Some(1),
            "Unknown argument: approval-mode"
        ));
        assert!(is_non_retryable_cli_error(
            Some(1),
            "Model not found (404 NOT_FOUND)"
        ));
        assert!(!is_non_retryable_cli_error(
            Some(1),
            "429 RESOURCE_EXHAUSTED"
        ));

        let msg = format_cli_failure(Some(41), "exit code: 41", "Please set an Auth method");
        assert!(msg.contains("Official CLI Login"));
        assert!(msg.contains("GEMINI_API_KEY"));
    }

    #[test]
    fn individual_oauth_deprecation_skips_retries_and_provides_actionable_hint() {
        let gca_err = "Failed to sign in. Message: This client is no longer supported for Gemini Code Assist for individuals. To continue using Gemini, please migrate to the Antigravity suite of products: https://antigravity.google";
        assert!(is_non_retryable_cli_error(Some(1), gca_err));
        assert!(is_non_retryable_cli_error(
            Some(41),
            "Please migrate to the Antigravity suite"
        ));

        let formatted = format_cli_failure(Some(1), "exit code: 1", gca_err);
        assert!(formatted.contains("GEMINI_API_KEY"));
        assert!(formatted.contains("Google AI Studio"));
        assert!(formatted.contains("Antigravity"));
        assert!(formatted.contains("Local AI"));
    }
}
