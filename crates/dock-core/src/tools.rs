use crate::security::{CommandDecision, SecurityError, SecurityGuard};
use chrono::{DateTime, Utc};
use dock_platform::{NativeSandbox, PlatformError, PlatformSandbox};
use ignore::WalkBuilder;
use similar::TextDiff;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use thiserror::Error;
use uuid::Uuid;

const MAX_READ_BYTES: usize = 512 * 1024;
const MAX_SHELL_OUTPUT_BYTES: usize = 64 * 1024;

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("security violation: {0}")]
    Security(#[from] SecurityError),
    #[error("platform error: {0}")]
    Platform(#[from] PlatformError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("binary or unsupported file: {0}")]
    BinaryFile(String),
    #[error("patch target text not found in {0}")]
    PatchTargetNotFound(String),
    #[error("no checkpoint available to undo")]
    NoCheckpoint,
}

#[derive(Debug, Clone)]
pub struct Checkpoint {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub label: String,
    pub snapshots: HashMap<PathBuf, Option<Vec<u8>>>,
}

#[derive(Debug, Clone)]
pub struct PatchResult {
    pub path: PathBuf,
    pub unified_diff: String,
    pub checkpoint_id: String,
}

#[derive(Debug, Clone)]
pub enum ToolOutput {
    Text(String),
    Patch(PatchResult),
    PendingApproval { command: String, reason: String },
}

/// Registry implementing the 5 workspace tools:
/// 1. `read_file`
/// 2. `write_patch` (with `similar` Unified Diff preview)
/// 3. `list_dir` / `grep_search` (`.gitignore`-aware)
/// 4. `run_shell` (`PlatformSandbox` + `SecurityGuard`)
/// 5. `git_checkpoint` (automatic pre-edit snapshot + 1-click Undo)
pub struct ToolRegistry {
    guard: SecurityGuard,
    sandbox: Box<dyn PlatformSandbox>,
    checkpoints: Mutex<Vec<Checkpoint>>,
    tainted: Mutex<bool>,
}

impl ToolRegistry {
    pub fn new(workspace_root: &Path) -> Result<Self, ToolError> {
        Ok(Self {
            guard: SecurityGuard::new(workspace_root)?,
            sandbox: Box::new(NativeSandbox::new()),
            checkpoints: Mutex::new(Vec::new()),
            tainted: Mutex::new(false),
        })
    }

    /// Constructs a `ToolRegistry` using a pre-configured `SecurityGuard` (e.g. with extra
    /// multi-drive `allowed_roots`).
    pub fn with_guard(workspace_root: PathBuf, guard: SecurityGuard) -> Self {
        let _ = workspace_root;
        Self {
            guard,
            sandbox: Box::new(NativeSandbox::new()),
            checkpoints: Mutex::new(Vec::new()),
            tainted: Mutex::new(false),
        }
    }

    pub fn set_guard(&mut self, guard: SecurityGuard) {
        self.guard = guard;
    }

    pub fn guard(&self) -> &SecurityGuard {
        &self.guard
    }

    pub fn is_tainted(&self) -> bool {
        *self.tainted.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn clear_taint(&self) {
        *self.tainted.lock().unwrap_or_else(|p| p.into_inner()) = false;
    }

    fn mark_tainted(&self) {
        *self.tainted.lock().unwrap_or_else(|p| p.into_inner()) = true;
    }

    /// Tool 1: Bounded `read_file` with binary detection and `<untrusted_data>` wrapping.
    pub fn read_file(
        &self,
        raw_path: &str,
        offset_line: usize,
        max_lines: usize,
    ) -> Result<ToolOutput, ToolError> {
        let path = self.guard.validate_path(raw_path)?;
        let bytes = std::fs::read(&path)?;
        if bytes.len() > MAX_READ_BYTES {
            return Err(ToolError::BinaryFile(format!(
                "file exceeds {} KB safety limit",
                MAX_READ_BYTES / 1024
            )));
        }
        if bytes.iter().take(4096).any(|&b| b == 0) {
            return Err(ToolError::BinaryFile(raw_path.to_string()));
        }

        let content = String::from_utf8_lossy(&bytes);
        let limit = max_lines.clamp(1, 500);
        let slice: String = content
            .lines()
            .skip(offset_line)
            .take(limit)
            .enumerate()
            .map(|(idx, line)| format!("{:>4} | {line}", offset_line + idx + 1))
            .collect::<Vec<_>>()
            .join("\n");

        self.mark_tainted();
        Ok(ToolOutput::Text(SecurityGuard::wrap_untrusted(
            raw_path, &slice,
        )))
    }

    /// Tool 5: Creates a pre-edit checkpoint snapshot (and optional `git stash create` marker).
    pub fn create_checkpoint(
        &self,
        label: &str,
        target_paths: &[PathBuf],
    ) -> Result<String, ToolError> {
        let mut snapshots = HashMap::new();
        for p in target_paths {
            let previous = if p.exists() {
                Some(std::fs::read(p)?)
            } else {
                None
            };
            snapshots.insert(p.clone(), previous);
        }

        // Best-effort git stash object creation when inside a git worktree (non-destructive).
        let ws_root = self.guard.display_workspace_root();
        if ws_root.join(".git").exists() {
            let mut cmd = std::process::Command::new("git");
            cmd.args(["stash", "create", label]).current_dir(&ws_root);
            dock_platform::apply_no_window_std(&mut cmd);
            let _ = cmd.output();
        }

        let id = Uuid::new_v4().to_string();
        let cp = Checkpoint {
            id: id.clone(),
            created_at: Utc::now(),
            label: label.to_string(),
            snapshots,
        };
        let mut guard = self.checkpoints.lock().unwrap_or_else(|p| p.into_inner());
        guard.push(cp);
        Ok(id)
    }

    /// Restores the most recent checkpoint snapshot (1-click UI Undo).
    pub fn undo_last_checkpoint(&self) -> Result<String, ToolError> {
        let cp = {
            let mut guard = self.checkpoints.lock().unwrap_or_else(|p| p.into_inner());
            guard.pop().ok_or(ToolError::NoCheckpoint)?
        };

        for (path, previous) in cp.snapshots {
            match previous {
                Some(bytes) => {
                    if let Some(parent) = path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::write(&path, bytes)?;
                }
                None => {
                    if path.exists() {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }
        }
        Ok(format!("Restored checkpoint '{}' ({})", cp.label, cp.id))
    }

    /// Tool 2: `write_patch` supporting full overwrite or exact string replacement + Unified Diff.
    pub fn write_patch(
        &self,
        raw_path: &str,
        old_str: Option<&str>,
        new_content: &str,
    ) -> Result<ToolOutput, ToolError> {
        let path = self.guard.validate_path(raw_path)?;
        let before = if path.exists() {
            std::fs::read_to_string(&path)?
        } else {
            String::new()
        };

        let after = match old_str {
            Some(target) if !target.is_empty() => {
                if !before.contains(target) {
                    return Err(ToolError::PatchTargetNotFound(raw_path.to_string()));
                }
                before.replacen(target, new_content, 1)
            }
            _ => new_content.to_string(),
        };

        let checkpoint_id = self.create_checkpoint(
            &format!("write_patch:{raw_path}"),
            std::slice::from_ref(&path),
        )?;

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, &after)?;

        let diff = TextDiff::from_lines(&before, &after)
            .unified_diff()
            .header(&format!("a/{raw_path}"), &format!("b/{raw_path}"))
            .to_string();

        Ok(ToolOutput::Patch(PatchResult {
            path,
            unified_diff: diff,
            checkpoint_id,
        }))
    }

    /// Tool 3a: `.gitignore`-aware directory listing with result cap.
    pub fn list_dir(&self, raw_path: &str, max_entries: usize) -> Result<ToolOutput, ToolError> {
        let dir = self.guard.validate_path(raw_path)?;
        let ws_root = self.guard.display_workspace_root();
        let cap = max_entries.clamp(1, 300);
        let mut entries = Vec::new();

        for result in WalkBuilder::new(&dir).max_depth(Some(3)).build() {
            if entries.len() >= cap {
                entries.push(format!("... (capped at {cap} entries)"));
                break;
            }
            if let Ok(entry) = result {
                let rel = entry
                    .path()
                    .strip_prefix(&ws_root)
                    .or_else(|_| entry.path().strip_prefix(self.guard.workspace_root()))
                    .unwrap_or(entry.path());
                if rel.as_os_str().is_empty() {
                    continue;
                }
                let kind = if entry.file_type().is_some_and(|ft| ft.is_dir()) {
                    "[DIR]"
                } else {
                    "[FILE]"
                };
                entries.push(format!("{kind} {}", rel.display()));
            }
        }

        Ok(ToolOutput::Text(entries.join("\n")))
    }

    /// Tool 3b: `.gitignore`-aware text search with result cap.
    pub fn grep_search(&self, pattern: &str, max_matches: usize) -> Result<ToolOutput, ToolError> {
        let cap = max_matches.clamp(1, 200);
        let needle = pattern.to_lowercase();
        let ws_root = self.guard.display_workspace_root();
        let mut matches = Vec::new();

        for result in WalkBuilder::new(&ws_root).build() {
            if matches.len() >= cap {
                matches.push(format!("... (capped at {cap} matches)"));
                break;
            }
            let Ok(entry) = result else { continue };
            if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                continue;
            }
            let Ok(bytes) = std::fs::read(entry.path()) else {
                continue;
            };
            if bytes.len() > MAX_READ_BYTES || bytes.iter().take(1024).any(|&b| b == 0) {
                continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            let rel = entry
                .path()
                .strip_prefix(&ws_root)
                .or_else(|_| entry.path().strip_prefix(self.guard.workspace_root()))
                .unwrap_or(entry.path());
            for (idx, line) in text.lines().enumerate() {
                if line.to_lowercase().contains(&needle) {
                    matches.push(format!("{}:{}: {}", rel.display(), idx + 1, line.trim()));
                    if matches.len() >= cap {
                        break;
                    }
                }
            }
        }

        self.mark_tainted();
        Ok(ToolOutput::Text(SecurityGuard::wrap_untrusted(
            &format!("grep:{pattern}"),
            &matches.join("\n"),
        )))
    }

    /// Tool 4: `run_shell` guarded by `SecurityGuard` and `PlatformSandbox`.
    pub fn run_shell(
        &self,
        cmd: &str,
        approved_by_user: bool,
        max_mem_mb: u64,
        timeout_ms: u64,
    ) -> Result<ToolOutput, ToolError> {
        if !approved_by_user {
            if let CommandDecision::RequireApproval { reason } =
                self.guard.assess_shell_command(cmd, self.is_tainted())
            {
                return Ok(ToolOutput::PendingApproval {
                    command: cmd.to_string(),
                    reason,
                });
            }
        }

        let ws_root = self.guard.display_workspace_root();
        let handle = self
            .sandbox
            .spawn_guarded(cmd, &ws_root, max_mem_mb, timeout_ms)?;
        let out = handle.wait_with_output(MAX_SHELL_OUTPUT_BYTES)?;
        let mut combined = String::new();
        if !out.stdout.is_empty() {
            combined.push_str(&out.stdout);
        }
        if !out.stderr.is_empty() {
            if !combined.is_empty() {
                combined.push('\n');
            }
            combined.push_str("[stderr]\n");
            combined.push_str(&out.stderr);
        }
        if out.timed_out {
            combined.push_str("\n[terminated: timeout]");
        }
        if out.truncated {
            combined.push_str("\n[output truncated]");
        }

        self.mark_tainted();
        Ok(ToolOutput::Text(SecurityGuard::wrap_untrusted(
            &format!("shell:{cmd}"),
            &combined,
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn write_patch_generates_diff_and_undo_restores_original() {
        let dir = tempdir().expect("tempdir");
        let file_path = dir.path().join("hello.txt");
        std::fs::write(&file_path, "line1\nline2\n").expect("write");

        let reg = ToolRegistry::new(dir.path()).expect("registry");
        let out = reg
            .write_patch("hello.txt", Some("line2"), "line2_edited")
            .expect("patch");

        match out {
            ToolOutput::Patch(p) => {
                assert!(p.unified_diff.contains("-line2"));
                assert!(p.unified_diff.contains("+line2_edited"));
            }
            _ => panic!("expected patch output"),
        }

        assert_eq!(
            std::fs::read_to_string(&file_path).expect("read"),
            "line1\nline2_edited\n"
        );

        reg.undo_last_checkpoint().expect("undo");
        assert_eq!(
            std::fs::read_to_string(&file_path).expect("read after undo"),
            "line1\nline2\n"
        );
    }

    #[test]
    fn run_shell_returns_pending_approval_for_dangerous_command() {
        let dir = tempdir().expect("tempdir");
        let reg = ToolRegistry::new(dir.path()).expect("registry");
        let res = reg
            .run_shell("rm -rf /tmp/nonexistent", false, 256, 3000)
            .expect("assess");
        assert!(matches!(res, ToolOutput::PendingApproval { .. }));
    }

    #[test]
    fn with_guard_allows_configured_extra_root() {
        let ws = tempdir().expect("ws");
        let extra = tempdir().expect("extra");
        let extra_file = extra.path().join("shared.txt");
        std::fs::write(&extra_file, "multi-drive ok\n").expect("write");

        let guard = SecurityGuard::with_allowed_roots(
            ws.path().to_path_buf(),
            vec![extra.path().to_path_buf()],
        );
        let reg = ToolRegistry::with_guard(ws.path().to_path_buf(), guard);
        let path_str = extra_file.display().to_string();
        let out = reg.read_file(&path_str, 0, 10).expect("read extra");
        match out {
            ToolOutput::Text(t) => assert!(t.contains("multi-drive ok")),
            _ => panic!("expected text output"),
        }
    }

    #[test]
    fn list_dir_strips_workspace_root_cleanly_on_windows() {
        let ws = tempdir().expect("ws");
        std::fs::create_dir_all(ws.path().join("src")).expect("mkdir src");
        std::fs::write(ws.path().join("src").join("lib.rs"), "pub fn ok() {}\n").expect("write");

        let reg = ToolRegistry::new(ws.path()).expect("registry");
        let out = reg.list_dir(".", 50).expect("list_dir");
        match out {
            ToolOutput::Text(listing) => {
                assert!(listing.contains("[DIR] src"), "listing was:\n{listing}");
                assert!(
                    listing.contains("lib.rs") && !listing.contains(r"\\?\"),
                    "listing leaked verbatim path:\n{listing}"
                );
            }
            _ => panic!("expected text output"),
        }
    }
}
