//! Core agent runtime for `gemini-dock`:
//! - `security`: Path-escape defense, `<untrusted_data>` tagging, destructive command gate, and Pre-send Secret Guard.
//! - `tools`: 5 workspace tools (`read_file`, `write_patch`, `list_dir`/`grep_search`, `run_shell`, `git_checkpoint`).
//! - `attachments`: Drag-and-drop and clipboard image attachment classification.
//! - `skills`: `SKILL.md` YAML frontmatter loader and `mcp_config.json` auto-scanner.
//! - `storage`: Bundled SQLite FTS5 persistent session store and `ignore`-based instant workspace search.
//! - `swarm`: Parallel sidebar worker pool (up to 4 workers) with mid-run steer queue and per-file locks.

pub mod attachments;
pub mod security;
pub mod skills;
pub mod storage;
pub mod swarm;
pub mod tools;

pub use attachments::{Attachment, AttachmentKind, AttachmentManager};
pub use security::{CommandDecision, SecretMatch, SecurityError, SecurityGuard};
pub use skills::{
    create_named_rule, create_starter_rule, create_starter_skill, delete_user_dock_rule,
    delete_user_dock_skill, discover_agent_rules, format_active_context, is_user_dock_rule_path,
    is_user_dock_skill_path, user_dock_rules_dir, user_dock_skills_dir, AgentRuleEntry,
    McpRegistry, McpServerEntry, SkillEntry, SkillLoader, MAX_AGENT_RULE_BYTES,
};
pub use storage::{
    list_workspace_entries, search_workspace_filenames_cancellable, search_workspace_files,
    search_workspace_files_cancellable, FileHit, HistoryHit, SessionRecord, SessionStore,
    WorkspaceFileEntry,
};
pub use swarm::{
    plan_dynamic_subtasks, DiffPreview, FileLockTable, PendingApproval, SwarmManager,
    SwarmOrchestrator, WorkerSession, WorkerStatus, MAX_WORKERS,
};
pub use tools::{Checkpoint, PatchResult, ToolError, ToolOutput, ToolRegistry};
