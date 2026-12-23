use dock_backend::{ChatMessage, MessageRole};
use ignore::WalkBuilder;
use rusqlite::{params, Connection, OpenFlags, Transaction, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const SQLITE_BUSY_TIMEOUT_MS: u64 = 5_000;

/// Summary of a persisted chat session stored in SQLite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRecord {
    pub id: i64,
    pub project_path: String,
    pub workspace_root: String,
    pub title: String,
    pub updated_at: String,
}

impl SessionRecord {
    /// Returns the workspace folder basename (e.g. `"gemini-dock"`), or `""` when unset.
    pub fn workspace_name(&self) -> &str {
        let trimmed = self.workspace_root.trim().trim_end_matches(['/', '\\']);
        if trimmed.is_empty() {
            return "";
        }
        trimmed
            .rsplit(['/', '\\'])
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(trimmed)
    }
}

/// Full-text search hit from SQLite FTS5 conversation history.
#[derive(Debug, Clone)]
pub struct HistoryHit {
    pub session_id: i64,
    pub session_title: String,
    pub role: String,
    pub snippet: String,
}

/// Workspace file entry for `@` file autocomplete.
#[derive(Debug, Clone)]
pub struct WorkspaceFileEntry {
    pub rel_path: String,
    pub is_dir: bool,
}

/// Fast workspace text or filename match for `Ctrl+K` search.
#[derive(Debug, Clone)]
pub struct FileHit {
    pub rel_path: String,
    pub line_no: usize,
    pub preview: String,
}

/// Crash-safe bundled SQLite + FTS5 persistent session store (0 external DLLs).
pub struct SessionStore {
    conn: Connection,
}

impl SessionStore {
    fn default_db_path() -> PathBuf {
        let base = dirs::data_local_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("gemini-dock").join("sessions.db")
    }

    /// Opens or creates the SQLite database at `db_path` with WAL + FTS5 enabled.
    pub fn open(db_path: &Path) -> Result<Self, rusqlite::Error> {
        if let Some(parent) = db_path.parent() {
            let _ = std::fs::create_dir_all(parent);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        let conn = Connection::open(db_path)?;
        conn.busy_timeout(Duration::from_millis(SQLITE_BUSY_TIMEOUT_MS))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(db_path, std::fs::Permissions::from_mode(0o600));
        }
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS sessions (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 project_path TEXT NOT NULL,
                 workspace_root TEXT NOT NULL DEFAULT '',
                 title TEXT NOT NULL,
                 updated_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE TABLE IF NOT EXISTS messages (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 session_id INTEGER NOT NULL,
                 role TEXT NOT NULL,
                 content TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now')),
                 FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
             );
             CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
                 content,
                 session_id UNINDEXED,
                 role UNINDEXED
             );",
        )?;
        ensure_workspace_root_column(&conn)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for suffix in ["-wal", "-shm"] {
                let mut sidecar = db_path.as_os_str().to_os_string();
                sidecar.push(suffix);
                let p = PathBuf::from(sidecar);
                if p.exists() {
                    let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
                }
            }
        }
        Ok(Self { conn })
    }

    /// Opens an existing SQLite database read-only with zero WAL PRAGMAs or DDL statements,
    /// avoiding write lock contention during `Ctrl+K` search and CLI `search`.
    pub fn open_readonly(db_path: &Path) -> Result<Self, rusqlite::Error> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(db_path, flags)?;
        conn.busy_timeout(Duration::from_millis(SQLITE_BUSY_TIMEOUT_MS))?;
        Ok(Self { conn })
    }

    /// Opens the default user-local database (`dirs::data_local_dir()/gemini-dock/sessions.db`).
    pub fn open_default() -> Result<Self, rusqlite::Error> {
        Self::open(&Self::default_db_path())
    }

    /// Opens the default user-local database (`dirs::data_local_dir()/gemini-dock/sessions.db`)
    /// in read-only mode (no WAL PRAGMAs or DDL).
    pub fn open_default_readonly() -> Result<Self, rusqlite::Error> {
        Self::open_readonly(&Self::default_db_path())
    }

    /// Creates a new session with an auto-summarized title from the first prompt.
    pub fn create_session(
        &self,
        project_path: &Path,
        first_prompt: &str,
    ) -> Result<i64, rusqlite::Error> {
        let root = project_path.display().to_string();
        self.upsert_session_with_workspace(None, first_prompt, &root)
    }

    /// Inserts or updates a session associated with `workspace_root`, returning its row id.
    pub fn upsert_session_with_workspace(
        &self,
        session_id: Option<i64>,
        title: &str,
        workspace_root: &str,
    ) -> Result<i64, rusqlite::Error> {
        let clean_title = summarize_title(title);
        if let Some(id) = session_id {
            self.conn.execute(
                "INSERT INTO sessions (id, project_path, workspace_root, title, updated_at)
                 VALUES (?1, ?2, ?2, ?3, datetime('now'))
                 ON CONFLICT(id) DO UPDATE SET
                     project_path = excluded.project_path,
                     workspace_root = excluded.workspace_root,
                     title = excluded.title,
                     updated_at = datetime('now')",
                params![id, workspace_root, clean_title],
            )?;
            Ok(id)
        } else {
            self.conn.execute(
                "INSERT INTO sessions (project_path, workspace_root, title, updated_at)
                 VALUES (?1, ?1, ?2, datetime('now'))",
                params![workspace_root, clean_title],
            )?;
            Ok(self.conn.last_insert_rowid())
        }
    }

    /// Inserts or updates a session with an empty workspace root (compatibility delegate).
    pub fn upsert_session(
        &self,
        session_id: Option<i64>,
        title: &str,
    ) -> Result<i64, rusqlite::Error> {
        self.upsert_session_with_workspace(session_id, title, "")
    }

    /// Cleanly deletes a session along with all of its persisted messages and FTS5 entries
    /// inside an atomic `BEGIN IMMEDIATE` transaction.
    pub fn delete_session(&self, session_id: i64) -> Result<(), rusqlite::Error> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM messages_fts WHERE CAST(session_id AS INTEGER) = ?1",
            params![session_id],
        )?;
        tx.execute(
            "DELETE FROM messages WHERE session_id = ?1",
            params![session_id],
        )?;
        tx.execute("DELETE FROM sessions WHERE id = ?1", params![session_id])?;
        tx.commit()?;
        Ok(())
    }

    /// Persists a message atomically (`BEGIN IMMEDIATE`) and indexes it in FTS5.
    pub fn append_message(
        &self,
        session_id: i64,
        role: MessageRole,
        content: &str,
    ) -> Result<(), rusqlite::Error> {
        let role_str = match role {
            MessageRole::System => "system",
            MessageRole::User => "user",
            MessageRole::Assistant => "assistant",
            MessageRole::Tool => "tool",
        };
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO messages (session_id, role, content) VALUES (?1, ?2, ?3)",
            params![session_id, role_str, content],
        )?;
        tx.execute(
            "INSERT INTO messages_fts (content, session_id, role) VALUES (?1, ?2, ?3)",
            params![content, session_id, role_str],
        )?;
        tx.execute(
            "UPDATE sessions SET updated_at = datetime('now') WHERE id = ?1",
            params![session_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Lists recent sessions for a given project path (most recent first).
    pub fn list_sessions(
        &self,
        project_path: &Path,
        limit: usize,
    ) -> Result<Vec<SessionRecord>, rusqlite::Error> {
        let target = project_path.display().to_string();
        let mut stmt = self.conn.prepare(
            "SELECT id, project_path,
                    CASE WHEN workspace_root != '' THEN workspace_root ELSE project_path END,
                    title, updated_at
             FROM sessions
             WHERE workspace_root = ?1 OR project_path = ?1
             ORDER BY updated_at DESC, id DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![target, limit as i64], |r| {
            Ok(SessionRecord {
                id: r.get(0)?,
                project_path: r.get(1)?,
                workspace_root: r.get(2)?,
                title: r.get(3)?,
                updated_at: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows.flatten() {
            out.push(row);
        }
        Ok(out)
    }

    /// Lists newest-first sessions across all workspaces with `workspace_root` populated.
    pub fn list_recent_sessions(
        &self,
        limit: usize,
    ) -> Result<Vec<SessionRecord>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_path,
                    CASE WHEN workspace_root != '' THEN workspace_root ELSE project_path END,
                    title, updated_at
             FROM sessions
             ORDER BY updated_at DESC, id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(SessionRecord {
                id: r.get(0)?,
                project_path: r.get(1)?,
                workspace_root: r.get(2)?,
                title: r.get(3)?,
                updated_at: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows.flatten() {
            out.push(row);
        }
        Ok(out)
    }

    /// Loads ordered `(role, content)` message pairs belonging to `session_id`.
    pub fn load_session_messages(
        &self,
        session_id: i64,
    ) -> Result<Vec<(String, String)>, rusqlite::Error> {
        let mut stmt = self
            .conn
            .prepare("SELECT role, content FROM messages WHERE session_id = ?1 ORDER BY id ASC")?;
        let rows = stmt.query_map(params![session_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut out = Vec::new();
        for row in rows.flatten() {
            out.push(row);
        }
        Ok(out)
    }

    /// Loads all messages belonging to `session_id` as typed `ChatMessage` values.
    pub fn load_messages(&self, session_id: i64) -> Result<Vec<ChatMessage>, rusqlite::Error> {
        let pairs = self.load_session_messages(session_id)?;
        Ok(pairs
            .into_iter()
            .map(|(role_s, content)| {
                let role = match role_s.as_str() {
                    "system" => MessageRole::System,
                    "user" => MessageRole::User,
                    "tool" => MessageRole::Tool,
                    _ => MessageRole::Assistant,
                };
                ChatMessage { role, content }
            })
            .collect())
    }

    /// Sub-50ms FTS5 full-text search across past conversations.
    pub fn search_history(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<HistoryHit>, rusqlite::Error> {
        let cleaned = query.trim().replace('"', "");
        if cleaned.is_empty() {
            return Ok(Vec::new());
        }
        let fts_q = format!("\"{cleaned}\"*");
        let mut stmt = self.conn.prepare(
            "SELECT m.session_id, COALESCE(s.title, 'Session'), m.role,
                    snippet(messages_fts, 0, '[', ']', '...', 12)
             FROM messages_fts m
             LEFT JOIN sessions s ON s.id = m.session_id
             WHERE messages_fts MATCH ?1
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![fts_q, limit as i64], |r| {
            Ok(HistoryHit {
                session_id: r.get(0)?,
                session_title: r.get(1)?,
                role: r.get(2)?,
                snippet: r.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows.flatten() {
            out.push(row);
        }
        Ok(out)
    }
}

fn ensure_workspace_root_column(conn: &Connection) -> Result<(), rusqlite::Error> {
    let has_workspace_root;
    {
        let mut stmt = conn.prepare("PRAGMA table_info(sessions)")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
        has_workspace_root = rows.flatten().any(|col| col == "workspace_root");
    }
    if !has_workspace_root {
        conn.execute(
            "ALTER TABLE sessions ADD COLUMN workspace_root TEXT NOT NULL DEFAULT ''",
            [],
        )?;
        conn.execute(
            "UPDATE sessions SET workspace_root = project_path
             WHERE workspace_root = '' AND project_path != ''",
            [],
        )?;
    }
    Ok(())
}

fn summarize_title(prompt: &str) -> String {
    let first_line = prompt.lines().next().unwrap_or("New Chat").trim();
    let chars: String = first_line.chars().take(48).collect();
    if chars.is_empty() {
        "New Chat".to_string()
    } else if first_line.chars().count() > 48 {
        format!("{chars}...")
    } else {
        chars
    }
}

const SKIP_WORKSPACE_ENTRY_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "appdata",
    "onedrive",
    ".ssh",
    ".gnupg",
    ".cache",
    "library",
    ".cargo",
    ".rustup",
    "application data",
    "local settings",
];

fn should_skip_entry_dir(name: &str) -> bool {
    SKIP_WORKSPACE_ENTRY_DIRS
        .iter()
        .any(|skip| name.eq_ignore_ascii_case(skip))
}

/// Scans workspace files/folders respecting `.gitignore` via `ignore::WalkBuilder` for `@` autocomplete,
/// while skipping dangerous/huge OS & home directories (`AppData`, `OneDrive`, `.ssh`, `.gnupg`,
/// `.cache`, `Library`, `node_modules`, `target`, `.git`).
pub fn list_workspace_entries(root: &Path, max_entries: usize) -> Vec<WorkspaceFileEntry> {
    let mut out = Vec::new();
    for entry in WalkBuilder::new(root)
        .max_depth(Some(5))
        .hidden(false)
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            !should_skip_entry_dir(&name)
        })
        .build()
        .flatten()
    {
        if entry.path() == root {
            continue;
        }
        if let Ok(rel) = entry.path().strip_prefix(root) {
            out.push(WorkspaceFileEntry {
                rel_path: rel.display().to_string().replace('\\', "/"),
                is_dir: entry.file_type().is_some_and(|ft| ft.is_dir()),
            });
            if out.len() >= max_entries {
                break;
            }
        }
    }
    out.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    out
}

/// Fast local workspace text search using `ignore::WalkBuilder` for `Ctrl+K`.
pub fn search_workspace_files(root: &Path, query: &str, max_hits: usize) -> Vec<FileHit> {
    let never = AtomicBool::new(false);
    search_workspace_files_cancellable(root, query, max_hits, &never)
}

const SKIP_SEARCH_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "dist",
    "build",
    ".venv",
    "venv",
    "__pycache__",
    ".next",
    ".cache",
    "appdata",
    "onedrive",
    ".ssh",
    ".gnupg",
    "library",
];

fn should_skip_search_dir(name: &str) -> bool {
    SKIP_SEARCH_DIRS
        .iter()
        .any(|skip| name.eq_ignore_ascii_case(skip))
}

const BINARY_SEARCH_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "pdf", "zip", "tar", "gz", "7z", "rar",
    "exe", "dll", "pdb", "so", "dylib", "wasm", "ttf", "ttc", "otf", "woff", "woff2", "mp4", "mp3",
    "wav", "bin", "db", "sqlite", "sqlite3",
];

const SKIP_SEARCH_FILES: &[&str] = &[
    "cargo.lock",
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "bun.lockb",
    "composer.lock",
    "poetry.lock",
    "gemfile.lock",
    "go.sum",
    "flake.lock",
];

const SKIP_SEARCH_SUFFIXES: &[&str] = &[".min.js", ".min.css", ".map"];

/// Fast, cancellable filename/path-only search for the `Ctrl+K` `[파일명]` tab.
/// Uses full Unicode case-folding (`.to_lowercase()`) and case-insensitive directory skipping.
pub fn search_workspace_filenames_cancellable(
    root: &Path,
    query: &str,
    limit: usize,
    cancel: &AtomicBool,
) -> Vec<FileHit> {
    const MAX_ENTRIES_SCANNED: usize = 5_000;

    let q = query.trim().to_lowercase();
    if q.is_empty() || limit == 0 {
        return Vec::new();
    }

    let mut ranked: Vec<(u8, FileHit)> = Vec::new();
    let mut scanned = 0usize;

    for entry in WalkBuilder::new(root)
        .max_depth(Some(8))
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            !should_skip_search_dir(&name)
        })
        .build()
        .flatten()
    {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        scanned += 1;
        if scanned > MAX_ENTRIES_SCANNED {
            break;
        }
        let rel = entry
            .path()
            .strip_prefix(root)
            .map(|p| p.display().to_string().replace('\\', "/"))
            .unwrap_or_else(|_| entry.path().display().to_string().replace('\\', "/"));
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let file_lower = file_name.to_lowercase();
        let rel_lower = rel.to_lowercase();

        let rank = if file_lower == q {
            0
        } else if file_lower.starts_with(&q) {
            1
        } else if file_lower.contains(&q) {
            2
        } else if rel_lower.contains(&q) {
            3
        } else {
            continue;
        };

        ranked.push((
            rank,
            FileHit {
                rel_path: rel,
                line_no: 0,
                preview: file_name,
            },
        ));
        if ranked.len() >= limit.saturating_mul(4).max(limit) {
            break;
        }
    }

    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.rel_path.cmp(&b.1.rel_path)));
    ranked.truncate(limit);
    ranked.into_iter().map(|(_, hit)| hit).collect()
}

/// Bounded, cancellable local workspace text search safe for background `Ctrl+K` `[파일 내용]` threads.
/// Uses full Unicode case-folding (`.to_lowercase()`) and case-insensitive directory skipping.
pub fn search_workspace_files_cancellable(
    root: &Path,
    query: &str,
    max_hits: usize,
    cancel: &AtomicBool,
) -> Vec<FileHit> {
    const MAX_FILES_SCANNED: usize = 2_000;
    const MAX_FILE_BYTES: u64 = 256 * 1024;

    let q = query.trim().to_lowercase();
    if q.is_empty() || max_hits == 0 {
        return Vec::new();
    }
    let mut hits = Vec::new();
    let mut scanned_files = 0usize;
    for entry in WalkBuilder::new(root)
        .max_depth(Some(6))
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            !should_skip_search_dir(&name)
        })
        .build()
        .flatten()
    {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        if is_likely_binary_ext(entry.path()) || is_noisy_search_file(entry.path()) {
            continue;
        }
        scanned_files += 1;
        if scanned_files > MAX_FILES_SCANNED {
            break;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.len() > MAX_FILE_BYTES {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let rel = entry
            .path()
            .strip_prefix(root)
            .map(|p| p.display().to_string().replace('\\', "/"))
            .unwrap_or_else(|_| entry.path().display().to_string());
        for (idx, line) in content.lines().enumerate() {
            if line.to_lowercase().contains(&q) {
                hits.push(FileHit {
                    rel_path: rel.clone(),
                    line_no: idx + 1,
                    preview: line.trim().chars().take(120).collect(),
                });
                if hits.len() >= max_hits {
                    return hits;
                }
            }
        }
    }
    hits
}

fn is_likely_binary_ext(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    BINARY_SEARCH_EXTS.contains(&lower.as_str())
}

fn is_noisy_search_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    SKIP_SEARCH_FILES.contains(&lower.as_str())
        || SKIP_SEARCH_SUFFIXES.iter().any(|s| lower.ends_with(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn sqlite_fts5_persists_and_searches_sessions_including_readonly_open() {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("test.db");
        let store = SessionStore::open(&db_path).expect("open db");
        let sid = store
            .create_session(dir.path(), "Fix Windows frameless resize border in egui")
            .expect("create");
        store
            .append_message(sid, MessageRole::User, "Fix BeginResize on 6px border")
            .expect("append user");
        store
            .append_message(
                sid,
                MessageRole::Assistant,
                "Implemented ViewportCommand::BeginResize for all 8 edges.",
            )
            .expect("append assistant");

        let sessions = store.list_sessions(dir.path(), 10).expect("list");
        assert_eq!(sessions.len(), 1);
        assert!(sessions[0].title.contains("Fix Windows frameless"));

        // Verify read-only open works concurrently alongside active read-write connection.
        let ro = SessionStore::open_readonly(&db_path).expect("open readonly");
        let hits = ro.search_history("BeginResize", 10).expect("fts5 readonly");
        assert!(!hits.is_empty());
        assert_eq!(hits[0].session_id, sid);
    }

    #[test]
    fn workspace_search_finds_matching_lines_with_unicode_case_folding() {
        let dir = tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("demo.rs"),
            "fn main() {\n    println!(\"gemini-dock Café привет\");\n}\n",
        )
        .expect("write");
        let hits = search_workspace_files(dir.path(), "CAFÉ", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line_no, 2);

        let cyrillic = search_workspace_files(dir.path(), "ПРИВЕТ", 10);
        assert_eq!(cyrillic.len(), 1);
    }

    #[test]
    fn workspace_filename_search_ranks_names_and_skips_case_insensitive_dirs() {
        let dir = tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("src")).expect("mkdir src");
        std::fs::create_dir_all(dir.path().join("Build")).expect("mkdir Build");
        std::fs::write(dir.path().join("src").join("ConfigLoader.rs"), "").expect("write");
        std::fs::write(dir.path().join("Build").join("ConfigLoader.rs"), "").expect("write");

        let cancel = AtomicBool::new(false);
        let hits = search_workspace_filenames_cancellable(dir.path(), "configloader", 10, &cancel);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].rel_path, "src/ConfigLoader.rs");
        assert_eq!(hits[0].line_no, 0);
    }

    #[test]
    fn list_workspace_entries_skips_dangerous_home_and_os_dirs() {
        let dir = tempdir().expect("tempdir");
        for skip in [
            "AppData",
            "OneDrive",
            ".ssh",
            ".gnupg",
            ".cache",
            "Library",
            "node_modules",
        ] {
            let sub = dir.path().join(skip);
            std::fs::create_dir_all(&sub).expect("mkdir");
            std::fs::write(sub.join("secret.txt"), "x").expect("write");
        }
        std::fs::write(dir.path().join("README.md"), "ok").expect("write readme");

        let entries = list_workspace_entries(dir.path(), 100);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].rel_path, "README.md");
    }

    #[test]
    fn workspace_search_skips_lockfiles_and_minified_assets() {
        let dir = tempdir().expect("tempdir");
        let src_dir = dir.path().join("src");
        std::fs::create_dir_all(&src_dir).expect("mkdir src");
        let needle = "unique_search_token_98765";
        let skipped = [
            "Cargo.lock",
            "package-lock.json",
            "yarn.lock",
            "pnpm-lock.yaml",
            "bun.lockb",
            "composer.lock",
            "poetry.lock",
            "Gemfile.lock",
            "go.sum",
            "flake.lock",
            "app.min.js",
            "styles.min.css",
            "bundle.js.map",
        ];
        for name in skipped {
            let body = format!("checksum = \"{needle}\"\n");
            std::fs::write(dir.path().join(name), body).expect("write noisy");
        }
        let src_body = format!("pub const K: &str = \"{needle}\";\n");
        std::fs::write(src_dir.join("lib.rs"), src_body).expect("write lib.rs");

        let hits = search_workspace_files(dir.path(), needle, 20);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].rel_path, "src/lib.rs");
        assert_eq!(hits[0].line_no, 1);
    }

    #[test]
    fn workspace_sessions_upsert_list_load_and_delete() {
        let dir = tempdir().expect("tempdir");
        let store = SessionStore::open(&dir.path().join("sessions.db")).expect("open db");

        let s1 = store
            .upsert_session_with_workspace(None, "Alpha task", "E:\\repos\\alpha")
            .expect("insert s1");
        let s2 = store
            .upsert_session_with_workspace(None, "Beta task", "/home/dev/beta")
            .expect("insert s2");
        let s3 = store
            .upsert_session(None, "Compat session")
            .expect("insert s3");

        store
            .append_message(s1, MessageRole::User, "Hello alpha unique_alpha_msg")
            .expect("msg1");
        store
            .append_message(s1, MessageRole::Assistant, "Hi from alpha")
            .expect("msg2");
        store
            .append_message(s2, MessageRole::User, "Hello beta unique_beta_msg")
            .expect("msg3");

        // Update existing session title and workspace root in place.
        let updated_id = store
            .upsert_session_with_workspace(Some(s1), "Alpha renamed", "E:\\repos\\alpha-v2")
            .expect("update s1");
        assert_eq!(updated_id, s1);

        let recent = store.list_recent_sessions(10).expect("list recent");
        assert_eq!(recent.len(), 3);
        let rec_s1 = recent.iter().find(|r| r.id == s1).expect("s1 present");
        assert_eq!(rec_s1.title, "Alpha renamed");
        assert_eq!(rec_s1.workspace_root, "E:\\repos\\alpha-v2");
        assert_eq!(rec_s1.workspace_name(), "alpha-v2");
        let rec_s2 = recent.iter().find(|r| r.id == s2).expect("s2 present");
        assert_eq!(rec_s2.workspace_name(), "beta");
        let rec_s3 = recent.iter().find(|r| r.id == s3).expect("s3 present");
        assert_eq!(rec_s3.workspace_root, "");
        assert_eq!(rec_s3.workspace_name(), "");

        // Ordered (role, content) message retrieval.
        let pairs = store.load_session_messages(s1).expect("load pairs");
        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs[0].0, "user");
        assert_eq!(pairs[0].1, "Hello alpha unique_alpha_msg");
        assert_eq!(pairs[1].0, "assistant");
        assert_eq!(pairs[1].1, "Hi from alpha");

        // Deleting s1 clears its session row, messages, and FTS5 index, leaving s2 intact.
        store.delete_session(s1).expect("delete s1");
        let after = store.list_recent_sessions(10).expect("list after delete");
        assert_eq!(after.len(), 2);
        assert!(after.iter().all(|r| r.id != s1));
        let deleted_msgs = store.load_session_messages(s1).expect("empty");
        assert!(deleted_msgs.is_empty());
        let alpha_hits = store
            .search_history("unique_alpha_msg", 10)
            .expect("fts alpha");
        assert!(alpha_hits.is_empty());
        let beta_hits = store
            .search_history("unique_beta_msg", 10)
            .expect("fts beta");
        assert_eq!(beta_hits.len(), 1);
    }

    #[test]
    fn migrates_legacy_db_without_workspace_root_safely() {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("legacy.db");
        {
            let conn = Connection::open(&db_path).expect("raw open");
            conn.execute_batch(
                "CREATE TABLE sessions (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     project_path TEXT NOT NULL,
                     title TEXT NOT NULL,
                     updated_at TEXT NOT NULL DEFAULT (datetime('now'))
                 );
                 CREATE TABLE messages (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     session_id INTEGER NOT NULL,
                     role TEXT NOT NULL,
                     content TEXT NOT NULL,
                     created_at TEXT NOT NULL DEFAULT (datetime('now'))
                 );
                 INSERT INTO sessions (project_path, title)
                 VALUES ('E:\\legacy\\gemini-dock', 'Legacy session');
                 INSERT INTO messages (session_id, role, content)
                 VALUES (1, 'user', 'Persisted before migration');",
            )
            .expect("seed legacy db");
        }

        // First open migrates schema and backfills workspace_root from project_path.
        let store = SessionStore::open(&db_path).expect("open migrated db");
        let sessions = store.list_recent_sessions(10).expect("list migrated");
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].workspace_root, "E:\\legacy\\gemini-dock");
        assert_eq!(sessions[0].workspace_name(), "gemini-dock");
        assert_eq!(sessions[0].title, "Legacy session");
        let msgs = store
            .load_session_messages(sessions[0].id)
            .expect("load migrated msgs");
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].0, "user");
        assert_eq!(msgs[0].1, "Persisted before migration");
        drop(store);

        // Second open is strictly idempotent.
        let reopened = SessionStore::open(&db_path).expect("reopen migrated db");
        let relisted = reopened.list_recent_sessions(10).expect("relist");
        assert_eq!(relisted.len(), 1);
    }
}
