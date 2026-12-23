pub type WorkerEventChannel = (
    mpsc::Sender<(usize, StreamEvent)>,
    mpsc::Receiver<(usize, StreamEvent)>,
);

use dock_backend::{ChatMessage, ContextManager, StreamEvent};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::{mpsc, Mutex as AsyncMutex};

/// Maximum number of concurrent parallel swarm workers in the sidebar.
pub const MAX_WORKERS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerStatus {
    Idle,
    Running,
    WaitingApproval,
    Done,
    Cancelled,
    Error,
}

#[derive(Debug, Clone)]
pub struct PendingApproval {
    pub command: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct DiffPreview {
    pub path: String,
    pub reason: String,
    pub unified_diff: String,
}

#[derive(Debug, Clone)]
pub struct WorkerSession {
    pub id: usize,
    pub title: String,
    pub status: WorkerStatus,
    pub messages: Vec<ChatMessage>,
    pub tool_logs: Vec<String>,
    pub last_diff: Option<DiffPreview>,
    pub pending_approval: Option<PendingApproval>,
    pub context_mgr: ContextManager,
    pub compaction_banner: Option<String>,
    pub cancel_flag: Arc<AtomicBool>,
    pub steer_queue: Vec<String>,
    pub active_activity: Option<String>,
    pub started_at: Option<Instant>,
    pub session_db_id: Option<i64>,
}

impl WorkerSession {
    pub fn new(id: usize, title: impl Into<String>, context_limit: u64) -> Self {
        Self {
            id,
            title: title.into(),
            status: WorkerStatus::Idle,
            messages: Vec::new(),
            tool_logs: Vec::new(),
            last_diff: None,
            pending_approval: None,
            context_mgr: ContextManager::new(context_limit),
            compaction_banner: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            steer_queue: Vec::new(),
            active_activity: None,
            started_at: None,
            session_db_id: None,
        }
    }

    pub fn request_stop(&mut self) {
        self.cancel_flag.store(true, Ordering::SeqCst);
        self.status = WorkerStatus::Cancelled;
        self.active_activity = None;
        self.started_at = None;
    }

    pub fn reset_cancel(&mut self) {
        self.cancel_flag = Arc::new(AtomicBool::new(false));
    }

    pub fn enqueue_steer(&mut self, note: String) {
        self.steer_queue.push(note);
    }

    pub fn elapsed_secs(&self) -> f32 {
        self.started_at
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.0)
    }

    pub fn apply_event(&mut self, event: StreamEvent) {
        match event {
            StreamEvent::TextDelta(delta) => {
                if let Some(last) = self.messages.last_mut() {
                    if last.role == dock_backend::MessageRole::Assistant {
                        last.content.push_str(&delta);
                        return;
                    }
                }
                self.messages.push(ChatMessage::assistant(delta));
            }
            StreamEvent::ToolCall {
                id,
                name,
                arguments,
            } => {
                self.active_activity = Some(name.clone());
                self.tool_logs
                    .push(format!("[tool:{id}] {name}({arguments})"));
            }
            StreamEvent::TokenUsage {
                input_tokens,
                output_tokens,
                context_limit,
            } => {
                self.context_mgr.context_limit = context_limit.max(1024);
                self.context_mgr.record_usage(input_tokens, output_tokens);
            }
            StreamEvent::CompactionNotice { summary, .. } => {
                self.compaction_banner = Some(summary.clone());
                self.tool_logs.push(format!("[compaction] {summary}"));
            }
            StreamEvent::FallbackNotice { from, to, reason } => {
                let notice = format!("[fallback] {from} -> {to} ({reason})");
                self.compaction_banner = Some(notice.clone());
                self.tool_logs.push(notice);
            }
            StreamEvent::Done => {
                if self.status == WorkerStatus::Running {
                    self.status = WorkerStatus::Done;
                }
                self.active_activity = None;
                self.started_at = None;
            }
            StreamEvent::Error(err) => {
                self.status = WorkerStatus::Error;
                self.active_activity = None;
                self.started_at = None;
                self.tool_logs.push(format!("[error] {err}"));
                self.messages
                    .push(ChatMessage::assistant(format!("Error: {err}")));
            }
        }
    }
}

/// Per-file async mutex table that prevents two swarm workers from mutating the same file concurrently.
#[derive(Debug, Default, Clone)]
pub struct FileLockTable {
    locks: Arc<Mutex<HashMap<PathBuf, Arc<AsyncMutex<()>>>>>,
}

impl FileLockTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn lock_for(&self, path: &Path) -> Arc<AsyncMutex<()>> {
        let normalized = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let mut guard = self.locks.lock().unwrap_or_else(|p| p.into_inner());
        Arc::clone(
            guard
                .entry(normalized)
                .or_insert_with(|| Arc::new(AsyncMutex::new(()))),
        )
    }
}

/// Alias for `SwarmManager` used by session-driven dynamic swarm orchestration.
pub type SwarmOrchestrator = SwarmManager;

struct SubtaskFacet {
    role: &'static str,
    focus: &'static str,
    keywords_en: &'static str,
    keywords_i18n: &'static str,
}

impl SubtaskFacet {
    fn matches(&self, lower: &str) -> bool {
        self.keywords_en
            .split_whitespace()
            .chain(self.keywords_i18n.split_whitespace())
            .any(|kw| contains_keyword(lower, kw))
    }
}

const SUBTASK_FACETS: &[SubtaskFacet] = &[
    SubtaskFacet {
        role: "Architect",
        focus: "Outline the architecture, interfaces, and key design trade-offs.",
        keywords_en: "architect design plan schema structure interface",
        keywords_i18n: "설계 아키텍처 구조 設計 架构 diseño",
    },
    SubtaskFacet {
        role: "UI / UX",
        focus: "Design and implement the UI layout, styling, and user interactions.",
        keywords_en: "ui ux frontend layout theme sidebar modal screen css",
        keywords_i18n: "화면 디자인 레이아웃 테마 사이드바 界面 フロント",
    },
    SubtaskFacet {
        role: "Backend",
        focus: "Implement backend services, CLI/API integration, data flow, and performance.",
        keywords_en: "backend server api database sql cli async perf performance cache",
        keywords_i18n: "백엔드 서버 성능 데이터베이스 后端 バックエンド",
    },
    SubtaskFacet {
        role: "Implementer",
        focus: "Implement the core code changes cleanly and fix the root cause.",
        keywords_en: "implement build create add fix bug crash refactor feature",
        keywords_i18n:
            "구현 수정 버그 리팩터 리팩토링 기능 実装 修正 实现 修复 implementar corregir",
    },
    SubtaskFacet {
        role: "Security & Review",
        focus: "Audit security boundaries, regressions, edge cases, and code quality.",
        keywords_en: "security audit review vuln secret auth permission",
        keywords_i18n: "보안 리뷰 검토 감사 セキュリティ レビュー 安全 审查 seguridad revisar",
    },
    SubtaskFacet {
        role: "Verifier",
        focus: "Write targeted unit/integration tests and verify edge cases and CI checks.",
        keywords_en: "test tests testing qa verify clippy lint bench ci",
        keywords_i18n: "테스트 검증 린트 テスト 検証 测试 pruebas",
    },
    SubtaskFacet {
        role: "Docs & i18n",
        focus: "Update documentation, READMEs, changelogs, and localized strings.",
        keywords_en: "doc docs readme changelog i18n translate locale",
        keywords_i18n: "문서 번역 다국어 ドキュメント 文档 documentación",
    },
];

fn contains_keyword(lower: &str, keyword: &str) -> bool {
    if !keyword.is_ascii() {
        return lower.contains(keyword);
    }
    let bytes = lower.as_bytes();
    let klen = keyword.len();
    let mut start = 0;
    while let Some(rel) = lower[start..].find(keyword) {
        let pos = start + rel;
        let end = pos + klen;
        let left_ok = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = pos + 1;
    }
    false
}

fn strip_list_marker(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    for prefix in ["- ", "* ", "• "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            let item = rest.trim();
            if !item.is_empty() {
                return Some(item);
            }
        }
    }
    let digits_len = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=2).contains(&digits_len) {
        let rest = &trimmed[digits_len..];
        let after = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "));
        if let Some(item) = after.map(str::trim).filter(|s| !s.is_empty()) {
            return Some(item);
        }
    }
    None
}

fn infer_role_for_text(text: &str, fallback: &str) -> String {
    let lower = text.to_lowercase();
    for facet in SUBTASK_FACETS {
        if facet.matches(&lower) {
            return facet.role.to_string();
        }
    }
    fallback.to_string()
}

fn has_multi_part_conjunction(lower: &str) -> bool {
    let ascii_markers = [" and ", " plus ", " also ", " then ", ";"];
    if ascii_markers.iter().any(|m| lower.contains(m)) {
        return true;
    }
    let non_ascii_markers = ["그리고", "하고", " 및 ", "、", "そして", "并且", " y "];
    non_ascii_markers.iter().any(|m| lower.contains(m))
}

fn format_subtask_prompt(role: &str, objective: &str, request: &str) -> String {
    format!("Role: {role}\nObjective: {objective}\n\nUser request:\n{request}")
}

/// Analyzes `prompt` and dynamically produces `1..=MAX_WORKERS` focused `(role, subtask_prompt)`
/// pairs sized to the actual request instead of always spawning 4 fixed slots.
pub fn plan_dynamic_subtasks(prompt: &str) -> Vec<(String, String)> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        let prompt = "Inspect the workspace and summarize the highest-priority next steps.";
        return vec![("Focus".to_string(), prompt.to_string())];
    }

    let list_items: Vec<&str> = trimmed.lines().filter_map(strip_list_marker).collect();
    if list_items.len() >= 2 {
        let mut used_roles: HashMap<String, usize> = HashMap::new();
        let mut planned = Vec::new();
        for (idx, item) in list_items.into_iter().take(MAX_WORKERS).enumerate() {
            let fallback = format!("Task {}", idx + 1);
            let base_role = infer_role_for_text(item, &fallback);
            let count = used_roles.entry(base_role.clone()).or_insert(0);
            *count += 1;
            let n = *count;
            let role = if n > 1 {
                format!("{base_role} {n}")
            } else {
                base_role
            };
            let objective = format!("Complete item: {item}");
            let task_prompt = format_subtask_prompt(&role, &objective, trimmed);
            planned.push((role, task_prompt));
        }
        return planned;
    }

    let lower = trimmed.to_lowercase();
    let mut matched_facets: Vec<&SubtaskFacet> = Vec::new();
    for facet in SUBTASK_FACETS {
        if facet.matches(&lower) {
            matched_facets.push(facet);
        }
    }

    let char_count = trimmed.chars().count();
    let multi_part = has_multi_part_conjunction(&lower);

    if matched_facets.len() >= 2 {
        return matched_facets
            .into_iter()
            .take(MAX_WORKERS)
            .map(|facet| {
                let task_prompt = format_subtask_prompt(facet.role, facet.focus, trimmed);
                (facet.role.to_string(), task_prompt)
            })
            .collect();
    }

    if let Some(primary) = matched_facets.first() {
        let primary_prompt = format_subtask_prompt(primary.role, primary.focus, trimmed);
        let mut tasks = vec![(primary.role.to_string(), primary_prompt)];
        if (char_count > 80 || multi_part) && primary.role != "Verifier" {
            let verify_obj = "Verify edge cases, regressions, and unit tests.";
            let verify_prompt = format_subtask_prompt("Verifier", verify_obj, trimmed);
            tasks.push(("Verifier".to_string(), verify_prompt));
        }
        return tasks;
    }

    if char_count > 100 || multi_part {
        let analyst_obj = "Inspect context, root causes, and key constraints.";
        let impl_obj = "Execute the requested changes cleanly and concisely.";
        let analyst_prompt = format_subtask_prompt("Analyst", analyst_obj, trimmed);
        let impl_prompt = format_subtask_prompt("Implementer", impl_obj, trimmed);
        return vec![
            ("Analyst".to_string(), analyst_prompt),
            ("Implementer".to_string(), impl_prompt),
        ];
    }

    let obj = "Complete the request directly and concisely.";
    let spec_prompt = format_subtask_prompt("Specialist", obj, trimmed);
    vec![("Specialist".to_string(), spec_prompt)]
}

/// Manages up to `MAX_WORKERS` (4) parallel sidebar worker sessions + shared file lock table.
pub struct SwarmManager {
    pub workers: Vec<WorkerSession>,
    pub active_index: usize,
    pub file_locks: FileLockTable,
    pub context_limit: u64,
}

impl SwarmManager {
    pub fn new(context_limit: u64) -> Self {
        Self {
            workers: vec![WorkerSession::new(0, "Worker 1", context_limit)],
            active_index: 0,
            file_locks: FileLockTable::new(),
            context_limit,
        }
    }

    pub fn active_worker(&self) -> &WorkerSession {
        &self.workers[self.active_index]
    }

    pub fn active_worker_mut(&mut self) -> &mut WorkerSession {
        &mut self.workers[self.active_index]
    }

    pub fn can_add_worker(&self) -> bool {
        self.workers.len() < MAX_WORKERS
    }

    pub fn add_worker(&mut self) -> Option<usize> {
        if !self.can_add_worker() {
            return None;
        }
        let id = self.workers.len();
        self.workers.push(WorkerSession::new(
            id,
            format!("Worker {}", id + 1),
            self.context_limit,
        ));
        self.active_index = id;
        Some(id)
    }

    pub fn stop_active(&mut self) {
        self.active_worker_mut().request_stop();
    }

    /// Plans `1..=MAX_WORKERS` dynamic subtasks tailored to `prompt`.
    pub fn plan_dynamic_subtasks(prompt: &str) -> Vec<(String, String)> {
        plan_dynamic_subtasks(prompt)
    }

    /// Cancels existing workers and resets the pool to `1..=MAX_WORKERS` dynamic sub-workers.
    pub fn reset_dynamic(&mut self, tasks: &[(String, String)]) {
        for worker in &mut self.workers {
            worker.request_stop();
        }
        self.workers.clear();

        if tasks.is_empty() {
            let worker = WorkerSession::new(0, "Worker 1", self.context_limit);
            self.workers.push(worker);
            self.active_index = 0;
            return;
        }

        for (id, (role, subtask)) in tasks.iter().take(MAX_WORKERS).enumerate() {
            let title = if role.trim().is_empty() {
                format!("Worker {}", id + 1)
            } else {
                role.trim().to_string()
            };
            let mut session = WorkerSession::new(id, title, self.context_limit);
            let note = subtask.trim();
            if !note.is_empty() {
                session.tool_logs.push(format!("[plan] {note}"));
            }
            self.workers.push(session);
        }
        self.active_index = 0;
    }

    /// Helper for creating an async event channel scoped to a worker.
    pub fn event_channel() -> WorkerEventChannel {
        mpsc::channel(256)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn swarm_caps_at_four_workers_and_serializes_same_file_lock() {
        let mut swarm = SwarmManager::new(128_000);
        assert_eq!(swarm.workers.len(), 1);
        assert!(swarm.add_worker().is_some());
        assert!(swarm.add_worker().is_some());
        assert!(swarm.add_worker().is_some());
        assert!(swarm.add_worker().is_none());
        assert_eq!(swarm.workers.len(), MAX_WORKERS);

        let lock_a = swarm.file_locks.lock_for(Path::new("Cargo.toml"));
        let lock_b = swarm.file_locks.lock_for(Path::new("Cargo.toml"));
        assert!(Arc::ptr_eq(&lock_a, &lock_b));
    }

    #[test]
    fn plan_dynamic_subtasks_sizes_from_one_to_four_by_request() {
        let simple = plan_dynamic_subtasks("Fix typo in main.rs");
        assert_eq!(simple.len(), 1);

        let two = plan_dynamic_subtasks("Fix login crash and add unit tests");
        assert_eq!(two.len(), 2);

        let korean = plan_dynamic_subtasks("사이드바 UI 개선하고 테스트 코드 작성해줘");
        assert_eq!(korean.len(), 2);

        let list_req = "- refactor parser\n- add unit tests\n- update README";
        let list = plan_dynamic_subtasks(list_req);
        assert_eq!(list.len(), 3);

        let broad_req = "Design schema, build backend API, polish UI, audit security, add tests";
        let broad = SwarmOrchestrator::plan_dynamic_subtasks(broad_req);
        assert_eq!(broad.len(), MAX_WORKERS);
    }

    #[test]
    fn reset_dynamic_rebuilds_workers_and_cancels_previous() {
        let mut swarm = SwarmOrchestrator::new(128_000);
        let old_cancel = Arc::clone(&swarm.workers[0].cancel_flag);

        let tasks = plan_dynamic_subtasks("Fix login crash and add unit tests");
        swarm.reset_dynamic(&tasks);

        assert!(old_cancel.load(Ordering::SeqCst));
        assert_eq!(swarm.workers.len(), 2);
        assert_eq!(swarm.active_index, 0);
        assert_eq!(swarm.workers[0].title, tasks[0].0);
        assert_eq!(swarm.workers[1].title, tasks[1].0);
        assert_eq!(swarm.workers[0].status, WorkerStatus::Idle);

        swarm.reset_dynamic(&[]);
        assert_eq!(swarm.workers.len(), 1);
        assert_eq!(swarm.workers[0].title, "Worker 1");
    }
}
