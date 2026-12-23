use crate::gemini_cli::{
    clean_cli_working_dir, drain_bounded_stderr, kill_child_tree, prepend_binary_and_node_to_path,
};
use crate::openai_compat::wait_for_cancel;
use crate::{
    exponential_backoff, BackendError, BackendFuture, BackendKind, ChatRequest, ContextManager,
    ModelBackend, StreamEvent, TokenBucketRateLimiter,
};
use dock_platform::apply_no_window_tokio;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

#[cfg(unix)]
use crate::gemini_cli::sorted_semver_subdirs;

pub const ANTIGRAVITY_CLI_HINT: &str = "agy";
const MAX_STDERR_BYTES: usize = 16 * 1024;

fn is_non_retryable_agy_error(detail: &str) -> bool {
    let lower = detail.to_ascii_lowercase();
    lower.contains("unauthenticated")
        || lower.contains("not logged in")
        || lower.contains("unknown argument")
        || lower.contains("unknown option")
        || lower.contains("unknown flag")
        || lower.contains("invalid argument")
        || lower.contains("model not found")
        || lower.contains("not_found")
        || lower.contains("404")
        || lower.contains("permission_denied")
}

/// Resolves the installed official `agy` CLI path (checking `PATH` and standard locations).
pub fn resolved_agy_path() -> Option<PathBuf> {
    AntigravityCliBackend::default().resolve_binary().ok()
}

/// Official Antigravity CLI (`agy`) subprocess backend.
///
/// Invokes only the installed `agy` CLI binary without any token extraction or hooking.
pub struct AntigravityCliBackend {
    custom_path: Option<PathBuf>,
    rate_limiter: TokenBucketRateLimiter,
    max_retries: u32,
}

impl Default for AntigravityCliBackend {
    fn default() -> Self {
        Self::new(None)
    }
}

impl AntigravityCliBackend {
    pub fn new(custom_path: Option<PathBuf>) -> Self {
        Self {
            custom_path,
            rate_limiter: TokenBucketRateLimiter::new(5.0, 0.5),
            max_retries: 1,
        }
    }

    pub fn resolve_binary(&self) -> Result<PathBuf, BackendError> {
        if let Some(ref custom) = self.custom_path {
            if custom.is_file() {
                return Ok(custom.clone());
            }
        }
        if let Ok(found) = which::which("agy") {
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
        Err(BackendError::AntigravityCliNotFound)
    }

    #[cfg(unix)]
    fn unix_fallback_candidates() -> Vec<PathBuf> {
        let mut paths = Vec::new();
        for env_key in ["NVM_BIN", "PNPM_HOME"] {
            if let Ok(dir) = std::env::var(env_key) {
                if !dir.trim().is_empty() {
                    paths.push(PathBuf::from(dir).join("agy"));
                }
            }
        }
        for env_key in ["VOLTA_HOME", "BUN_INSTALL"] {
            if let Ok(dir) = std::env::var(env_key) {
                if !dir.trim().is_empty() {
                    paths.push(PathBuf::from(dir).join("bin").join("agy"));
                }
            }
        }
        if let Ok(fnm_dir) = std::env::var("FNM_DIR") {
            if !fnm_dir.trim().is_empty() {
                let f = PathBuf::from(fnm_dir);
                paths.push(f.join("aliases").join("default").join("bin").join("agy"));
            }
        }
        if let Ok(nvm_dir) = std::env::var("NVM_DIR") {
            if !nvm_dir.trim().is_empty() {
                let nvm_root = PathBuf::from(nvm_dir).join("versions").join("node");
                for ver in sorted_semver_subdirs(&nvm_root) {
                    paths.push(ver.join("bin").join("agy"));
                }
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                let h = PathBuf::from(home);
                paths.push(
                    h.join(".gemini")
                        .join("antigravity")
                        .join("bin")
                        .join("agy"),
                );
                paths.push(h.join(".local").join("bin").join("agy"));
                paths.push(h.join(".npm-global").join("bin").join("agy"));
                paths.push(h.join(".volta").join("bin").join("agy"));
                paths.push(h.join(".bun").join("bin").join("agy"));
                paths.push(h.join(".yarn").join("bin").join("agy"));
                let nvm_root = h.join(".nvm").join("versions").join("node");
                for ver in sorted_semver_subdirs(&nvm_root) {
                    paths.push(ver.join("bin").join("agy"));
                }
            }
        }
        paths.push(PathBuf::from("/opt/homebrew/bin/agy"));
        paths.push(PathBuf::from("/home/linuxbrew/.linuxbrew/bin/agy"));
        paths.push(PathBuf::from("/usr/local/bin/agy"));
        paths.push(PathBuf::from("/usr/bin/agy"));
        paths.push(PathBuf::from("/snap/bin/agy"));
        paths
    }

    #[cfg(any(target_os = "windows", test))]
    #[allow(clippy::too_many_arguments)]
    fn windows_fallback_candidates_from(
        localappdata: Option<&str>,
        appdata: Option<&str>,
        userprofile: Option<&str>,
        volta_home: Option<&str>,
        bun_install: Option<&str>,
        fnm_dir: Option<&str>,
        choco_install: Option<&str>,
        pnpm_home: Option<&str>,
    ) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        let push_win_bin = |list: &mut Vec<PathBuf>, dir: PathBuf, exe_first: bool| {
            if exe_first {
                list.push(dir.join("agy.exe"));
                list.push(dir.join("agy.cmd"));
            } else {
                list.push(dir.join("agy.cmd"));
                list.push(dir.join("agy.exe"));
            }
        };

        if let Some(dir) = localappdata.filter(|s| !s.trim().is_empty()) {
            let base = PathBuf::from(dir);
            push_win_bin(
                &mut paths,
                base.join("Programs").join("Antigravity").join("bin"),
                false,
            );
            push_win_bin(&mut paths, base.join("Volta").join("bin"), true);
            push_win_bin(&mut paths, base.join("Yarn").join("bin"), false);
            push_win_bin(&mut paths, base.join("pnpm"), false);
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
        if let Some(dir) = choco_install.filter(|s| !s.trim().is_empty()) {
            push_win_bin(&mut paths, PathBuf::from(dir).join("bin"), true);
        }
        if let Some(home) = userprofile.filter(|s| !s.trim().is_empty()) {
            let h = PathBuf::from(home);
            push_win_bin(
                &mut paths,
                h.join(".gemini").join("antigravity").join("bin"),
                true,
            );
            push_win_bin(&mut paths, h.join(".volta").join("bin"), true);
            push_win_bin(&mut paths, h.join(".bun").join("bin"), true);
            push_win_bin(&mut paths, h.join("scoop").join("shims"), true);
        }
        paths
    }

    #[cfg(target_os = "windows")]
    fn windows_fallback_candidates() -> Vec<PathBuf> {
        let localappdata = std::env::var("LOCALAPPDATA").ok();
        let appdata = std::env::var("APPDATA").ok();
        let userprofile = std::env::var("USERPROFILE").ok();
        let volta_home = std::env::var("VOLTA_HOME").ok();
        let bun_install = std::env::var("BUN_INSTALL").ok();
        let fnm_dir = std::env::var("FNM_DIR").ok();
        let choco_install = std::env::var("ChocolateyInstall").ok();
        let pnpm_home = std::env::var("PNPM_HOME").ok();
        Self::windows_fallback_candidates_from(
            localappdata.as_deref(),
            appdata.as_deref(),
            userprofile.as_deref(),
            volta_home.as_deref(),
            bun_install.as_deref(),
            fnm_dir.as_deref(),
            choco_install.as_deref(),
            pnpm_home.as_deref(),
        )
    }

    fn format_prompt(request: &ChatRequest) -> String {
        let mut out = String::new();
        if !request.attachments.is_empty() {
            out.push_str("[ATTACHMENTS]\n");
            for p in &request.attachments {
                out.push_str(&format!("- {}\n", p.display()));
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

impl ModelBackend for AntigravityCliBackend {
    fn name(&self) -> &str {
        "Antigravity CLI (agy)"
    }

    fn kind(&self) -> BackendKind {
        BackendKind::AntigravityCli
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
                cmd.args(["-p", ""])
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
                apply_no_window_tokio(&mut cmd);

                let mut child = match cmd.spawn() {
                    Ok(c) => c,
                    Err(e) => {
                        last_err = Some(e.to_string());
                        if attempt < self.max_retries {
                            let delay = exponential_backoff(attempt, 400, 3_000);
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
                        BackendError::Process(format!("failed waiting for agy CLI: {e}"))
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
                    let raw = String::from_utf8_lossy(&stderr_bytes);
                    let compact = raw.split_whitespace().collect::<Vec<_>>().join(" ");
                    let detail: String = compact.chars().take(400).collect();
                    let msg = if detail.is_empty() {
                        format!("agy CLI exited with status {status}")
                    } else {
                        format!("agy CLI exited with status {status}: {detail}")
                    };
                    last_err = Some(msg);
                    if output_chars > 0 || is_non_retryable_agy_error(&detail) {
                        break;
                    }
                    if attempt < self.max_retries {
                        let delay = exponential_backoff(attempt, 500, 3_000);
                        tokio::select! {
                            biased;
                            _ = wait_for_cancel(&cancel) => return Err(BackendError::Cancelled),
                            _ = tokio::time::sleep(delay) => {}
                        }
                        continue;
                    }
                }
            }

            let msg = last_err.unwrap_or_else(|| "unknown agy CLI failure".to_string());
            Err(BackendError::Process(msg))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_agy_fallback_candidates_cover_standard_locations() {
        let paths = AntigravityCliBackend::windows_fallback_candidates_from(
            Some("C:\\Users\\dev\\AppData\\Local"),
            Some("C:\\Users\\dev\\AppData\\Roaming"),
            Some("C:\\Users\\dev"),
            Some("C:\\Volta"),
            Some("C:\\Users\\dev\\.bun"),
            Some("C:\\Users\\dev\\fnm"),
            Some("C:\\ProgramData\\chocolatey"),
            Some("C:\\pnpm"),
        );
        assert!(paths[0].ends_with("agy.cmd"));
        assert!(paths[1].ends_with("agy.exe"));
        let volta = std::path::Path::new("Volta").join("bin").join("agy.exe");
        let agy_bin = std::path::Path::new("antigravity")
            .join("bin")
            .join("agy.exe");
        assert!(paths.iter().any(|p| p.ends_with(&volta)));
        assert!(paths.iter().any(|p| p.ends_with(&agy_bin)));
    }

    #[test]
    fn non_retryable_agy_errors_avoid_useless_retries() {
        assert!(is_non_retryable_agy_error("unknown option: -p"));
        assert!(is_non_retryable_agy_error("User not logged in"));
        assert!(is_non_retryable_agy_error("404 model not found"));
        assert!(!is_non_retryable_agy_error("temporary network reset"));
    }
}
