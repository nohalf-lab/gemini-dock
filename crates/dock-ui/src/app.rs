use crate::fonts;
use crate::i18n::{tr, Lang, Strings};
use crate::icons::{self, Icon};
use crate::markdown::{self, MarkdownLabels};
use crate::theme::{
    self, Palette, ThemeMode, CONTROL_HEIGHT, FONT_CHAT, FONT_CODE, FONT_CONTROL, FONT_META,
    FONT_SECTION, FONT_WELCOME, RADIUS_BTN, RADIUS_CARD, RADIUS_COMPOSER, RADIUS_MODAL,
    SPACE_CARD_GAP, SPACE_CARD_PAD, SPACE_CONTROL_GAP,
};
use dock_backend::{
    find_node_bin_dir, probe_gemini_api_key, probe_gemini_auth_status, resolved_agy_path,
    resolved_gemini_path, AntigravityCliBackend, BackendKind, ChatMessage, ChatRequest,
    GeminiAuthStatus, GeminiCliBackend, GeminiDirectApiBackend, MessageRole, ModelBackend,
    OpenAiCompatConfig, QuotaFallbackChain, StreamEvent, GEMINI_CLI_INSTALL_CMD,
};
use dock_core::storage::list_workspace_entries;
use dock_core::{
    create_named_rule, create_starter_skill, delete_user_dock_rule, delete_user_dock_skill,
    discover_agent_rules, format_active_context, is_user_dock_rule_path, is_user_dock_skill_path,
    search_workspace_filenames_cancellable, search_workspace_files_cancellable,
    user_dock_rules_dir, user_dock_skills_dir, AgentRuleEntry, DiffPreview, FileHit, HistoryHit,
    McpRegistry, PendingApproval, SecretMatch, SecurityGuard, SessionRecord, SessionStore,
    SkillEntry, SkillLoader, SwarmOrchestrator, ToolOutput, ToolRegistry, WorkerStatus,
    WorkspaceFileEntry,
};
use dock_platform::{
    apply_no_window_std, detect_chromium_browser, focus_web_window, install_and_apply_win_chrome,
    is_other_app_fullscreen, is_wayland_session, launch_or_focus_gemini_web, open_in_file_manager,
    pick_file_dialog_checked, pick_folder_dialog_checked, primary_monitor_work_area_pt,
    right_dock_rect_for_monitor, set_window_outer_rect_px, spawn_hotkey_listener,
    EmbeddedGeminiWeb, GlobalHotkeyHandle, HotkeyListener, LaunchSnapResult, SnapOutcome,
    WebWindowHandle, WinChromeStatus,
};
use egui::{
    Align, Align2, Color32, ColorImage, CursorIcon, Event, FontId, Frame, Id, ImeEvent, Key,
    LayerId, Layout, Margin, Modifiers, Order, Pos2, Rect, ResizeDirection, RichText, Rounding,
    ScrollArea, Sense, Stroke, TextureHandle, Vec2, ViewportCommand, WindowLevel,
};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc as std_mpsc, Arc};
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

const DEFAULT_CONTEXT_LIMIT: u64 = 128_000;
const RESIZE_BORDER_PX: f32 = 5.5;
const COMPACT_BREAKPOINT: f32 = 720.0;
const TITLEBAR_HEIGHT: f32 = 40.0;
const EMBEDDED_WEB_BAR_H: f32 = 34.0;
const SIDEBAR_EXPANDED_W: f32 = 222.0;
const SIDEBAR_COLLAPSED_W: f32 = 54.0;
const CHAT_MAX_WIDTH: f32 = 760.0;
const WIDE_DEFAULT_WIDTH: f32 = 1060.0;
const WIDE_DEFAULT_HEIGHT: f32 = 700.0;
const SIDEBAR_DOCK_WIDTH: f32 = 440.0;
const DEFAULT_HOTKEY_SPEC: &str = "Alt+Shift+Space";
const TOAST_DURATION_SECS: f32 = 2.8;
const COPY_BADGE_SECS: f64 = 1.6;
const MAX_THUMBNAIL_PX: u32 = 96;
const MODAL_SCROLL_RIGHT_PAD: f32 = 16.0;
const SETTINGS_MODAL_W: f32 = 820.0;
const OVERLAY_MODAL_MAX_H: f32 = 560.0;
const SETTINGS_RAIL_W: f32 = 204.0;

const MODEL_PRESETS: [(&str, &str, BackendKind); 4] = [
    ("Gemini 2.5 Pro", "gemini-2.5-pro", BackendKind::GeminiCli),
    (
        "Gemini 2.5 Flash",
        "gemini-2.5-flash",
        BackendKind::GeminiCli,
    ),
    (
        "Antigravity (agy)",
        "agy-default",
        BackendKind::AntigravityCli,
    ),
    ("Local AI", "local", BackendKind::LocalOpenAi),
];

#[derive(Debug, Default, Clone)]
pub struct LaunchOptions {
    pub screenshot_lang: Option<Lang>,
    pub screenshot_out: Option<PathBuf>,
    pub screenshot_state: Option<String>,
    pub screenshot_theme: Option<ThemeMode>,
    pub screenshot_width: Option<f32>,
    pub screenshot_height: Option<f32>,
}

/// Operating mode: zero-API-key paired Gemini Web window vs direct API / local / CLI backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    GeminiWeb,
    Direct,
}

impl AppMode {
    fn as_str(self) -> &'static str {
        match self {
            AppMode::GeminiWeb => "web",
            AppMode::Direct => "direct",
        }
    }

    fn from_code(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "web" | "gemini-web" | "gemini_web" => Some(AppMode::GeminiWeb),
            "direct" => Some(AppMode::Direct),
            _ => None,
        }
    }
}

/// Persisted lightweight key-value user preferences stored in local app data.
#[derive(Clone)]
pub struct AppSettings {
    pub lang: Option<Lang>,
    pub theme_mode: ThemeMode,
    pub app_mode: Option<AppMode>,
    pub web_auto_focus: bool,
    pub backend_kind: Option<BackendKind>,
    pub model_id: String,
    pub hotkey_spec: String,
    pub hotkey_enabled: bool,
    pub fallback_enabled: bool,
    pub enter_to_send: bool,
    pub auto_edit: bool,
    pub secret_guard_enabled: bool,
    pub fullscreen_auto_yield: bool,
    pub allow_explicit_external_files: bool,
    pub allowed_roots: Vec<PathBuf>,
    pub gemini_api_key: Option<String>,
    pub local_base_url: String,
    pub local_model: String,
    pub local_api_key: Option<String>,
    pub workspace_root: Option<PathBuf>,
    pub window_width: Option<f32>,
    pub window_height: Option<f32>,
    pub window_maximized: bool,
}

impl std::fmt::Debug for AppSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppSettings")
            .field("lang", &self.lang)
            .field("theme_mode", &self.theme_mode)
            .field("app_mode", &self.app_mode)
            .field("web_auto_focus", &self.web_auto_focus)
            .field("backend_kind", &self.backend_kind)
            .field("model_id", &self.model_id)
            .field("hotkey_spec", &self.hotkey_spec)
            .field("hotkey_enabled", &self.hotkey_enabled)
            .field("fallback_enabled", &self.fallback_enabled)
            .field("enter_to_send", &self.enter_to_send)
            .field("auto_edit", &self.auto_edit)
            .field("secret_guard_enabled", &self.secret_guard_enabled)
            .field("fullscreen_auto_yield", &self.fullscreen_auto_yield)
            .field(
                "allow_explicit_external_files",
                &self.allow_explicit_external_files,
            )
            .field("allowed_roots", &self.allowed_roots)
            .field(
                "gemini_api_key",
                &self.gemini_api_key.as_ref().map(|_| "[REDACTED]"),
            )
            .field("local_base_url", &self.local_base_url)
            .field("local_model", &self.local_model)
            .field(
                "local_api_key",
                &self.local_api_key.as_ref().map(|_| "[REDACTED]"),
            )
            .field("workspace_root", &self.workspace_root)
            .field("window_width", &self.window_width)
            .field("window_height", &self.window_height)
            .field("window_maximized", &self.window_maximized)
            .finish()
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        let local = OpenAiCompatConfig::default();
        Self {
            lang: None,
            theme_mode: ThemeMode::Dark,
            app_mode: None,
            web_auto_focus: true,
            backend_kind: None,
            model_id: "gemini-2.5-pro".to_string(),
            hotkey_spec: DEFAULT_HOTKEY_SPEC.to_string(),
            hotkey_enabled: true,
            fallback_enabled: true,
            enter_to_send: true,
            auto_edit: false,
            secret_guard_enabled: true,
            fullscreen_auto_yield: true,
            allow_explicit_external_files: true,
            allowed_roots: Vec::new(),
            gemini_api_key: None,
            local_base_url: local.base_url,
            local_model: local.model,
            local_api_key: local.api_key,
            workspace_root: None,
            window_width: None,
            window_height: None,
            window_maximized: false,
        }
    }
}

impl AppSettings {
    pub fn config_path() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        let base = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        #[cfg(not(target_os = "windows"))]
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty() && p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));

        base.map(|b| b.join("gemini-dock").join("settings.conf"))
    }

    pub fn exists() -> bool {
        Self::config_path().is_some_and(|p| p.is_file())
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        match std::fs::read_to_string(path) {
            Ok(raw) => Self::parse(&raw),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        static SAVE_COUNTER: AtomicU64 = AtomicU64::new(0);
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        let payload = self.serialize();
        let n = SAVE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_name = format!("settings.{}.{n}.tmp", std::process::id());
        let tmp_path = path.with_file_name(tmp_name);
        if write_private_file(&tmp_path, payload.as_bytes()).is_ok()
            && std::fs::rename(&tmp_path, &path).is_err()
        {
            // Fallback on Windows when destination exists and rename fails
            let _ = std::fs::copy(&tmp_path, &path);
            let _ = std::fs::remove_file(&tmp_path);
        }
    }

    fn serialize(&self) -> String {
        let mut lines = Vec::new();
        if let Some(l) = self.lang {
            lines.push(format!("lang={}", l.code()));
        }
        lines.push(format!("theme={}", self.theme_mode.as_str()));
        if let Some(mode) = self.app_mode {
            lines.push(format!("app_mode={}", mode.as_str()));
        }
        lines.push(format!("web_auto_focus={}", self.web_auto_focus));
        if let Some(bk) = self.backend_kind {
            let tag = match bk {
                BackendKind::GeminiCli => "gemini",
                BackendKind::AntigravityCli => "agy",
                BackendKind::LocalOpenAi => "local",
            };
            lines.push(format!("backend={tag}"));
        }
        lines.push(format!("model_id={}", sanitize_val(&self.model_id)));
        if self.hotkey_enabled {
            lines.push(format!("hotkey={}", sanitize_val(&self.hotkey_spec)));
            lines.push("hotkey_enabled=true".to_string());
        } else {
            lines.push("hotkey=none".to_string());
            lines.push("hotkey_enabled=false".to_string());
        }
        lines.push(format!("fallback={}", self.fallback_enabled));
        lines.push(format!("enter_to_send={}", self.enter_to_send));
        lines.push(format!("auto_edit={}", self.auto_edit));
        lines.push(format!("secret_guard={}", self.secret_guard_enabled));
        lines.push(format!(
            "fullscreen_auto_yield={}",
            self.fullscreen_auto_yield
        ));
        lines.push(format!(
            "allow_external_files={}",
            self.allow_explicit_external_files
        ));
        for root in &self.allowed_roots {
            let clean = sanitize_val(&root.display().to_string());
            if !clean.is_empty() {
                lines.push(format!("allowed_root={clean}"));
            }
        }
        if let Some(ref k) = self.gemini_api_key {
            let clean = sanitize_val(k);
            if !clean.is_empty() {
                lines.push(format!("gemini_api_key={clean}"));
            }
        }
        lines.push(format!(
            "local_base_url={}",
            sanitize_val(&self.local_base_url)
        ));
        lines.push(format!("local_model={}", sanitize_val(&self.local_model)));
        if let Some(ref k) = self.local_api_key {
            let clean = sanitize_val(k);
            if !clean.is_empty() {
                lines.push(format!("local_api_key={clean}"));
            }
        }
        if let Some(ref ws) = self.workspace_root {
            lines.push(format!(
                "workspace_root={}",
                sanitize_val(&ws.display().to_string())
            ));
        }
        if let Some(w) = self.window_width {
            lines.push(format!("window_width={:.0}", w.clamp(400.0, 3840.0)));
        }
        if let Some(h) = self.window_height {
            lines.push(format!("window_height={:.0}", h.clamp(420.0, 2160.0)));
        }
        lines.push(format!("window_maximized={}", self.window_maximized));
        lines.join("\n") + "\n"
    }

    fn parse(raw: &str) -> Self {
        let mut cfg = Self::default();
        let clean_raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
        for line in clean_raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((k, v)) = trimmed.split_once('=') else {
                continue;
            };
            let val = v.trim();
            match k.trim() {
                "lang" => cfg.lang = Lang::from_code(val),
                "theme" => cfg.theme_mode = ThemeMode::from_code(val),
                "app_mode" => cfg.app_mode = AppMode::from_code(val),
                "web_auto_focus" => cfg.web_auto_focus = val != "false",
                "backend" => {
                    cfg.backend_kind = match val {
                        "gemini" => Some(BackendKind::GeminiCli),
                        "agy" => Some(BackendKind::AntigravityCli),
                        "local" => Some(BackendKind::LocalOpenAi),
                        _ => None,
                    };
                }
                "model_id" if !val.is_empty() => cfg.model_id = val.to_string(),
                "hotkey" => {
                    if val.is_empty() || val.eq_ignore_ascii_case("none") {
                        cfg.hotkey_enabled = false;
                    } else {
                        cfg.hotkey_spec = val.to_string();
                    }
                }
                "hotkey_enabled" => cfg.hotkey_enabled = val != "false",
                "fallback" => cfg.fallback_enabled = val != "false",
                "enter_to_send" => cfg.enter_to_send = val != "false",
                "auto_edit" => cfg.auto_edit = val == "true",
                "secret_guard" => cfg.secret_guard_enabled = val != "false",
                "fullscreen_auto_yield" => cfg.fullscreen_auto_yield = val != "false",
                "allow_external_files" => cfg.allow_explicit_external_files = val != "false",
                "allowed_root" if !val.is_empty() => {
                    let p = PathBuf::from(val);
                    if !cfg.allowed_roots.iter().any(|r| same_path_entry(r, &p)) {
                        cfg.allowed_roots.push(p);
                    }
                }
                "gemini_api_key" if !val.is_empty() => cfg.gemini_api_key = Some(val.to_string()),
                "local_base_url" if !val.is_empty() => cfg.local_base_url = val.to_string(),
                "local_model" if !val.is_empty() => cfg.local_model = val.to_string(),
                "local_api_key" if !val.is_empty() => cfg.local_api_key = Some(val.to_string()),
                "workspace_root" if !val.is_empty() => {
                    let p = PathBuf::from(val);
                    if p.is_dir() {
                        cfg.workspace_root = Some(p);
                    }
                }
                "window_width" => {
                    if let Ok(w) = val.parse::<f32>() {
                        if w.is_finite() && (400.0..=3840.0).contains(&w) {
                            cfg.window_width = Some(w);
                        }
                    }
                }
                "window_height" => {
                    if let Ok(h) = val.parse::<f32>() {
                        if h.is_finite() && (420.0..=2160.0).contains(&h) {
                            cfg.window_height = Some(h);
                        }
                    }
                }
                "window_maximized" => cfg.window_maximized = val == "true",
                _ => {}
            }
        }
        cfg
    }
}

/// Records which API keys were supplied by environment variables (so they are not written
/// back into `settings.conf` when the user saves an unrelated setting).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EnvKeySources {
    pub gemini_api_key: bool,
    pub local_api_key: bool,
}

fn first_env_value(get: &impl Fn(&str) -> Option<String>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| get(key).map(|v| sanitize_val(&v)).filter(|v| !v.is_empty()))
}

impl AppSettings {
    /// Applies environment-variable fallbacks for headless/CI and power-user setups:
    /// - `GEMINI_API_KEY` / `GOOGLE_API_KEY` fill `gemini_api_key` when settings has none.
    /// - `OPENAI_API_KEY` fills `local_api_key` when settings has none (for API-key protected
    ///   OpenAI-compatible endpoints; keyless local servers like Ollama need no key at all).
    /// - `GEMINI_DOCK_LOCAL_BASE_URL` / `GEMINI_DOCK_LOCAL_MODEL` override the OpenAI-compatible
    ///   endpoint and model when set.
    ///
    /// Taking a lookup closure keeps this testable without mutating process-wide environment.
    pub fn apply_env_fallbacks_with(
        &mut self,
        get: impl Fn(&str) -> Option<String>,
    ) -> EnvKeySources {
        let mut sources = EnvKeySources::default();
        if self
            .gemini_api_key
            .as_deref()
            .map(str::trim)
            .is_none_or(str::is_empty)
        {
            if let Some(key) = first_env_value(&get, &["GEMINI_API_KEY", "GOOGLE_API_KEY"]) {
                self.gemini_api_key = Some(key);
                sources.gemini_api_key = true;
            }
        }
        if self
            .local_api_key
            .as_deref()
            .map(str::trim)
            .is_none_or(str::is_empty)
        {
            if let Some(key) =
                first_env_value(&get, &["GEMINI_DOCK_LOCAL_API_KEY", "OPENAI_API_KEY"])
            {
                self.local_api_key = Some(key);
                sources.local_api_key = true;
            }
        }
        if let Some(url) = first_env_value(&get, &["GEMINI_DOCK_LOCAL_BASE_URL"]) {
            self.local_base_url = url;
        }
        if let Some(model) = first_env_value(&get, &["GEMINI_DOCK_LOCAL_MODEL"]) {
            self.local_model = model;
        }
        sources
    }
}

fn sanitize_val(raw: &str) -> String {
    raw.replace(['\r', '\n'], " ").trim().to_string()
}

fn user_home_dir() -> Option<PathBuf> {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OverlayKind {
    None,
    Search,
    SkillsMcp,
    Settings(SettingsTab),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchTab {
    Conversations,
    FileNames,
    FileContents,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SkillsTab {
    Skills,
    Rules,
    Workflows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum WorkflowKind {
    Goal,
    Swarm,
    Boost,
    Plan,
    GrillMe,
    Review,
    Fix,
}

impl WorkflowKind {
    const ALL: [WorkflowKind; 7] = [
        WorkflowKind::Goal,
        WorkflowKind::Swarm,
        WorkflowKind::Boost,
        WorkflowKind::Plan,
        WorkflowKind::GrillMe,
        WorkflowKind::Review,
        WorkflowKind::Fix,
    ];

    const fn cmd(self) -> &'static str {
        match self {
            WorkflowKind::Goal => "/goal",
            WorkflowKind::Swarm => "/swarm",
            WorkflowKind::Boost => "/boost",
            WorkflowKind::Plan => "/plan",
            WorkflowKind::GrillMe => "/grill-me",
            WorkflowKind::Review => "/review",
            WorkflowKind::Fix => "/fix",
        }
    }

    fn from_cmd(token: &str) -> Option<Self> {
        match token {
            "/goal" => Some(WorkflowKind::Goal),
            "/swarm" => Some(WorkflowKind::Swarm),
            "/boost" => Some(WorkflowKind::Boost),
            "/plan" => Some(WorkflowKind::Plan),
            "/grill-me" => Some(WorkflowKind::GrillMe),
            "/review" => Some(WorkflowKind::Review),
            "/fix" => Some(WorkflowKind::Fix),
            _ => None,
        }
    }

    fn desc(self, s: &Strings) -> &'static str {
        match self {
            WorkflowKind::Goal => s.slash_goal_desc,
            WorkflowKind::Swarm => s.slash_swarm_desc,
            WorkflowKind::Boost => s.slash_boost_desc,
            WorkflowKind::Plan => s.slash_plan_desc,
            WorkflowKind::GrillMe => s.slash_grill_desc,
            WorkflowKind::Review => s.slash_review_desc,
            WorkflowKind::Fix => s.slash_fix_desc,
        }
    }

    const fn directive(self) -> &'static str {
        match self {
            WorkflowKind::Goal => concat!(
                "Work thoroughly end-to-end until the full goal is completely achieved ",
                "and verified with concrete checks before stopping."
            ),
            WorkflowKind::Swarm => "Split the task into dynamic parallel subtasks.",
            WorkflowKind::Boost => concat!(
                "Think systematically through architecture, invariants, edge cases, ",
                "and verification before giving a concise, concrete answer."
            ),
            WorkflowKind::Plan => concat!(
                "Draft a clear, step-by-step implementation and verification plan ",
                "before editing any files. Highlight risks and affected files."
            ),
            WorkflowKind::GrillMe => concat!(
                "Ask sharp, clarifying design questions ONE AT A TIME to stress-test ",
                "requirements, edge cases, and trade-offs. Wait for my answer after each."
            ),
            WorkflowKind::Review => concat!(
                "Review the attached git diff and workspace changes for bugs, security ",
                "issues, regressions, and maintainability improvements."
            ),
            WorkflowKind::Fix => concat!(
                "Diagnose the root cause from the attached error logs and diff, ",
                "and propose a minimal, verified patch."
            ),
        }
    }
}

enum ModelPickerAction {
    SelectModel(&'static str),
    OpenBackendSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Appearance,
    Account,
    Shortcuts,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FolderPickTarget {
    Workspace,
    AllowedRoot,
}

#[derive(Debug, Clone, Default)]
enum InstallState {
    #[default]
    Idle,
    Installing,
    Installed,
    NodeRequired,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InspectorTab {
    Diff,
    Terminal,
}

#[derive(Clone)]
struct AttachmentChip {
    label: String,
    path: Option<PathBuf>,
    inline_text: Option<String>,
    texture: Option<TextureHandle>,
    is_temp_clipboard: bool,
}

#[derive(Debug, Clone)]
enum PopupItem {
    File(String),
    Skill {
        name: String,
        desc: String,
        origin: String,
        slash_trigger: bool,
    },
    Special(&'static str, &'static str),
    Slash(&'static str, &'static str),
}

#[allow(clippy::enum_variant_names)]
enum BgResult {
    SearchDone {
        seq: u64,
        history: Vec<HistoryHit>,
        filenames: Vec<FileHit>,
        files: Vec<FileHit>,
    },
    WorkspaceEntriesLoaded {
        root: PathBuf,
        entries: Vec<WorkspaceFileEntry>,
    },
    GitDiffDone {
        diff: String,
    },
    AutoEditDiffDone {
        worker_id: usize,
        diff: String,
    },
    WorkflowDispatchDone {
        prompt: String,
        workflows: Vec<WorkflowKind>,
        chip_label: Option<String>,
        chip_text: Option<String>,
    },
    ErrorSnapDone {
        bundle: String,
        is_empty: bool,
    },
    ShellDone {
        cmd: String,
        result: Result<ToolOutput, String>,
    },
    BackendTestDone {
        kind: BackendKind,
        installed: bool,
        ok: bool,
        detail: String,
        auth_status: Option<GeminiAuthStatus>,
    },
    ApiKeyTestDone {
        ok: bool,
        detail: String,
    },
    AuthPollDone {
        cli_ok: bool,
        auth_status: GeminiAuthStatus,
    },
    FolderPicked {
        target: FolderPickTarget,
        result: Result<Option<PathBuf>, String>,
    },
    FilePicked {
        result: Result<Option<PathBuf>, String>,
    },
    GeminiInstallDone {
        ok: bool,
        node_missing: bool,
        cancelled: bool,
        detail: String,
    },
    BrowserDetected {
        name: Option<String>,
    },
    WebLaunchDone {
        result: Result<LaunchSnapResult, String>,
        auto_copied: bool,
    },
}

#[derive(Debug, Clone, Default)]
enum ConnTestState {
    #[default]
    Idle,
    Testing,
    Ok(String),
    Failed(String),
}

enum ChatAction {
    CopyText { msg_idx: usize, text: String },
    CopyHandoff { msg_idx: usize },
    RetryFrom(usize),
    UndoCheckpoint,
    StopActive,
    AllowShell(String),
    DenyShell,
    WebRecordReply,
    WebRecopyLast,
    WebFocusWindow,
    Toast(String),
}

pub struct GeminiDockApp {
    rt: Arc<Runtime>,
    egui_ctx: egui::Context,
    workspace_root: PathBuf,
    workspace_input: String,
    allowed_roots: Vec<PathBuf>,
    allow_explicit_external_files: bool,
    security_guard: SecurityGuard,
    lang: Lang,
    theme_mode: ThemeMode,
    app_mode: AppMode,
    web_auto_focus: bool,
    detected_browser_name: Option<String>,
    cached_web_window: Option<WebWindowHandle>,
    embedded_web: Option<EmbeddedGeminiWeb>,
    embedded_web_error: Option<String>,
    embedded_web_init_attempted: bool,
    last_web_bundle: Option<String>,
    onboarding_direct_expanded: bool,
    backend_kind: BackendKind,
    model_id: String,
    gemini_api_key: Option<String>,
    gemini_api_key_input: String,
    gemini_api_key_from_env: bool,
    local_config: OpenAiCompatConfig,
    local_api_key_input: String,
    local_api_key_from_env: bool,
    fallback_chain: QuotaFallbackChain,
    enter_to_send: bool,
    auto_edit: bool,
    secret_guard_enabled: bool,
    fullscreen_auto_yield: bool,

    show_onboarding: bool,
    sidebar_collapsed: bool,
    swarm_active_session: bool,
    native_hwnd: Option<isize>,
    win_chrome_applied: bool,
    win11_native_border: bool,
    last_chrome_maximized: bool,
    pre_dock_rect: Option<(Pos2, Vec2)>,
    last_known_outer_pos: Option<Pos2>,
    last_known_inner_size: Option<Vec2>,
    window_width_saved: Option<f32>,
    window_height_saved: Option<f32>,
    window_maximized_saved: bool,
    window_resize_dirty_since: Option<Instant>,
    workspace_is_unsafe_cwd: bool,
    folder_picker_busy: bool,

    gemini_cli_ok: bool,
    gemini_auth_status: GeminiAuthStatus,
    agy_cli_ok: bool,
    gemini_install_state: InstallState,
    gemini_install_cancel: Arc<AtomicBool>,
    gemini_signin_hint_shown: bool,
    gemini_signin_polling: bool,
    last_auth_poll: Instant,
    other_backends_expanded: bool,
    api_key_test: ConnTestState,
    gemini_test: ConnTestState,
    agy_test: ConnTestState,
    local_test: ConnTestState,

    swarm: SwarmOrchestrator,
    tools: Option<Arc<ToolRegistry>>,
    agent_rules: Vec<AgentRuleEntry>,
    enabled_rule_paths: HashSet<PathBuf>,
    pinned_skills: Vec<String>,
    active_workflows: Vec<WorkflowKind>,
    skills: SkillLoader,
    mcp: McpRegistry,
    store: Option<SessionStore>,
    saved_sessions: Vec<SessionRecord>,
    workspace_entries: Vec<WorkspaceFileEntry>,

    event_tx: mpsc::Sender<(usize, StreamEvent)>,
    event_rx: mpsc::Receiver<(usize, StreamEvent)>,
    bg_tx: std_mpsc::Sender<BgResult>,
    bg_rx: std_mpsc::Receiver<BgResult>,

    overlay: OverlayKind,
    show_inspector: bool,
    inspector_tab: InspectorTab,
    always_on_top: bool,
    fullscreen_yielded: bool,
    last_fullscreen_check: Instant,
    docked_right: bool,
    is_maximized: bool,
    window_minimized: Arc<AtomicBool>,
    window_focused: Arc<AtomicBool>,

    hotkey_spec: String,
    hotkey_enabled: bool,
    hotkey_error: Option<String>,
    hotkey_handle: Option<GlobalHotkeyHandle>,
    hotkey_listener: Option<HotkeyListener>,

    input: String,
    composer_focused_last_frame: bool,
    composer_needs_focus: bool,
    ime_composing: bool,
    ime_committed_this_frame: bool,
    term_cmd: String,
    term_running: bool,
    chips: Vec<AttachmentChip>,
    temp_clipboard_files: Vec<PathBuf>,
    popup_selected: usize,
    last_popup_query: String,

    pending_secret_hits: Vec<SecretMatch>,
    pending_secret_prompt: Option<String>,
    pending_secret_workflows: Vec<WorkflowKind>,
    pending_secret_skip_async_fetch: bool,

    skills_tab: SkillsTab,
    creating_skill_inline: bool,
    new_skill_name_input: String,
    creating_skill_needs_focus: bool,
    creating_rule_inline: bool,
    new_rule_name_input: String,
    creating_rule_needs_focus: bool,
    pending_delete_skill_path: Option<PathBuf>,
    pending_delete_rule_path: Option<PathBuf>,
    search_tab: SearchTab,
    search_query: String,
    search_needs_focus: bool,
    search_selected: usize,
    search_seq: u64,
    search_in_flight: bool,
    search_cancel: Arc<AtomicBool>,
    search_history_hits: Vec<HistoryHit>,
    search_filename_hits: Vec<FileHit>,
    search_file_hits: Vec<FileHit>,
    last_overlay_sheet_rect: Rect,

    copied_msg_idx: Option<(usize, f64)>,
    toast: Option<(String, Instant)>,

    // Headless-safe self-screenshot mode (0% desktop exposure)
    screenshot_mode: bool,
    screenshot_embedded_web_demo: bool,
    screenshot_out: Option<PathBuf>,
    screenshot_frames: u32,
    screenshot_requested: bool,
}

impl Drop for GeminiDockApp {
    fn drop(&mut self) {
        self.gemini_install_cancel.store(true, Ordering::SeqCst);
        if self.window_resize_dirty_since.is_some()
            && !self.show_onboarding
            && self.screenshot_out.is_none()
        {
            self.persist_settings();
        }
        if let Some(ref listener) = self.hotkey_listener {
            listener.stop();
        }
        for p in self.temp_clipboard_files.drain(..) {
            let _ = std::fs::remove_file(p);
        }
    }
}

impl GeminiDockApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        opts: LaunchOptions,
        mut saved: AppSettings,
        native_hwnd: Option<isize>,
        chrome_status: WinChromeStatus,
    ) -> Self {
        let env_key_sources = saved.apply_env_fallbacks_with(|key| std::env::var(key).ok());
        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("tokio runtime"),
        );

        let (workspace_root, workspace_is_unsafe_cwd) =
            if let Some(saved_ws) = saved.workspace_root.clone().filter(|p| p.is_dir()) {
                (saved_ws, false)
            } else {
                let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                if is_unsafe_workspace_dir(&cwd) {
                    let safe_fallback = dirs::document_dir()
                        .filter(|p| p.is_dir())
                        .or_else(user_home_dir)
                        .unwrap_or_else(|| PathBuf::from("."));
                    (safe_fallback, true)
                } else {
                    (cwd, false)
                }
            };
        let workspace_input = workspace_root.display().to_string();

        let lang = opts
            .screenshot_lang
            .or(saved.lang)
            .unwrap_or_else(Lang::detect_system);
        let theme_mode = opts.screenshot_theme.unwrap_or(saved.theme_mode);
        let app_mode = resolve_initial_app_mode(&saved);
        let web_auto_focus = saved.web_auto_focus;
        let onboarding_direct_expanded = app_mode == AppMode::Direct;

        let gemini_cli_ok = resolved_gemini_path().is_some();
        let gemini_auth_status = probe_gemini_auth_status(saved.gemini_api_key.as_deref());
        let agy_cli_ok = resolved_agy_path().is_some();

        let (backend_kind, model_id) = resolve_initial_backend_and_model(
            &saved,
            gemini_cli_ok,
            agy_cli_ok,
            saved
                .gemini_api_key
                .as_deref()
                .is_some_and(|k| !k.trim().is_empty()),
        );

        let allowed_roots = saved.allowed_roots.clone();
        let allow_explicit_external_files = saved.allow_explicit_external_files;
        let mut security_guard =
            SecurityGuard::with_allowed_roots(workspace_root.clone(), allowed_roots.clone());
        security_guard.set_allow_explicit_external(allow_explicit_external_files);
        let tools = Some(Arc::new(ToolRegistry::with_guard(
            workspace_root.clone(),
            security_guard.clone(),
        )));
        let home_dir = user_home_dir();
        let agent_rules = if workspace_is_unsafe_cwd {
            Vec::new()
        } else {
            discover_agent_rules(&workspace_root, home_dir.as_deref())
        };
        let enabled_rule_paths: HashSet<PathBuf> =
            agent_rules.iter().map(|r| r.path.clone()).collect();
        let mut skills = SkillLoader::new();
        if !workspace_is_unsafe_cwd {
            skills.scan_default_roots(&workspace_root, None);
        }
        let mut mcp = McpRegistry::new();
        if !workspace_is_unsafe_cwd {
            mcp.scan_default_configs(&workspace_root);
        }

        let store = SessionStore::open_default().ok();
        let saved_sessions = store
            .as_ref()
            .and_then(|s| s.list_recent_sessions(40).ok())
            .unwrap_or_default();

        let (event_tx, event_rx) = SwarmOrchestrator::event_channel();
        let (bg_tx, bg_rx) = std_mpsc::channel();

        let window_minimized = Arc::new(AtomicBool::new(false));
        let window_focused = Arc::new(AtomicBool::new(true));

        let hotkey_spec = saved.hotkey_spec.clone();
        let hotkey_enabled = saved.hotkey_enabled;
        let mut hotkey_error = None;
        let mut hotkey_handle = None;
        let mut hotkey_listener = None;
        if opts.screenshot_out.is_none()
            && hotkey_enabled
            && !hotkey_spec.trim().is_empty()
            && !hotkey_spec.trim().eq_ignore_ascii_case("none")
        {
            match GlobalHotkeyHandle::register(&hotkey_spec) {
                Ok(handle) => {
                    let id = handle.hotkey_id();
                    let ctx_cb = cc.egui_ctx.clone();
                    let min_flag = Arc::clone(&window_minimized);
                    let focus_flag = Arc::clone(&window_focused);
                    let listener = spawn_hotkey_listener(id, move || {
                        let is_min = min_flag.load(Ordering::SeqCst);
                        let is_foc = focus_flag.load(Ordering::SeqCst);
                        if is_min || !is_foc {
                            ctx_cb.send_viewport_cmd(ViewportCommand::Visible(true));
                            ctx_cb.send_viewport_cmd(ViewportCommand::Minimized(false));
                            ctx_cb.send_viewport_cmd(ViewportCommand::Focus);
                            min_flag.store(false, Ordering::SeqCst);
                            focus_flag.store(true, Ordering::SeqCst);
                        } else {
                            ctx_cb.send_viewport_cmd(ViewportCommand::Minimized(true));
                            min_flag.store(true, Ordering::SeqCst);
                            focus_flag.store(false, Ordering::SeqCst);
                        }
                        ctx_cb.request_repaint();
                    });
                    hotkey_handle = Some(handle);
                    hotkey_listener = Some(listener);
                }
                Err(e) => {
                    hotkey_error = Some(e.to_string());
                }
            }
        }

        let local_api_key_input = saved.local_api_key.clone().unwrap_or_default();
        let gemini_api_key_input = saved.gemini_api_key.clone().unwrap_or_default();
        let allow_local_fb = saved.backend_kind == Some(BackendKind::LocalOpenAi)
            || is_custom_local_url(&saved.local_base_url);
        let local_config = OpenAiCompatConfig {
            base_url: saved.local_base_url,
            model: saved.local_model,
            api_key: saved.local_api_key,
        };
        let fallback_chain = QuotaFallbackChain {
            enabled: saved.fallback_enabled,
            allow_local_fallback: allow_local_fb,
            ..Default::default()
        };
        let other_backends_expanded = matches!(
            backend_kind,
            BackendKind::LocalOpenAi | BackendKind::AntigravityCli
        );

        let show_onboarding = match opts.screenshot_state.as_deref() {
            Some("onboarding") => true,
            Some(_) => false,
            None => !AppSettings::exists(),
        };

        let mut app = Self {
            rt,
            egui_ctx: cc.egui_ctx.clone(),
            workspace_root,
            workspace_input,
            allowed_roots,
            allow_explicit_external_files,
            security_guard,
            lang,
            theme_mode,
            app_mode,
            web_auto_focus,
            detected_browser_name: None,
            cached_web_window: None,
            embedded_web: None,
            embedded_web_error: None,
            embedded_web_init_attempted: false,
            last_web_bundle: None,
            onboarding_direct_expanded,
            backend_kind,
            model_id,
            gemini_api_key: saved.gemini_api_key,
            gemini_api_key_input,
            gemini_api_key_from_env: env_key_sources.gemini_api_key,
            local_config,
            local_api_key_input,
            local_api_key_from_env: env_key_sources.local_api_key,
            fallback_chain,
            enter_to_send: saved.enter_to_send,
            auto_edit: saved.auto_edit,
            secret_guard_enabled: saved.secret_guard_enabled,
            fullscreen_auto_yield: saved.fullscreen_auto_yield,
            show_onboarding,
            sidebar_collapsed: false,
            swarm_active_session: false,
            native_hwnd,
            win_chrome_applied: chrome_status.applied,
            win11_native_border: chrome_status.native_dwm_border,
            last_chrome_maximized: saved.window_maximized,
            pre_dock_rect: None,
            last_known_outer_pos: None,
            last_known_inner_size: None,
            window_width_saved: saved.window_width,
            window_height_saved: saved.window_height,
            window_maximized_saved: saved.window_maximized,
            window_resize_dirty_since: None,
            workspace_is_unsafe_cwd,
            folder_picker_busy: false,
            gemini_cli_ok,
            gemini_auth_status,
            agy_cli_ok,
            gemini_install_state: InstallState::Idle,
            gemini_install_cancel: Arc::new(AtomicBool::new(false)),
            gemini_signin_hint_shown: false,
            gemini_signin_polling: false,
            last_auth_poll: Instant::now(),
            other_backends_expanded,
            api_key_test: ConnTestState::Idle,
            gemini_test: ConnTestState::Idle,
            agy_test: ConnTestState::Idle,
            local_test: ConnTestState::Idle,
            swarm: SwarmOrchestrator::new(DEFAULT_CONTEXT_LIMIT),
            tools,
            agent_rules,
            enabled_rule_paths,
            pinned_skills: Vec::new(),
            active_workflows: Vec::new(),
            skills,
            mcp,
            store,
            saved_sessions,
            workspace_entries: Vec::new(),
            event_tx,
            event_rx,
            bg_tx,
            bg_rx,
            overlay: OverlayKind::None,
            show_inspector: false,
            inspector_tab: InspectorTab::Diff,
            always_on_top: false,
            fullscreen_yielded: false,
            last_fullscreen_check: Instant::now(),
            docked_right: false,
            is_maximized: saved.window_maximized,
            window_minimized,
            window_focused,
            hotkey_spec,
            hotkey_enabled,
            hotkey_error,
            hotkey_handle,
            hotkey_listener,
            input: String::new(),
            composer_focused_last_frame: false,
            composer_needs_focus: false,
            ime_composing: false,
            ime_committed_this_frame: false,
            term_cmd: String::new(),
            term_running: false,
            chips: Vec::new(),
            temp_clipboard_files: Vec::new(),
            popup_selected: 0,
            last_popup_query: String::new(),
            pending_secret_hits: Vec::new(),
            pending_secret_prompt: None,
            pending_secret_workflows: Vec::new(),
            pending_secret_skip_async_fetch: false,
            skills_tab: SkillsTab::Skills,
            creating_skill_inline: false,
            new_skill_name_input: String::new(),
            creating_skill_needs_focus: false,
            creating_rule_inline: false,
            new_rule_name_input: String::new(),
            creating_rule_needs_focus: false,
            pending_delete_skill_path: None,
            pending_delete_rule_path: None,
            search_tab: SearchTab::Conversations,
            search_query: String::new(),
            search_needs_focus: false,
            search_selected: 0,
            search_seq: 0,
            search_in_flight: false,
            search_cancel: Arc::new(AtomicBool::new(false)),
            search_history_hits: Vec::new(),
            search_filename_hits: Vec::new(),
            search_file_hits: Vec::new(),
            last_overlay_sheet_rect: Rect::NOTHING,
            copied_msg_idx: None,
            toast: None,
            screenshot_mode: opts.screenshot_out.is_some() || opts.screenshot_state.is_some(),
            screenshot_embedded_web_demo: false,
            screenshot_out: opts.screenshot_out,
            screenshot_frames: 0,
            screenshot_requested: false,
        };

        if let Some(ref state) = opts.screenshot_state {
            app.apply_screenshot_demo_state(&cc.egui_ctx, state);
        } else {
            if !app.workspace_is_unsafe_cwd {
                app.trigger_workspace_entries_refresh();
            }
            let tx = app.bg_tx.clone();
            let ctx_probe = cc.egui_ctx.clone();
            app.rt.spawn_blocking(move || {
                let name = detect_chromium_browser(None).map(|b| b.display_name);
                let _ = tx.send(BgResult::BrowserDetected { name });
                ctx_probe.request_repaint();
            });
        }

        app
    }

    fn seed_demo_rules_and_skills(&mut self) {
        if self.agent_rules.is_empty() {
            let demo_path = PathBuf::from("~/projects/gemini-dock/AGENTS.md");
            self.agent_rules.push(AgentRuleEntry {
                filename: "AGENTS.md".into(),
                path: demo_path.clone(),
                source: "Project".into(),
                content: "Follow Rust formatting, strict clippy, and unit test hygiene.".into(),
            });
            self.enabled_rule_paths.insert(demo_path);
        }
        if self.skills.skills().is_empty() {
            let demo_skills = [
                ("rust-review", "Strict safety & perf review", "Gemini"),
                (
                    "antigravity-plan",
                    "Architecture & rollout checklist",
                    "Antigravity",
                ),
                (
                    "claude-pr-audit",
                    "Diff risk & test coverage audit",
                    "Claude",
                ),
            ];
            for (name, desc, origin) in demo_skills {
                self.inject_demo_skill(name, desc, origin);
            }
        }
    }

    fn seed_demo_sessions(&mut self, mark_first_active: bool) {
        let s = tr(self.lang);
        let ws_main = "~/projects/gemini-dock";
        let ws_other = "~/projects/rust-cli";
        self.saved_sessions = vec![
            SessionRecord {
                id: 1,
                project_path: ws_main.to_string(),
                workspace_root: ws_main.to_string(),
                title: s.demo_search_session_title.to_string(),
                updated_at: "2026-12-08 14:20".to_string(),
            },
            SessionRecord {
                id: 2,
                project_path: ws_main.to_string(),
                workspace_root: ws_main.to_string(),
                title: s.card_review_title.to_string(),
                updated_at: "2026-12-08 11:05".to_string(),
            },
            SessionRecord {
                id: 3,
                project_path: ws_other.to_string(),
                workspace_root: ws_other.to_string(),
                title: s.card_folder_title.to_string(),
                updated_at: "2026-12-07 19:40".to_string(),
            },
        ];
        if mark_first_active {
            self.swarm.active_worker_mut().session_db_id = Some(1);
        }
    }

    fn apply_screenshot_demo_state(&mut self, ctx: &egui::Context, state: &str) {
        self.gemini_cli_ok = true;
        self.gemini_auth_status = GeminiAuthStatus::Configured;
        self.agy_cli_ok = true;
        self.backend_kind = BackendKind::GeminiCli;
        self.model_id = "gemini-2.5-pro".to_string();
        self.workspace_input = "~/projects/gemini-dock".to_string();
        self.detected_browser_name = Some("Chrome".to_string());
        let s = tr(self.lang);

        match state {
            "onboarding" => {
                self.show_onboarding = true;
                self.app_mode = AppMode::GeminiWeb;
                self.onboarding_direct_expanded = false;
                self.gemini_cli_ok = false;
                self.gemini_auth_status = GeminiAuthStatus::Missing;
                self.agy_cli_ok = false;
                self.overlay = OverlayKind::None;
                self.show_inspector = false;
            }
            "welcome" => {
                self.show_onboarding = false;
                self.app_mode = AppMode::GeminiWeb;
                self.overlay = OverlayKind::None;
                self.show_inspector = false;
                self.seed_demo_rules_and_skills();
                self.seed_demo_sessions(false);
            }
            "embedded-web" => {
                self.show_onboarding = false;
                self.app_mode = AppMode::GeminiWeb;
                self.screenshot_embedded_web_demo = true;
                self.overlay = OverlayKind::None;
                self.show_inspector = false;
                self.seed_demo_rules_and_skills();
                self.seed_demo_sessions(true);
                if let Some(first_key) = self.skills.skills().first().map(skill_pin_key) {
                    if !self.pinned_skills.contains(&first_key) {
                        self.pinned_skills.push(first_key);
                    }
                }
                self.active_workflows = vec![WorkflowKind::Plan];
            }
            "web-chat" => {
                self.show_onboarding = false;
                self.app_mode = AppMode::GeminiWeb;
                self.overlay = OverlayKind::None;
                self.show_inspector = false;
                self.seed_demo_rules_and_skills();
                self.seed_demo_sessions(true);
                if let Some(first_key) = self.skills.skills().first().map(skill_pin_key) {
                    if !self.pinned_skills.contains(&first_key) {
                        self.pinned_skills.push(first_key);
                    }
                }
                let w = self.swarm.active_worker_mut();
                w.messages.push(ChatMessage::user(s.demo_chat_user));
                w.messages
                    .push(ChatMessage::assistant(s.demo_chat_assistant));
                self.last_web_bundle = Some(s.demo_chat_user.to_string());
            }
            "chat" | "sidebar" => {
                self.show_onboarding = false;
                self.app_mode = AppMode::Direct;
                self.overlay = OverlayKind::None;
                self.show_inspector = false;
                self.seed_demo_rules_and_skills();
                self.seed_demo_sessions(true);
                if state == "sidebar" {
                    self.docked_right = true;
                }
                let w = self.swarm.active_worker_mut();
                w.messages.push(ChatMessage::user(s.demo_chat_user));
                w.messages
                    .push(ChatMessage::assistant(s.demo_chat_assistant));
            }
            "skills" => {
                self.show_onboarding = false;
                self.overlay = OverlayKind::SkillsMcp;
                self.seed_demo_rules_and_skills();
                self.seed_demo_sessions(true);
                let pin_keys: Vec<String> = self
                    .skills
                    .skills()
                    .iter()
                    .take(2)
                    .map(skill_pin_key)
                    .collect();
                for key in pin_keys {
                    if !self.pinned_skills.contains(&key) {
                        self.pinned_skills.push(key);
                    }
                }
                let w = self.swarm.active_worker_mut();
                w.messages.push(ChatMessage::user(s.demo_chat_user));
                w.messages
                    .push(ChatMessage::assistant(s.demo_chat_assistant));
                let thumb = make_demo_thumbnail(ctx);
                self.chips.push(AttachmentChip {
                    label: "screenshot.png".to_string(),
                    path: None,
                    inline_text: None,
                    texture: Some(thumb),
                    is_temp_clipboard: false,
                });
            }
            "diff" => {
                self.show_onboarding = false;
                self.show_inspector = true;
                self.inspector_tab = InspectorTab::Diff;
                let w = self.swarm.active_worker_mut();
                w.messages.push(ChatMessage::user(s.demo_diff_user));
                w.messages
                    .push(ChatMessage::assistant(s.demo_diff_assistant));
                w.last_diff = Some(DiffPreview {
                    path: "crates/dock-core/src/security.rs".into(),
                    reason: s.demo_diff_reason.into(),
                    unified_diff: "@@ -42,0 +43,9 @@\n\
+pub fn mask_secrets(text: &str) -> String {\n\
+    let mut out = text.to_string();\n\
+    for (kind, re) in secret_patterns() {\n\
+        let tag = format!(\"[REDACTED:{kind}]\");\n\
+        out = re.replace_all(&out, tag.as_str()).into_owned();\n\
+    }\n\
+    out\n\
+}"
                    .into(),
                });
                w.context_mgr.record_usage(28_400, 4_200);
            }
            "search" => {
                self.show_onboarding = false;
                self.seed_demo_sessions(true);
                let w = self.swarm.active_worker_mut();
                w.messages.push(ChatMessage::user(s.demo_chat_user));
                w.messages
                    .push(ChatMessage::assistant(s.demo_chat_assistant));
                self.overlay = OverlayKind::Search;
                self.search_query = "mask_secrets".into();
                self.search_history_hits = vec![HistoryHit {
                    session_id: 1,
                    session_title: s.demo_search_session_title.into(),
                    role: "assistant".into(),
                    snippet: s.demo_search_snippet.into(),
                }];
                self.search_file_hits = vec![
                    FileHit {
                        rel_path: "crates/dock-core/src/security.rs".into(),
                        line_no: 43,
                        preview: "pub fn mask_secrets(text: &str) -> String {".into(),
                    },
                    FileHit {
                        rel_path: "crates/dock-ui/src/app.rs".into(),
                        line_no: 512,
                        preview: "let masked = SecurityGuard::mask_secrets(&prompt);".into(),
                    },
                ];
            }
            "settings" => {
                self.show_onboarding = false;
                self.allowed_roots = vec![PathBuf::from("C:/Users/dev/Documents")];
                self.sync_security_guard();
                self.overlay = OverlayKind::Settings(SettingsTab::General);
            }
            "login" => {
                self.show_onboarding = false;
                self.app_mode = AppMode::GeminiWeb;
                self.gemini_auth_status = GeminiAuthStatus::Configured;
                self.gemini_test = ConnTestState::Ok("gemini 0.1.x".into());
                self.overlay = OverlayKind::Settings(SettingsTab::Account);
            }
            _ => {}
        }
    }

    fn inject_demo_skill(&mut self, name: &str, desc: &str, origin: &str) {
        let origin_root = std::env::temp_dir()
            .join("gemini-dock-demo-skills")
            .join(origin.to_ascii_lowercase());
        let dir = origin_root.join(name);
        let _ = std::fs::create_dir_all(&dir);
        let md = format!("---\nname: {name}\ndescription: {desc}\n---\n{desc}\n");
        let _ = std::fs::write(dir.join("SKILL.md"), md);
        self.skills.scan_directory_with_origin(&origin_root, origin);
    }

    fn persist_settings(&self) {
        let settings = AppSettings {
            lang: Some(self.lang),
            theme_mode: self.theme_mode,
            app_mode: Some(self.app_mode),
            web_auto_focus: self.web_auto_focus,
            backend_kind: Some(self.backend_kind),
            model_id: self.model_id.clone(),
            hotkey_spec: self.hotkey_spec.clone(),
            hotkey_enabled: self.hotkey_enabled,
            fallback_enabled: self.fallback_chain.enabled,
            enter_to_send: self.enter_to_send,
            auto_edit: self.auto_edit,
            secret_guard_enabled: self.secret_guard_enabled,
            fullscreen_auto_yield: self.fullscreen_auto_yield,
            allow_explicit_external_files: self.allow_explicit_external_files,
            allowed_roots: self.allowed_roots.clone(),
            gemini_api_key: if self.gemini_api_key_from_env {
                None
            } else {
                self.gemini_api_key.clone()
            },
            local_base_url: self.local_config.base_url.clone(),
            local_model: self.local_config.model.clone(),
            local_api_key: if self.local_api_key_from_env {
                None
            } else {
                self.local_config.api_key.clone()
            },
            workspace_root: if self.workspace_is_unsafe_cwd {
                None
            } else {
                Some(self.workspace_root.clone())
            },
            window_width: self.window_width_saved,
            window_height: self.window_height_saved,
            window_maximized: self.window_maximized_saved,
        };
        settings.save();
    }

    fn has_direct_gemini_api_key(&self) -> bool {
        self.gemini_api_key
            .as_deref()
            .is_some_and(|k| !k.trim().is_empty())
    }

    fn is_gemini_ready(&self) -> bool {
        self.has_direct_gemini_api_key()
            || (self.gemini_cli_ok
                && (self.gemini_auth_status == GeminiAuthStatus::Configured
                    || matches!(self.gemini_test, ConnTestState::Ok(_))))
    }

    fn has_connected_backend(&self) -> bool {
        let valid_api_key = self.has_direct_gemini_api_key()
            && !matches!(self.api_key_test, ConnTestState::Failed(_));
        let authed_gemini_cli = self.gemini_cli_ok
            && (self.gemini_auth_status == GeminiAuthStatus::Configured
                || matches!(self.gemini_test, ConnTestState::Ok(_)));
        let active_agy = self.agy_cli_ok && self.backend_kind == BackendKind::AntigravityCli;
        let active_local = self.backend_kind == BackendKind::LocalOpenAi
            && !self.local_config.base_url.trim().is_empty()
            && !matches!(self.local_test, ConnTestState::Failed(_));
        valid_api_key || authed_gemini_cli || active_agy || active_local
    }

    fn refresh_cli_probes(&mut self) {
        self.gemini_cli_ok = resolved_gemini_path().is_some();
        self.gemini_auth_status = probe_gemini_auth_status(self.gemini_api_key.as_deref());
        self.agy_cli_ok = resolved_agy_path().is_some();
    }

    fn clear_skills_modal_transient_state(&mut self) {
        self.creating_skill_inline = false;
        self.new_skill_name_input.clear();
        self.creating_skill_needs_focus = false;
        self.creating_rule_inline = false;
        self.new_rule_name_input.clear();
        self.creating_rule_needs_focus = false;
        self.pending_delete_skill_path = None;
        self.pending_delete_rule_path = None;
    }

    fn apply_win_chrome(&mut self) {
        if let Some(hwnd) = self.native_hwnd {
            let st =
                install_and_apply_win_chrome(hwnd, self.theme_mode.is_dark(), self.is_maximized);
            self.win_chrome_applied = st.applied;
            self.win11_native_border = st.native_dwm_border;
            self.last_chrome_maximized = self.is_maximized;
        }
    }

    /// Single source of truth: keeps `backend_kind` and `model_id` strictly synchronized.
    fn set_backend(&mut self, kind: BackendKind) {
        self.backend_kind = kind;
        self.model_id = match kind {
            BackendKind::GeminiCli => {
                if self.model_id.starts_with("gemini-") {
                    self.model_id.clone()
                } else {
                    "gemini-2.5-pro".to_string()
                }
            }
            BackendKind::AntigravityCli => "agy-default".to_string(),
            BackendKind::LocalOpenAi => "local".to_string(),
        };
        if matches!(kind, BackendKind::LocalOpenAi | BackendKind::AntigravityCli) {
            self.other_backends_expanded = true;
        }
        self.sync_fallback_local_policy();
        if !self.show_onboarding {
            self.persist_settings();
        }
    }

    fn sync_fallback_local_policy(&mut self) {
        self.fallback_chain.allow_local_fallback = self.backend_kind == BackendKind::LocalOpenAi
            || is_custom_local_url(&self.local_config.base_url);
    }

    /// Single source of truth: updates `model_id` and derives the matching `backend_kind`.
    fn set_model(&mut self, model_id: &str) {
        self.model_id = model_id.to_string();
        self.backend_kind = backend_for_model(model_id);
        self.sync_fallback_local_policy();
        if !self.show_onboarding {
            self.persist_settings();
        }
    }

    fn use_embedded_web(&self) -> bool {
        self.app_mode == AppMode::GeminiWeb
            && EmbeddedGeminiWeb::is_supported()
            && !self.screenshot_mode
            && self.embedded_web_error.is_none()
    }

    fn show_embedded_web_stage(&self) -> bool {
        if self.app_mode != AppMode::GeminiWeb {
            return false;
        }
        if self.screenshot_mode {
            return self.screenshot_embedded_web_demo;
        }
        EmbeddedGeminiWeb::is_supported() && self.embedded_web_error.is_none()
    }

    fn has_autocomplete_popup(&self) -> bool {
        !self.compute_autocomplete().2.is_empty()
    }

    fn has_blocking_overlay(&self) -> bool {
        self.show_onboarding
            || self.overlay != OverlayKind::None
            || !self.pending_secret_hits.is_empty()
            || self.swarm.active_worker().pending_approval.is_some()
            || self.has_autocomplete_popup()
            || self.window_minimized.load(Ordering::SeqCst)
    }

    fn is_webview_blocked(&self, ctx: &egui::Context) -> bool {
        self.has_blocking_overlay()
            || ctx.input(|i| !i.raw.hovered_files.is_empty())
            || ctx.memory(|m| m.any_popup_open())
    }

    fn set_app_mode(&mut self, mode: AppMode) {
        if self.app_mode != mode {
            self.app_mode = mode;
            if mode != AppMode::GeminiWeb {
                if let Some(w) = self.embedded_web.as_mut() {
                    w.set_visible(false);
                }
            }
            if !self.show_onboarding {
                self.persist_settings();
            }
        }
    }

    fn set_lang(&mut self, ctx: &egui::Context, new_lang: Lang) {
        if self.lang != new_lang {
            self.lang = new_lang;
            fonts::configure_fonts(ctx, new_lang.code());
            if !self.show_onboarding {
                self.persist_settings();
            }
        }
    }

    fn set_theme(&mut self, ctx: &egui::Context, mode: ThemeMode) {
        if self.theme_mode != mode {
            self.theme_mode = mode;
            theme::apply_theme(ctx, mode);
            self.apply_win_chrome();
            if !self.show_onboarding {
                self.persist_settings();
            }
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
        self.egui_ctx.request_repaint();
    }

    fn refresh_rules_and_skills(&mut self) {
        let prev_known: HashSet<PathBuf> =
            self.agent_rules.iter().map(|r| r.path.clone()).collect();
        let home_dir = user_home_dir();
        let discovered = discover_agent_rules(&self.workspace_root, home_dir.as_deref());
        for rule in &discovered {
            if !prev_known.contains(&rule.path) {
                self.enabled_rule_paths.insert(rule.path.clone());
            }
        }
        let valid_paths: HashSet<PathBuf> = discovered.iter().map(|r| r.path.clone()).collect();
        self.enabled_rule_paths.retain(|p| valid_paths.contains(p));
        self.agent_rules = discovered;

        self.skills.scan_default_roots(&self.workspace_root, None);
        self.mcp.scan_default_configs(&self.workspace_root);
    }

    fn sync_security_guard(&mut self) {
        let mut guard = SecurityGuard::with_allowed_roots(
            self.workspace_root.clone(),
            self.allowed_roots.clone(),
        );
        guard.set_allow_explicit_external(self.allow_explicit_external_files);
        self.security_guard = guard.clone();
        self.tools = Some(Arc::new(ToolRegistry::with_guard(
            self.workspace_root.clone(),
            guard,
        )));
    }

    fn reload_workspace(&mut self, new_root: PathBuf) {
        self.workspace_root = new_root;
        self.workspace_is_unsafe_cwd = false;
        self.workspace_input = self.workspace_root.display().to_string();
        self.sync_security_guard();
        self.refresh_rules_and_skills();
        self.workspace_entries.clear();
        self.trigger_workspace_entries_refresh();
        self.refresh_saved_sessions();
        if !self.show_onboarding {
            self.persist_settings();
        }
    }

    fn trigger_workspace_entries_refresh(&self) {
        let root = self.workspace_root.clone();
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();
        self.rt.spawn_blocking(move || {
            let entries = list_workspace_entries(&root, 250);
            let _ = tx.send(BgResult::WorkspaceEntriesLoaded { root, entries });
            ctx.request_repaint();
        });
    }

    fn refresh_saved_sessions(&mut self) {
        self.saved_sessions = self
            .store
            .as_ref()
            .and_then(|s| s.list_recent_sessions(40).ok())
            .unwrap_or_default();
    }

    fn delete_saved_session(&mut self, session_id: i64) {
        if let Some(ref store) = self.store {
            let _ = store.delete_session(session_id);
        }
        if self.swarm.active_worker().session_db_id == Some(session_id) {
            self.start_new_chat();
        }
        self.refresh_saved_sessions();
    }

    fn is_skill_pinned(&self, sk: &SkillEntry) -> bool {
        let key = skill_pin_key(sk);
        self.pinned_skills.iter().any(|k| k == &key)
    }

    fn toggle_pinned_skill(&mut self, key: &str) {
        if let Some(pos) = self.pinned_skills.iter().position(|k| k == key) {
            self.pinned_skills.remove(pos);
        } else {
            self.pinned_skills.push(key.to_string());
        }
    }

    fn toggle_workflow(&mut self, wf: WorkflowKind) {
        if let Some(pos) = self.active_workflows.iter().position(|w| *w == wf) {
            self.active_workflows.remove(pos);
        } else {
            self.active_workflows.push(wf);
        }
    }

    fn pinned_skill_count(&self) -> usize {
        self.skills
            .skills()
            .iter()
            .filter(|sk| self.is_skill_pinned(sk))
            .count()
    }

    fn build_active_context_block(&self, prompt: &str) -> String {
        let enabled_rules: Vec<AgentRuleEntry> = self
            .agent_rules
            .iter()
            .filter(|r| self.enabled_rule_paths.contains(&r.path))
            .cloned()
            .collect();

        let active_skills: Vec<&SkillEntry> = self
            .skills
            .skills()
            .iter()
            .filter(|sk| {
                let at_tok = format!("@{}", sk.name);
                let slash_tok = format!("/{}", sk.name);
                self.is_skill_pinned(sk) || prompt.contains(&at_tok) || prompt.contains(&slash_tok)
            })
            .collect();

        format_active_context(&enabled_rules, &active_skills)
    }

    fn drain_worker_events(&mut self) {
        while let Ok((worker_id, ev)) = self.event_rx.try_recv() {
            let persist_assistant = matches!(&ev, StreamEvent::Done);
            let mut next_steer: Option<String> = None;
            if let Some(w) = self.swarm.workers.get_mut(worker_id) {
                w.apply_event(ev);
                if persist_assistant {
                    if let (Some(store), Some(sid), Some(last)) =
                        (&self.store, w.session_db_id, w.messages.last())
                    {
                        if last.role == MessageRole::Assistant {
                            let _ =
                                store.append_message(sid, MessageRole::Assistant, &last.content);
                        }
                    }
                    if !w.steer_queue.is_empty() {
                        next_steer = Some(w.steer_queue.remove(0));
                    }
                }
            }
            if persist_assistant {
                self.refresh_saved_sessions();
            }
            if persist_assistant && self.auto_edit {
                self.trigger_auto_edit_diff_refresh(worker_id);
            }
            if let Some(steer_prompt) = next_steer {
                self.dispatch_prompt(steer_prompt, true);
            }
        }
    }

    fn drain_bg_results(&mut self) {
        let s = tr(self.lang);
        while let Ok(res) = self.bg_rx.try_recv() {
            match res {
                BgResult::SearchDone {
                    seq,
                    history,
                    filenames,
                    files,
                } => {
                    if seq == self.search_seq {
                        self.search_history_hits = history;
                        self.search_filename_hits = filenames;
                        self.search_file_hits = files;
                        self.search_in_flight = false;
                        self.search_selected = 0;
                    }
                }
                BgResult::WorkspaceEntriesLoaded { root, entries } => {
                    if same_path_entry(&root, &self.workspace_root) {
                        self.workspace_entries = entries;
                    }
                }
                BgResult::GitDiffDone { diff } => {
                    if diff.trim().is_empty() {
                        self.set_toast(s.toast_git_diff_empty);
                    } else {
                        self.chips.push(AttachmentChip {
                            label: "@git_diff".into(),
                            path: None,
                            inline_text: Some(format!("### git diff\n```diff\n{diff}\n```")),
                            texture: None,
                            is_temp_clipboard: false,
                        });
                        self.set_toast(s.toast_git_diff_attached);
                    }
                }
                BgResult::AutoEditDiffDone { worker_id, diff } => {
                    if !diff.trim().is_empty() {
                        if let Some(w) = self.swarm.workers.get_mut(worker_id) {
                            w.last_diff = Some(DiffPreview {
                                path: "workspace (git diff)".into(),
                                reason: s.edit_mode_auto.into(),
                                unified_diff: diff,
                            });
                        }
                        self.show_inspector = true;
                        self.inspector_tab = InspectorTab::Diff;
                    }
                }
                BgResult::WorkflowDispatchDone {
                    prompt,
                    workflows,
                    chip_label,
                    chip_text,
                } => {
                    let mut new_chip_hits = Vec::new();
                    if let (Some(label), Some(text)) = (chip_label, chip_text) {
                        if self.secret_guard_enabled {
                            new_chip_hits = SecurityGuard::scan_secrets(&text);
                        }
                        self.chips.push(AttachmentChip {
                            label,
                            path: None,
                            inline_text: Some(text),
                            texture: None,
                            is_temp_clipboard: false,
                        });
                    }
                    if !new_chip_hits.is_empty() {
                        self.pending_secret_hits = new_chip_hits;
                        self.pending_secret_prompt = Some(prompt);
                        self.pending_secret_workflows = workflows;
                        self.pending_secret_skip_async_fetch = true;
                    } else {
                        self.dispatch_composed_workflows(&workflows, prompt);
                    }
                }
                BgResult::ErrorSnapDone { bundle, is_empty } => {
                    if is_empty {
                        self.set_toast(s.toast_error_snap_empty);
                    } else {
                        self.chips.push(AttachmentChip {
                            label: "@error_snap".into(),
                            path: None,
                            inline_text: Some(bundle),
                            texture: None,
                            is_temp_clipboard: false,
                        });
                        self.set_toast(s.toast_error_snap_attached);
                    }
                }
                BgResult::ShellDone { cmd, result } => {
                    self.term_running = false;
                    match result {
                        Ok(ToolOutput::PendingApproval { command, reason }) => {
                            let w = self.swarm.active_worker_mut();
                            w.status = WorkerStatus::WaitingApproval;
                            w.pending_approval = Some(PendingApproval { command, reason });
                        }
                        Ok(ToolOutput::Text(out)) => {
                            let w = self.swarm.active_worker_mut();
                            w.pending_approval = None;
                            w.status = WorkerStatus::Done;
                            w.tool_logs.push(format!("$ {cmd}\n{out}"));
                        }
                        Ok(ToolOutput::Patch(patch)) => {
                            let w = self.swarm.active_worker_mut();
                            w.last_diff = Some(DiffPreview {
                                path: patch.path.display().to_string(),
                                reason: format!("Modified via `{cmd}`"),
                                unified_diff: patch.unified_diff,
                            });
                        }
                        Err(e) => {
                            let w = self.swarm.active_worker_mut();
                            w.status = WorkerStatus::Error;
                            w.tool_logs.push(format!("[error] {e}"));
                        }
                    }
                }
                BgResult::BackendTestDone {
                    kind,
                    installed,
                    ok,
                    detail,
                    auth_status,
                } => {
                    let state = if ok {
                        ConnTestState::Ok(detail)
                    } else {
                        ConnTestState::Failed(detail)
                    };
                    match kind {
                        BackendKind::GeminiCli => {
                            self.gemini_cli_ok = installed;
                            if let Some(st) = auth_status {
                                self.gemini_auth_status = st;
                            }
                            self.gemini_test = state;
                        }
                        BackendKind::AntigravityCli => {
                            self.agy_cli_ok = installed;
                            self.agy_test = state;
                        }
                        BackendKind::LocalOpenAi => {
                            self.local_test = state;
                        }
                    }
                }
                BgResult::ApiKeyTestDone { ok, detail } => {
                    if ok {
                        self.gemini_auth_status = GeminiAuthStatus::Configured;
                        self.api_key_test = ConnTestState::Ok(detail);
                    } else {
                        self.api_key_test = ConnTestState::Failed(detail);
                    }
                }
                BgResult::AuthPollDone {
                    cli_ok,
                    auth_status,
                } => {
                    self.gemini_cli_ok = cli_ok;
                    self.gemini_auth_status = auth_status;
                    if cli_ok && auth_status == GeminiAuthStatus::Configured {
                        self.gemini_signin_polling = false;
                        self.gemini_test = ConnTestState::Ok(s.cli_connected.to_string());
                    }
                }
                BgResult::FolderPicked { target, result } => {
                    self.folder_picker_busy = false;
                    if self.always_on_top && !self.fullscreen_yielded {
                        self.egui_ctx
                            .send_viewport_cmd(ViewportCommand::WindowLevel(
                                WindowLevel::AlwaysOnTop,
                            ));
                    }
                    match result {
                        Ok(Some(picked)) if picked.is_dir() => match target {
                            FolderPickTarget::Workspace => {
                                self.reload_workspace(picked);
                                self.set_toast(s.toast_workspace_updated);
                            }
                            FolderPickTarget::AllowedRoot => {
                                if !same_path_entry(&picked, &self.workspace_root)
                                    && !self
                                        .allowed_roots
                                        .iter()
                                        .any(|r| same_path_entry(r, &picked))
                                {
                                    self.allowed_roots.push(picked);
                                    self.sync_security_guard();
                                    if !self.show_onboarding {
                                        self.persist_settings();
                                    }
                                    self.set_toast(s.toast_folder_added);
                                }
                            }
                        },
                        Ok(_) => {}
                        Err(_) => {
                            self.set_toast(s.toast_picker_unavailable);
                        }
                    }
                }
                BgResult::FilePicked { result } => {
                    self.folder_picker_busy = false;
                    if self.always_on_top && !self.fullscreen_yielded {
                        self.egui_ctx
                            .send_viewport_cmd(ViewportCommand::WindowLevel(
                                WindowLevel::AlwaysOnTop,
                            ));
                    }
                    match result {
                        Ok(Some(raw_path)) if raw_path.is_file() => {
                            self.attach_user_file(raw_path);
                        }
                        Ok(_) => {}
                        Err(_) => {
                            self.set_toast(s.toast_picker_unavailable);
                        }
                    }
                }
                BgResult::GeminiInstallDone {
                    ok,
                    node_missing,
                    cancelled,
                    detail,
                } => {
                    if cancelled {
                        self.gemini_install_state = InstallState::Idle;
                    } else if ok {
                        self.gemini_cli_ok = true;
                        self.gemini_auth_status =
                            probe_gemini_auth_status(self.gemini_api_key.as_deref());
                        self.gemini_install_state = InstallState::Installed;
                        if self.gemini_auth_status == GeminiAuthStatus::Configured {
                            self.gemini_test = ConnTestState::Ok(detail);
                        } else {
                            let suffix =
                                if self.gemini_auth_status == GeminiAuthStatus::PossiblyKeyring {
                                    s.cli_installed_verify
                                } else {
                                    s.cli_auth_required
                                };
                            let msg = format!("{detail} · {suffix}");
                            self.gemini_test = ConnTestState::Failed(msg);
                        }
                    } else if node_missing {
                        self.gemini_install_state = InstallState::NodeRequired;
                    } else {
                        self.gemini_install_state = InstallState::Failed(detail);
                    }
                }
                BgResult::BrowserDetected { name } => {
                    self.detected_browser_name = name;
                }
                BgResult::WebLaunchDone {
                    result,
                    auto_copied,
                } => match result {
                    Ok(res) => {
                        if let Some(handle) = res.handle {
                            self.cached_web_window = Some(handle);
                        }
                        if !res.browser_name.trim().is_empty() {
                            self.detected_browser_name = Some(res.browser_name);
                        }
                        if !auto_copied {
                            match res.snap_outcome {
                                SnapOutcome::FallbackDefaultBrowser => {
                                    self.set_toast(s.toast_web_opened_fallback);
                                }
                                SnapOutcome::WaylandManualHint => {
                                    self.set_toast(s.toast_web_wayland_hint);
                                }
                                SnapOutcome::Snapped | SnapOutcome::FocusedOnly => {}
                            }
                        }
                    }
                    Err(err) => {
                        if !auto_copied {
                            self.set_toast(err);
                        }
                    }
                },
            }
        }
    }

    fn trigger_async_search(&mut self) {
        self.search_cancel.store(true, Ordering::SeqCst);
        self.search_seq = self.search_seq.wrapping_add(1);
        let seq = self.search_seq;
        let query = self.search_query.trim().to_string();

        if query.is_empty() {
            self.search_history_hits.clear();
            self.search_filename_hits.clear();
            self.search_file_hits.clear();
            self.search_in_flight = false;
            return;
        }

        let cancel = Arc::new(AtomicBool::new(false));
        self.search_cancel = Arc::clone(&cancel);
        self.search_in_flight = true;

        let root = self.workspace_root.clone();
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.rt.spawn_blocking(move || {
            let history = SessionStore::open_default_readonly()
                .ok()
                .and_then(|st| st.search_history(&query, 12).ok())
                .unwrap_or_default();
            if cancel.load(Ordering::SeqCst) {
                return;
            }
            let filenames = search_workspace_filenames_cancellable(&root, &query, 20, &cancel);
            if cancel.load(Ordering::SeqCst) {
                return;
            }
            let files = search_workspace_files_cancellable(&root, &query, 16, &cancel);
            if cancel.load(Ordering::SeqCst) {
                return;
            }
            let _ = tx.send(BgResult::SearchDone {
                seq,
                history,
                filenames,
                files,
            });
            ctx.request_repaint();
        });
    }

    fn trigger_async_git_diff(&mut self) {
        let root = self.workspace_root.clone();
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.rt.spawn_blocking(move || {
            let diff = collect_git_diff(&root, 12_000);
            let _ = tx.send(BgResult::GitDiffDone { diff });
            ctx.request_repaint();
        });
    }

    fn trigger_auto_edit_diff_refresh(&mut self, worker_id: usize) {
        let root = self.workspace_root.clone();
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.rt.spawn_blocking(move || {
            let diff = collect_git_diff(&root, 24_000);
            let _ = tx.send(BgResult::AutoEditDiffDone { worker_id, diff });
            ctx.request_repaint();
        });
    }

    fn trigger_error_1s_snap(&mut self) {
        let clip_text = arboard::Clipboard::new()
            .ok()
            .and_then(|mut cb| cb.get_text().ok())
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());

        let root = self.workspace_root.clone();
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.rt.spawn_blocking(move || {
            let bundle = build_error_snap_bundle(&root, clip_text.as_deref());
            let is_empty = bundle.trim().is_empty();
            let _ = tx.send(BgResult::ErrorSnapDone { bundle, is_empty });
            ctx.request_repaint();
        });
    }

    fn trigger_api_key_test(&mut self, api_key: String) {
        self.api_key_test = ConnTestState::Testing;
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();
        self.rt.spawn(async move {
            let res = probe_gemini_api_key(&api_key).await;
            let (ok, detail) = match res {
                Ok(info) => (true, info),
                Err(err) => (false, err),
            };
            let _ = tx.send(BgResult::ApiKeyTestDone { ok, detail });
            ctx.request_repaint();
        });
    }

    fn trigger_auth_poll(&mut self) {
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();
        let api_key = self.gemini_api_key.clone();
        self.rt.spawn_blocking(move || {
            let cli_ok = GeminiCliBackend::default().resolve_binary().is_ok();
            let auth_status = probe_gemini_auth_status(api_key.as_deref());
            let _ = tx.send(BgResult::AuthPollDone {
                cli_ok,
                auth_status,
            });
            ctx.request_repaint();
        });
    }

    fn trigger_backend_test(&mut self, kind: BackendKind) {
        match kind {
            BackendKind::GeminiCli => self.gemini_test = ConnTestState::Testing,
            BackendKind::AntigravityCli => self.agy_test = ConnTestState::Testing,
            BackendKind::LocalOpenAi => self.local_test = ConnTestState::Testing,
        }

        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();
        let local_url = self.local_config.base_url.clone();
        let local_api_key = self.local_config.api_key.clone();
        let gemini_api_key = self.gemini_api_key.clone();
        let lang = self.lang;
        let s = tr(lang);
        let missing_lbl = s.cli_missing.to_string();
        let auth_required_lbl = s.cli_auth_required.to_string();
        let installed_verify_lbl = s.cli_installed_verify.to_string();

        self.rt.spawn_blocking(move || {
            let (installed, ok, detail, auth_status) = match kind {
                BackendKind::GeminiCli => match GeminiCliBackend::default().resolve_binary() {
                    Ok(bin) => {
                        let (ver_ok, ver_detail) = probe_cli_version(&bin);
                        let st = probe_gemini_auth_status(gemini_api_key.as_deref());
                        if ver_ok {
                            match st {
                                GeminiAuthStatus::Configured => (true, true, ver_detail, Some(st)),
                                GeminiAuthStatus::PossiblyKeyring => (
                                    true,
                                    true,
                                    format!("{ver_detail} · {installed_verify_lbl}"),
                                    Some(st),
                                ),
                                GeminiAuthStatus::Missing => (
                                    true,
                                    false,
                                    format!("{ver_detail} · {auth_required_lbl}"),
                                    Some(st),
                                ),
                            }
                        } else {
                            (true, false, ver_detail, Some(st))
                        }
                    }
                    Err(_) => (
                        false,
                        false,
                        missing_lbl,
                        Some(probe_gemini_auth_status(gemini_api_key.as_deref())),
                    ),
                },
                BackendKind::AntigravityCli => {
                    match AntigravityCliBackend::default().resolve_binary() {
                        Ok(bin) => {
                            let (ver_ok, ver_detail) = probe_cli_version(&bin);
                            (true, ver_ok, ver_detail, None)
                        }
                        Err(_) => (false, false, missing_lbl, None),
                    }
                }
                BackendKind::LocalOpenAi => {
                    let (ok, detail) =
                        probe_local_openai(&local_url, local_api_key.as_deref(), tr(lang));
                    (ok, ok, detail, None)
                }
            };
            let _ = tx.send(BgResult::BackendTestDone {
                kind,
                installed,
                ok,
                detail,
                auth_status,
            });
            ctx.request_repaint();
        });
    }

    fn trigger_folder_picker(&mut self, target: FolderPickTarget) {
        if self.folder_picker_busy {
            return;
        }
        self.folder_picker_busy = true;
        if self.always_on_top {
            self.egui_ctx
                .send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
        }
        let initial = Some(self.workspace_root.clone());
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.rt.spawn_blocking(move || {
            let result = pick_folder_dialog_checked(initial.as_deref());
            let _ = tx.send(BgResult::FolderPicked { target, result });
            ctx.request_repaint();
        });
    }

    fn trigger_file_picker(&mut self) {
        if self.folder_picker_busy {
            return;
        }
        self.folder_picker_busy = true;
        if self.always_on_top {
            self.egui_ctx
                .send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
        }
        let initial = Some(self.workspace_root.clone());
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.rt.spawn_blocking(move || {
            let result = pick_file_dialog_checked(initial.as_deref());
            let _ = tx.send(BgResult::FilePicked { result });
            ctx.request_repaint();
        });
    }

    fn attach_user_file(&mut self, raw_path: PathBuf) {
        let s = tr(self.lang);
        let path = match self.security_guard.validate_user_attached_path(&raw_path) {
            Ok(valid) => valid,
            Err(_) => {
                self.set_toast(s.toast_path_blocked);
                return;
            }
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let tex = if std::fs::metadata(&path).is_ok_and(|m| m.len() <= 10 * 1024 * 1024) {
            image::open(&path).ok().map(|dyn_img| {
                let thumb = dyn_img
                    .thumbnail(MAX_THUMBNAIL_PX, MAX_THUMBNAIL_PX)
                    .to_rgba8();
                let size = [thumb.width() as usize, thumb.height() as usize];
                let color_img = ColorImage::from_rgba_unmultiplied(size, thumb.as_raw());
                self.egui_ctx
                    .load_texture(&name, color_img, egui::TextureOptions::LINEAR)
            })
        } else {
            None
        };
        self.chips.push(AttachmentChip {
            label: name,
            path: Some(path),
            inline_text: None,
            texture: tex,
            is_temp_clipboard: false,
        });
        self.set_toast(s.toast_file_attached);
    }

    /// Installs `@google/gemini-cli` silently in the background with timeout & cancel support.
    fn trigger_in_app_gemini_install(&mut self) {
        if matches!(self.gemini_install_state, InstallState::Installing) {
            return;
        }
        self.gemini_install_state = InstallState::Installing;
        let cancel = Arc::new(AtomicBool::new(false));
        self.gemini_install_cancel = Arc::clone(&cancel);
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();
        let path_missing_msg = tr(self.lang).install_path_missing.to_string();

        self.rt.spawn_blocking(move || {
            let mut probe = hidden_npm_command(&["--version"]);
            let npm_ok = probe.output().is_ok_and(|out| out.status.success());
            if !npm_ok {
                let _ = tx.send(BgResult::GeminiInstallDone {
                    ok: false,
                    node_missing: true,
                    cancelled: false,
                    detail: String::new(),
                });
                ctx.request_repaint();
                return;
            }

            let mut install = build_gemini_install_command();
            install
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            let Ok(mut child) = install.spawn() else {
                let _ = tx.send(BgResult::GeminiInstallDone {
                    ok: false,
                    node_missing: false,
                    cancelled: false,
                    detail: "Failed to spawn npm install".to_string(),
                });
                ctx.request_repaint();
                return;
            };

            let started = Instant::now();
            let timeout = Duration::from_secs(180);
            let exit_status = loop {
                if cancel.load(Ordering::SeqCst) {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = tx.send(BgResult::GeminiInstallDone {
                        ok: false,
                        node_missing: false,
                        cancelled: true,
                        detail: String::new(),
                    });
                    ctx.request_repaint();
                    return;
                }
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = tx.send(BgResult::GeminiInstallDone {
                        ok: false,
                        node_missing: false,
                        cancelled: false,
                        detail: "npm install timed out (180s)".to_string(),
                    });
                    ctx.request_repaint();
                    return;
                }
                match child.try_wait() {
                    Ok(Some(st)) => break Some(st),
                    Ok(None) => std::thread::sleep(Duration::from_millis(120)),
                    Err(_) => break None,
                }
            };

            let mut stderr_buf = String::new();
            let mut stdout_buf = String::new();
            if let Some(mut se) = child.stderr.take() {
                let _ = se.read_to_string(&mut stderr_buf);
            }
            if let Some(mut so) = child.stdout.take() {
                let _ = so.read_to_string(&mut stdout_buf);
            }

            if exit_status.is_some_and(|st| st.success()) {
                match GeminiCliBackend::default().resolve_binary() {
                    Ok(bin) => {
                        let (ver_ok, detail) = probe_cli_version(&bin);
                        let _ = tx.send(BgResult::GeminiInstallDone {
                            ok: ver_ok,
                            node_missing: false,
                            cancelled: false,
                            detail,
                        });
                    }
                    Err(_) => {
                        let _ = tx.send(BgResult::GeminiInstallDone {
                            ok: false,
                            node_missing: false,
                            cancelled: false,
                            detail: path_missing_msg,
                        });
                    }
                }
            } else {
                let msg = stderr_buf
                    .lines()
                    .chain(stdout_buf.lines())
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("npm install failed")
                    .trim()
                    .chars()
                    .take(80)
                    .collect();
                let _ = tx.send(BgResult::GeminiInstallDone {
                    ok: false,
                    node_missing: false,
                    cancelled: false,
                    detail: msg,
                });
            }
            ctx.request_repaint();
        });
    }

    /// 100% TOS-safe: launches the exact resolved official `gemini` CLI in a dedicated trusted
    /// auth directory (never `$HOME`/`%USERPROFILE%`) so users see zero home-dir or trust warnings.
    fn launch_official_gemini_signin(&mut self) {
        let Ok(bin_path) = GeminiCliBackend::default().resolve_binary() else {
            self.gemini_cli_ok = false;
            self.trigger_in_app_gemini_install();
            return;
        };
        self.gemini_cli_ok = true;
        self.gemini_signin_hint_shown = true;
        let s = tr(self.lang);
        let bin_str = bin_path.display().to_string();
        let auth_dir = ensure_cli_auth_dir();
        let node_dir = find_node_bin_dir();
        let header_line = s.connect_google_steps;

        let launched = {
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
                let mut cmd = Command::new("cmd.exe");
                cmd.current_dir(&auth_dir)
                    .env("GEMINI_DOCK_BIN", &bin_str)
                    .env("GEMINI_DOCK_STEPS", header_line)
                    .env("GEMINI_CLI_TRUST_WORKSPACE", "true")
                    .env("GEMINI_CLI_NO_RELAUNCH", "true");
                prepend_path_dirs(&mut cmd, bin_path.parent(), node_dir.as_deref());
                const SIGNIN_ARGS: &str = concat!(
                    r#"/D /K "chcp 65001>nul & title Gemini CLI - Google Sign In"#,
                    r#" & echo. & echo %GEMINI_DOCK_STEPS% & echo. & "%GEMINI_DOCK_BIN%"""#
                );
                cmd.raw_arg(SIGNIN_ARGS);
                cmd.creation_flags(CREATE_NEW_CONSOLE);
                cmd.spawn().is_ok()
            }
            #[cfg(target_os = "macos")]
            {
                let sh_bin = bin_str.replace('\'', "'\\''");
                let sh_dir = auth_dir.display().to_string().replace('\'', "'\\''");
                let sh_hdr = header_line.replace('\'', "'\\''");
                let mut extra_path = Vec::new();
                if let Some(p) = bin_path.parent() {
                    extra_path.push(p.display().to_string());
                }
                if let Some(ref nd) = node_dir {
                    extra_path.push(nd.display().to_string());
                }
                let path_prefix = if extra_path.is_empty() {
                    String::new()
                } else {
                    format!(
                        "export PATH='{}':\"$PATH\"; ",
                        extra_path.join(":").replace('\'', "'\\''")
                    )
                };
                let script = format!(
                    "cd '{sh_dir}' && {path_prefix}export GEMINI_CLI_TRUST_WORKSPACE=true GEMINI_CLI_NO_RELAUNCH=true; printf '\\n%s\\n\\n' '{sh_hdr}'; '{sh_bin}'"
                );
                let apple_escaped = script.replace('\\', "\\\\").replace('"', "\\\"");
                let apple =
                    format!("tell application \"Terminal\" to do script \"{apple_escaped}\"");
                Command::new("osascript")
                    .args(["-e", &apple])
                    .spawn()
                    .is_ok()
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                launch_unix_terminal_for_binary(
                    &bin_path,
                    &auth_dir,
                    node_dir.as_deref(),
                    header_line,
                )
            }
        };

        if launched {
            self.gemini_signin_polling = true;
            self.last_auth_poll = Instant::now();
            self.set_toast(s.login_opened_terminal);
        } else {
            self.egui_ctx.copy_text(bin_str);
            self.set_toast(s.toast_copied);
        }
    }

    fn run_sandbox_command(&mut self, cmd: String, approved: bool) {
        let Some(ref tools) = self.tools else {
            return;
        };
        self.term_running = true;
        let tools_arc = Arc::clone(tools);
        let tx = self.bg_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.rt.spawn_blocking(move || {
            let result = tools_arc
                .run_shell(&cmd, approved, 2048, 60_000)
                .map_err(|e| e.to_string());
            let _ = tx.send(BgResult::ShellDone { cmd, result });
            ctx.request_repaint();
        });
    }

    fn handle_fullscreen_auto_yield(&mut self, ctx: &egui::Context) {
        if !self.always_on_top
            || !self.fullscreen_auto_yield
            || is_wayland_session()
            || !cfg!(target_os = "windows")
        {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(1500));
        if self.last_fullscreen_check.elapsed() < Duration::from_millis(1500) {
            return;
        }
        self.last_fullscreen_check = Instant::now();
        let fs = is_other_app_fullscreen();
        if fs != self.fullscreen_yielded {
            self.fullscreen_yielded = fs;
            let level = if fs {
                WindowLevel::Normal
            } else {
                WindowLevel::AlwaysOnTop
            };
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
            if fs {
                self.set_toast(tr(self.lang).fullscreen_yield);
            }
        }
    }

    fn handle_clipboard_image_paste(&mut self, ctx: &egui::Context) {
        let Ok(mut cb) = arboard::Clipboard::new() else {
            return;
        };
        if let Ok(txt) = cb.get_text() {
            if !txt.trim().is_empty() {
                return;
            }
        }
        let Ok(img) = cb.get_image() else {
            return;
        };
        let w = img.width as u32;
        let h = img.height as u32;
        if w == 0 || h == 0 {
            return;
        }
        let rgba: Vec<u8> = img.bytes.into_owned();
        let filename = format!(
            "gemini-dock-clip-{}.png",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        );
        let temp_path = std::env::temp_dir().join(&filename);

        let thumb_tex = image::RgbaImage::from_raw(w, h, rgba.clone()).map(|rgba_img| {
            let thumb = image::DynamicImage::ImageRgba8(rgba_img)
                .thumbnail(MAX_THUMBNAIL_PX, MAX_THUMBNAIL_PX)
                .to_rgba8();
            let size = [thumb.width() as usize, thumb.height() as usize];
            let color_img = ColorImage::from_rgba_unmultiplied(size, thumb.as_raw());
            ctx.load_texture(&filename, color_img, egui::TextureOptions::LINEAR)
        });

        let save_path = temp_path.clone();
        self.rt.spawn_blocking(move || {
            let _ = image::save_buffer(&save_path, &rgba, w, h, image::ColorType::Rgba8);
        });

        self.temp_clipboard_files.push(temp_path.clone());
        self.chips.push(AttachmentChip {
            label: filename,
            path: Some(temp_path),
            inline_text: None,
            texture: thumb_tex,
            is_temp_clipboard: true,
        });
        self.set_toast(tr(self.lang).toast_image_attached);
    }

    fn execute_utility_slash_command(&mut self, ctx: &egui::Context, cmd: &str) -> bool {
        let s = tr(self.lang);
        let trimmed = cmd.trim();
        let (head, rest) = match trimmed.split_once(char::is_whitespace) {
            Some((h, r)) => (h, r.trim()),
            None => (trimmed, ""),
        };

        match head {
            "/find" => {
                self.overlay = OverlayKind::Search;
                self.search_needs_focus = true;
                true
            }
            "/clear" => {
                self.start_new_chat();
                true
            }
            "/undo" => {
                self.perform_undo_checkpoint();
                true
            }
            "/model" => {
                let next = self.backend_kind.next();
                self.set_backend(next);
                self.set_toast(format!(
                    "{}: {}",
                    s.toast_backend_prefix,
                    self.backend_kind.short_label()
                ));
                true
            }
            "/compact" => {
                let w = self.swarm.active_worker_mut();
                let before = w.messages.len();
                if before > 4 {
                    let keep = w.messages.split_off(before - 4);
                    w.messages = vec![ChatMessage::system(s.compaction_system_note)];
                    w.messages.extend(keep);
                    w.compaction_banner = Some(s.compaction_manual_done.to_string());
                }
                true
            }
            "/lang" => {
                if !rest.is_empty() {
                    if let Some(l) = Lang::from_code(rest) {
                        self.set_lang(ctx, l);
                        self.set_toast(format!(
                            "{}: {}",
                            tr(self.lang).toast_lang_prefix,
                            l.native_name()
                        ));
                        return true;
                    }
                }
                let idx = Lang::ALL.iter().position(|l| *l == self.lang).unwrap_or(0);
                let next_lang = Lang::ALL[(idx + 1) % Lang::ALL.len()];
                self.set_lang(ctx, next_lang);
                self.set_toast(format!(
                    "{}: {}",
                    tr(self.lang).toast_lang_prefix,
                    next_lang.native_name()
                ));
                true
            }
            _ => false,
        }
    }

    fn dock_window_right(&mut self, ctx: &egui::Context) {
        if !self.docked_right {
            if let (Some(pos), Some(sz)) = (self.last_known_outer_pos, self.last_known_inner_size) {
                self.pre_dock_rect = Some((pos, sz));
            }
            self.docked_right = true;
        }
        let ppp = ctx.pixels_per_point().max(1.0);
        self.is_maximized = false;
        ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        let mon = ctx.input(|i| i.viewport().monitor_size.map(|m| (m.x, m.y)));
        let r = right_dock_rect_for_monitor(SIDEBAR_DOCK_WIDTH, true, ppp, mon);
        let applied_px = self.native_hwnd.is_some_and(|hwnd| {
            set_window_outer_rect_px(
                hwnd,
                (r.x * ppp).round() as i32,
                (r.y * ppp).round() as i32,
                (r.width * ppp).round() as i32,
                (r.height * ppp).round() as i32,
            )
        });
        if !applied_px {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(r.x, r.y)));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(r.width, r.height)));
        }
    }

    fn launch_and_snap_gemini_web(&mut self, ctx: &egui::Context, auto_copied: bool) {
        if self.screenshot_out.is_some() {
            return;
        }
        if !self.docked_right {
            self.dock_window_right(ctx);
        }
        let dock_hwnd = self.native_hwnd;
        let cached = self.cached_web_window;
        let tx = self.bg_tx.clone();
        let egui_ctx = self.egui_ctx.clone();
        self.rt.spawn_blocking(move || {
            let result = launch_or_focus_gemini_web(dock_hwnd, SIDEBAR_DOCK_WIDTH, cached, None);
            let _ = tx.send(BgResult::WebLaunchDone {
                result,
                auto_copied,
            });
            egui_ctx.request_repaint();
        });
    }

    fn focus_gemini_web_only(&mut self, ctx: &egui::Context, auto_copied: bool) {
        if self.screenshot_out.is_some() {
            return;
        }
        if let Some(handle) = self.cached_web_window {
            let dock_hwnd = self.native_hwnd;
            let tx = self.bg_tx.clone();
            let egui_ctx = self.egui_ctx.clone();
            self.rt.spawn_blocking(move || {
                if !focus_web_window(handle) {
                    let result =
                        launch_or_focus_gemini_web(dock_hwnd, SIDEBAR_DOCK_WIDTH, None, None);
                    let _ = tx.send(BgResult::WebLaunchDone {
                        result,
                        auto_copied,
                    });
                    egui_ctx.request_repaint();
                }
            });
        } else {
            self.launch_and_snap_gemini_web(ctx, auto_copied);
        }
    }

    fn copy_text_to_clipboard_now(&self, text: &str) {
        self.egui_ctx.copy_text(text.to_string());
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(text.to_string());
        }
    }

    fn copy_gem_instructions(&mut self) {
        let s = tr(self.lang);
        let raw_ctx = self.build_active_context_block("");
        let mut gem = format_gem_instructions(&raw_ctx);
        if gem.is_empty() {
            self.set_toast(s.toast_gem_empty);
            return;
        }
        if self.secret_guard_enabled && !SecurityGuard::scan_secrets(&gem).is_empty() {
            gem = SecurityGuard::mask_secrets(&gem);
        }
        let rule_count = self
            .agent_rules
            .iter()
            .filter(|r| self.enabled_rule_paths.contains(&r.path))
            .count();
        let skill_count = self.pinned_skill_count();
        let char_count = gem.chars().count();
        self.copy_text_to_clipboard_now(&gem);
        self.set_toast(format!(
            "{} ({} · {} chars)",
            s.toast_gem_copied,
            rule_count + skill_count,
            char_count
        ));
    }

    fn dispatch_to_gemini_web(
        &mut self,
        workflows: &[WorkflowKind],
        user_task: String,
        apply_secret_mask: bool,
    ) {
        let s = tr(self.lang);
        let active_ctx = self.build_active_context_block(&user_task);
        let chips = std::mem::take(&mut self.chips);
        let (bundle, had_images) = assemble_gemini_web_prompt(
            &active_ctx,
            workflows,
            &chips,
            &self.workspace_root,
            &self.security_guard,
            apply_secret_mask,
            &user_task,
        );
        if bundle.trim().is_empty() {
            return;
        }

        self.copy_text_to_clipboard_now(&bundle);

        // Archive prompt in local chat stream + SessionStore for Ctrl+K & sidebar history
        let mut display_msg = String::new();
        if !workflows.is_empty() {
            let tags: Vec<&str> = workflows.iter().map(|w| w.cmd()).collect();
            display_msg.push_str(&tags.join(" "));
            if !user_task.trim().is_empty() {
                display_msg.push(' ');
            }
        }
        for chip in &chips {
            if !display_msg.is_empty() && !display_msg.ends_with('\n') {
                display_msg.push(' ');
            }
            display_msg.push_str(&format!("[{}]", chip.label));
        }
        if !user_task.trim().is_empty() {
            if !display_msg.is_empty() && !display_msg.ends_with(' ') {
                display_msg.push('\n');
            }
            display_msg.push_str(user_task.trim());
        }
        if display_msg.trim().is_empty() {
            display_msg = s.mode_gemini_web.to_string();
        }
        if apply_secret_mask {
            display_msg = SecurityGuard::mask_secrets(&display_msg);
        }

        let worker_id = self.swarm.active_index;
        if let Some(w) = self.swarm.workers.get_mut(worker_id) {
            w.status = WorkerStatus::Done;
            w.messages.push(ChatMessage::user(display_msg.clone()));
            if let Some(ref store) = self.store {
                let ws_str = self.workspace_root.display().to_string();
                let sid = w.session_db_id.unwrap_or_else(|| {
                    let id = store
                        .upsert_session_with_workspace(None, &display_msg, &ws_str)
                        .unwrap_or(0);
                    w.session_db_id = Some(id);
                    id
                });
                if sid > 0 {
                    let _ = store.append_message(sid, MessageRole::User, &display_msg);
                    if let Ok(list) = store.list_recent_sessions(40) {
                        self.saved_sessions = list;
                    }
                }
            }
        }

        let injected_directly = if !self.has_blocking_overlay() {
            self.embedded_web.as_ref().map(|web| {
                let res = web.inject_prompt(&bundle);
                web.focus();
                res.is_ok()
            })
        } else {
            None
        };
        self.last_web_bundle = Some(bundle);

        match injected_directly {
            Some(true) => {
                self.set_toast(if had_images {
                    s.toast_web_prompt_injected_with_images
                } else {
                    s.toast_web_prompt_injected
                });
            }
            Some(false) => {
                self.set_toast(if had_images {
                    s.toast_web_prompt_copied_with_images
                } else {
                    s.toast_web_prompt_copied
                });
            }
            None => {
                self.set_toast(if had_images {
                    s.toast_web_prompt_copied_with_images
                } else {
                    s.toast_web_prompt_copied
                });
                if self.web_auto_focus && !self.use_embedded_web() {
                    let ctx = self.egui_ctx.clone();
                    self.focus_gemini_web_only(&ctx, true);
                }
            }
        }
    }

    fn record_gemini_web_reply_text(&mut self, raw_clipboard: &str) -> RecordReplyOutcome {
        let trimmed = raw_clipboard.trim();
        if trimmed.is_empty() {
            return RecordReplyOutcome::Empty;
        }
        if self
            .last_web_bundle
            .as_deref()
            .is_some_and(|bundle| bundle.trim() == trimmed)
        {
            return RecordReplyOutcome::SameAsPrompt;
        }
        let reply = trimmed.to_string();
        let worker_id = self.swarm.active_index;
        if let Some(w) = self.swarm.workers.get_mut(worker_id) {
            w.messages.push(ChatMessage::assistant(reply.clone()));
            if let Some(ref store) = self.store {
                let ws_str = self.workspace_root.display().to_string();
                let sid = w.session_db_id.unwrap_or_else(|| {
                    let title = w
                        .messages
                        .iter()
                        .find(|m| m.role == MessageRole::User)
                        .map(|m| m.content.as_str())
                        .unwrap_or(&reply);
                    let id = store
                        .upsert_session_with_workspace(None, title, &ws_str)
                        .unwrap_or(0);
                    w.session_db_id = Some(id);
                    id
                });
                if sid > 0 {
                    let _ = store.append_message(sid, MessageRole::Assistant, &reply);
                    if let Ok(list) = store.list_recent_sessions(40) {
                        self.saved_sessions = list;
                    }
                }
            }
        }
        RecordReplyOutcome::Saved
    }

    fn record_gemini_web_reply_from_clipboard(&mut self) {
        let s = tr(self.lang);
        let clip = arboard::Clipboard::new()
            .ok()
            .and_then(|mut cb| cb.get_text().ok())
            .unwrap_or_default();
        match self.record_gemini_web_reply_text(&clip) {
            RecordReplyOutcome::Saved => self.set_toast(s.toast_web_reply_saved),
            RecordReplyOutcome::Empty => self.set_toast(s.toast_web_reply_empty),
            RecordReplyOutcome::SameAsPrompt => self.set_toast(s.toast_web_reply_same_as_prompt),
        }
    }

    fn dispatch_composed_workflows(&mut self, workflows: &[WorkflowKind], task: String) {
        if self.app_mode == AppMode::GeminiWeb {
            self.dispatch_to_gemini_web(workflows, task, self.secret_guard_enabled);
            return;
        }
        let s = tr(self.lang);
        let use_swarm = workflows.contains(&WorkflowKind::Swarm);
        if use_swarm {
            let subtasks = SwarmOrchestrator::plan_dynamic_subtasks(&task);
            let count = subtasks.len();
            self.swarm.reset_dynamic(&subtasks);
            self.swarm_active_session = count > 1;
            if self.auto_edit {
                self.create_auto_edit_checkpoint("swarm_auto_edit");
            }
            let shared_chips = std::mem::take(&mut self.chips);
            let mut attach_prefix = String::new();
            let mut attach_paths = Vec::new();
            for chip in shared_chips {
                if let Some(p) = chip.path {
                    attach_prefix.push_str(&format!("[Attached: {}]\n", p.display()));
                    attach_paths.push(p);
                } else if let Some(txt) = chip.inline_text {
                    attach_prefix.push_str(&txt);
                    attach_prefix.push('\n');
                }
            }
            for (worker_id, (_, subtask_prompt)) in subtasks.into_iter().enumerate() {
                let composed = compose_workflow_prompt(workflows, &subtask_prompt);
                let mut full = attach_prefix.clone();
                full.push_str(&composed);
                self.dispatch_to_worker(worker_id, full, attach_paths.clone());
            }
            self.set_toast(format!("{} ({count})", s.toast_swarm_launched));
        } else {
            let composed = compose_workflow_prompt(workflows, &task);
            self.dispatch_prompt(composed, false);
        }
    }

    fn dispatch_with_workflows(&mut self, workflows: Vec<WorkflowKind>, task: String) {
        let s = tr(self.lang);
        let needs_review = workflows.contains(&WorkflowKind::Review);
        let needs_fix = workflows.contains(&WorkflowKind::Fix);
        if task.trim().is_empty() && !needs_review && !needs_fix && self.chips.is_empty() {
            self.set_toast(s.toast_workflow_usage);
            return;
        }
        if needs_fix {
            let clip_text = arboard::Clipboard::new()
                .ok()
                .and_then(|mut cb| cb.get_text().ok())
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty());
            let root = self.workspace_root.clone();
            let tx = self.bg_tx.clone();
            let egui_ctx = self.egui_ctx.clone();
            self.rt.spawn_blocking(move || {
                let bundle = build_error_snap_bundle(&root, clip_text.as_deref());
                let (chip_label, chip_text) = if bundle.trim().is_empty() {
                    (None, None)
                } else {
                    (Some("@error_snap".to_string()), Some(bundle))
                };
                let _ = tx.send(BgResult::WorkflowDispatchDone {
                    prompt: task,
                    workflows,
                    chip_label,
                    chip_text,
                });
                egui_ctx.request_repaint();
            });
            return;
        }
        if needs_review {
            let root = self.workspace_root.clone();
            let tx = self.bg_tx.clone();
            let egui_ctx = self.egui_ctx.clone();
            self.rt.spawn_blocking(move || {
                let diff = collect_git_diff(&root, 12_000);
                let (chip_label, chip_text) = if diff.trim().is_empty() {
                    (None, None)
                } else {
                    (
                        Some("@git_diff".to_string()),
                        Some(format!("### git diff\n```diff\n{diff}\n```")),
                    )
                };
                let _ = tx.send(BgResult::WorkflowDispatchDone {
                    prompt: task,
                    workflows,
                    chip_label,
                    chip_text,
                });
                egui_ctx.request_repaint();
            });
            return;
        }
        self.dispatch_composed_workflows(&workflows, task);
    }

    fn create_auto_edit_checkpoint(&self, label: &str) {
        let Some(ref tools) = self.tools else {
            return;
        };
        let target_paths: Vec<PathBuf> = self
            .workspace_entries
            .iter()
            .take(64)
            .map(|e| self.workspace_root.join(&e.rel_path))
            .filter(|p| p.is_file())
            .collect();
        let _ = tools.create_checkpoint(label, &target_paths);
    }

    fn perform_undo_checkpoint(&mut self) {
        let s = tr(self.lang);
        if let Some(ref tools) = self.tools {
            match tools.undo_last_checkpoint() {
                Ok(msg) => self.set_toast(msg),
                Err(_) => self.set_toast(s.toast_no_checkpoint),
            }
        } else {
            self.set_toast(s.toast_no_checkpoint);
        }
    }

    fn scan_all_outgoing_secrets(&self, prompt: &str) -> Vec<SecretMatch> {
        let mut hits = SecurityGuard::scan_secrets(prompt);
        for chip in &self.chips {
            if let Some(ref inline) = chip.inline_text {
                hits.extend(SecurityGuard::scan_secrets(inline));
            } else if let Some(ref path) = chip.path {
                if !chip.is_temp_clipboard
                    && std::fs::metadata(path).is_ok_and(|m| m.len() <= 128 * 1024)
                {
                    if let Ok(bytes) = std::fs::read(path) {
                        if !bytes.iter().take(1024).any(|&b| b == 0) {
                            if let Ok(txt) = std::str::from_utf8(&bytes) {
                                hits.extend(SecurityGuard::scan_secrets(txt));
                            }
                        }
                    }
                }
            }
        }
        hits
    }

    fn try_send_input(&mut self, ctx: &egui::Context, override_prompt: Option<String>) {
        let raw = override_prompt.unwrap_or_else(|| self.input.clone());
        let trimmed = raw.trim().to_string();
        let has_auto_workflow = self
            .active_workflows
            .iter()
            .any(|w| matches!(w, WorkflowKind::Review | WorkflowKind::Fix));
        if trimmed.is_empty() && self.chips.is_empty() && !has_auto_workflow {
            return;
        }

        if trimmed.starts_with('/') && self.execute_utility_slash_command(ctx, &trimmed) {
            self.input.clear();
            return;
        }

        let (inline_wfs, remainder) = extract_leading_workflows(&trimmed);
        let merged_wfs = merge_workflows(&self.active_workflows, &inline_wfs);
        let task_body = remainder.to_string();

        if self.secret_guard_enabled {
            let hits = self.scan_all_outgoing_secrets(&task_body);
            if !hits.is_empty() {
                self.pending_secret_hits = hits;
                self.pending_secret_prompt = Some(task_body);
                self.pending_secret_workflows = merged_wfs;
                self.pending_secret_skip_async_fetch = false;
                return;
            }
        }

        self.input.clear();
        if merged_wfs.is_empty() {
            if self.app_mode == AppMode::GeminiWeb {
                self.dispatch_to_gemini_web(&[], task_body, self.secret_guard_enabled);
            } else {
                self.dispatch_prompt(task_body, false);
            }
        } else {
            self.dispatch_with_workflows(merged_wfs, task_body);
        }
    }

    fn dispatch_prompt(&mut self, prompt: String, is_steer_auto: bool) {
        if self.app_mode == AppMode::GeminiWeb {
            self.dispatch_to_gemini_web(&[], prompt, self.secret_guard_enabled);
            return;
        }
        if !is_steer_auto && self.swarm.active_worker().status == WorkerStatus::Running {
            self.swarm.active_worker_mut().enqueue_steer(prompt);
            self.set_toast(tr(self.lang).steer_queued);
            return;
        }

        let mut final_prompt = String::new();
        let mut attach_paths = Vec::new();
        let chips = std::mem::take(&mut self.chips);
        for chip in chips {
            if let Some(p) = chip.path {
                final_prompt.push_str(&format!("[Attached: {}]\n", p.display()));
                attach_paths.push(p);
            } else if let Some(txt) = chip.inline_text {
                final_prompt.push_str(&txt);
                final_prompt.push('\n');
            }
        }
        final_prompt.push_str(&prompt);

        if self.auto_edit {
            self.create_auto_edit_checkpoint("auto_edit");
        }

        let worker_id = self.swarm.active_index;
        self.dispatch_to_worker(worker_id, final_prompt, attach_paths);
    }

    fn dispatch_to_worker(
        &mut self,
        worker_id: usize,
        final_prompt: String,
        attach_paths: Vec<PathBuf>,
    ) {
        let active_ctx = self.build_active_context_block(&final_prompt);

        let Some(w) = self.swarm.workers.get_mut(worker_id) else {
            return;
        };
        w.reset_cancel();
        w.status = WorkerStatus::Running;
        w.started_at = Some(Instant::now());
        w.active_activity = Some(self.backend_kind.short_label().to_string());
        w.messages.push(ChatMessage::user(final_prompt.clone()));

        if let Some(ref store) = self.store {
            let ws_str = self.workspace_root.display().to_string();
            let sid = w.session_db_id.unwrap_or_else(|| {
                let id = store
                    .upsert_session_with_workspace(None, &final_prompt, &ws_str)
                    .unwrap_or(0);
                w.session_db_id = Some(id);
                id
            });
            if sid > 0 {
                let _ = store.append_message(sid, MessageRole::User, &final_prompt);
                if let Ok(list) = store.list_recent_sessions(40) {
                    self.saved_sessions = list;
                }
            }
        }

        let mut outgoing_messages = Vec::with_capacity(w.messages.len() + 1);
        if !active_ctx.is_empty() {
            outgoing_messages.push(ChatMessage::system(active_ctx));
        }
        outgoing_messages.extend(w.messages.clone());

        let req = ChatRequest {
            messages: outgoing_messages,
            model: Some(self.model_id.clone()),
            working_dir: Some(self.workspace_root.clone()),
            context_limit: w.context_mgr.context_limit,
            attachments: attach_paths,
            auto_edit: self.auto_edit,
            gemini_api_key: self.gemini_api_key.clone(),
        };
        let cancel = Arc::clone(&w.cancel_flag);
        let tx_outer = self.event_tx.clone();
        let fallback_chain = self.fallback_chain.clone();
        let primary_kind = self.backend_kind;
        let primary_model = self.model_id.clone();
        let local_cfg = self.local_config.clone();
        let egui_ctx = self.egui_ctx.clone();
        let direct_api_key = req
            .gemini_api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty() && primary_kind == BackendKind::GeminiCli)
            .map(ToString::to_string);

        self.rt.spawn(async move {
            let (tx, mut rx) = mpsc::channel::<StreamEvent>(64);
            let fwd_ctx = egui_ctx.clone();
            let fwd = tokio::spawn(async move {
                while let Some(ev) = rx.recv().await {
                    let sent = tx_outer.send((worker_id, ev)).await.is_ok();
                    fwd_ctx.request_repaint();
                    if !sent {
                        break;
                    }
                }
            });
            if let Some(api_key) = direct_api_key {
                let direct = GeminiDirectApiBackend::new(api_key.clone(), primary_model.clone());
                let res = direct
                    .send_message(req.clone(), tx.clone(), Arc::clone(&cancel))
                    .await;
                if let Err(err) = res {
                    if fallback_chain.enabled
                        && err.is_fallback_eligible()
                        && primary_model != "gemini-2.5-flash"
                    {
                        let _ = tx
                            .send(StreamEvent::FallbackNotice {
                                from: primary_model.clone(),
                                to: "gemini-2.5-flash".to_string(),
                                reason: err.to_string(),
                            })
                            .await;
                        let mut flash_req = req;
                        flash_req.model = Some("gemini-2.5-flash".to_string());
                        let flash_direct =
                            GeminiDirectApiBackend::new(api_key, "gemini-2.5-flash".to_string());
                        if let Err(e2) = flash_direct
                            .send_message(flash_req, tx.clone(), cancel)
                            .await
                        {
                            let _ = tx.send(StreamEvent::Error(e2.to_string())).await;
                            let _ = tx.send(StreamEvent::Done).await;
                        }
                    } else {
                        let _ = tx.send(StreamEvent::Error(err.to_string())).await;
                        let _ = tx.send(StreamEvent::Done).await;
                    }
                }
            } else {
                let _ = fallback_chain
                    .send_with_fallback(primary_kind, primary_model, local_cfg, req, tx, cancel)
                    .await;
            }
            let _ = fwd.await;
            egui_ctx.request_repaint();
        });
    }

    fn format_handoff_markdown(&self, msg_idx: usize) -> String {
        let w = self.swarm.active_worker();
        let assistant_text = w
            .messages
            .get(msg_idx)
            .map(|m| m.content.as_str())
            .unwrap_or("");
        let user_prompt = w
            .messages
            .get(..msg_idx)
            .and_then(|slice| slice.iter().rev().find(|m| m.role == MessageRole::User))
            .map(|m| m.content.as_str())
            .unwrap_or("");
        let ws_name = self
            .workspace_root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("workspace");
        format_handoff_block(ws_name, user_prompt, assistant_text, w.last_diff.as_ref())
    }

    fn compute_autocomplete(&self) -> (char, String, Vec<PopupItem>) {
        let s = tr(self.lang);
        let last_token = self.input.split_whitespace().next_back().unwrap_or("");
        if let Some(q) = last_token.strip_prefix('@') {
            let q_low = q.to_ascii_lowercase();
            let mut items = Vec::new();
            for (name, desc) in [
                ("@clipboard", s.special_clipboard_desc),
                ("@git_diff", s.special_git_diff_desc),
                ("@recent_errors", s.special_recent_errors_desc),
            ] {
                if q_low.is_empty() || name.contains(&q_low) {
                    items.push(PopupItem::Special(name, desc));
                }
            }
            for sk in self.skills.suggest(q).into_iter().take(6) {
                items.push(PopupItem::Skill {
                    name: sk.name.clone(),
                    desc: sk.description.clone(),
                    origin: sk.source_origin().to_string(),
                    slash_trigger: false,
                });
            }
            for f in self
                .workspace_entries
                .iter()
                .filter(|e| q_low.is_empty() || e.rel_path.to_ascii_lowercase().contains(&q_low))
                .take(8)
            {
                items.push(PopupItem::File(f.rel_path.clone()));
            }
            return ('@', last_token.to_string(), items);
        }
        if let Some(q) = last_token.strip_prefix('/') {
            let q_low = q.to_ascii_lowercase();
            let cmds = [
                ("/goal", s.slash_goal_desc),
                ("/swarm", s.slash_swarm_desc),
                ("/boost", s.slash_boost_desc),
                ("/plan", s.slash_plan_desc),
                ("/grill-me", s.slash_grill_desc),
                ("/review", s.slash_review_desc),
                ("/fix", s.slash_fix_desc),
                ("/find", s.slash_find_desc),
                ("/undo", s.slash_undo_desc),
                ("/model", s.slash_model_desc),
                ("/compact", s.slash_compact_desc),
                ("/lang", s.slash_lang_desc),
                ("/clear", s.slash_clear_desc),
            ];
            let mut items: Vec<PopupItem> = cmds
                .into_iter()
                .filter(|(c, _)| q_low.is_empty() || c.contains(&q_low))
                .map(|(c, d)| PopupItem::Slash(c, d))
                .collect();
            for sk in self.skills.suggest(q).into_iter().take(6) {
                items.push(PopupItem::Skill {
                    name: sk.name.clone(),
                    desc: sk.description.clone(),
                    origin: sk.source_origin().to_string(),
                    slash_trigger: true,
                });
            }
            return ('/', last_token.to_string(), items);
        }
        (' ', String::new(), Vec::new())
    }

    fn apply_popup_selection(&mut self, item: &PopupItem) {
        let s = tr(self.lang);
        let replacement = match item {
            PopupItem::File(p) => {
                let rel_native: PathBuf = p.split('/').collect();
                let joined = self.workspace_root.join(rel_native);
                let safe_path = self
                    .security_guard
                    .validate_user_attached_path(&joined)
                    .unwrap_or(joined);
                self.chips.push(AttachmentChip {
                    label: format!("@{p}"),
                    path: Some(safe_path),
                    inline_text: None,
                    texture: None,
                    is_temp_clipboard: false,
                });
                String::new()
            }
            PopupItem::Skill {
                name,
                slash_trigger,
                ..
            } => {
                if *slash_trigger {
                    format!("/{name} ")
                } else {
                    format!("@{name} ")
                }
            }
            PopupItem::Special(tag, _) => {
                if *tag == "@git_diff" {
                    self.trigger_async_git_diff();
                } else if *tag == "@clipboard" {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        if let Ok(txt) = cb.get_text() {
                            if txt.trim().is_empty() {
                                self.set_toast(s.toast_clipboard_empty);
                            } else {
                                self.chips.push(AttachmentChip {
                                    label: "@clipboard".into(),
                                    path: None,
                                    inline_text: Some(txt),
                                    texture: None,
                                    is_temp_clipboard: false,
                                });
                                self.set_toast(s.toast_clipboard_attached);
                            }
                        } else {
                            self.set_toast(s.toast_clipboard_empty);
                        }
                    }
                } else {
                    let logs = self.swarm.active_worker().tool_logs.join("\n");
                    self.chips.push(AttachmentChip {
                        label: "@recent_errors".into(),
                        path: None,
                        inline_text: Some(logs),
                        texture: None,
                        is_temp_clipboard: false,
                    });
                }
                String::new()
            }
            PopupItem::Slash(cmd, _) => format!("{cmd} "),
        };

        if let Some(idx) = self.input.rfind(|c: char| c.is_whitespace()) {
            self.input.truncate(idx + 1);
            self.input.push_str(&replacement);
        } else {
            self.input = replacement;
        }
        self.popup_selected = 0;
    }

    // -----------------------------------------------------------------------
    // 1. Clean 40px Titlebar (Borderless Monochrome + PanelLeft Sidebar Toggle)
    // -----------------------------------------------------------------------

    fn draw_titlebar(&mut self, ctx: &egui::Context, p: Palette, screen_w: f32) {
        let s = tr(self.lang);
        let is_compact = screen_w < COMPACT_BREAKPOINT;
        let ultra_narrow = screen_w < 460.0;
        let ctx_pct = self
            .swarm
            .active_worker()
            .context_mgr
            .usage_percent()
            .clamp(0.0, 100.0);

        egui::TopBottomPanel::top("custom_titlebar")
            .exact_height(TITLEBAR_HEIGHT)
            .frame(
                Frame::none()
                    .fill(p.bg_canvas)
                    .inner_margin(Margin::symmetric(12.0, 0.0)),
            )
            .show(ctx, |ui| {
                let bar_rect = ui.max_rect();
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;

                    if !self.show_onboarding
                        && !is_compact
                        && icons::ghost_icon_button(
                            ui,
                            Icon::PanelLeft,
                            28.0,
                            !self.sidebar_collapsed,
                            false,
                            s.sidebar_toggle_tooltip,
                        )
                        .clicked()
                    {
                        self.sidebar_collapsed = !self.sidebar_collapsed;
                    }

                    icons::brand_mark_widget(ui, 20.0);
                    if !ultra_narrow {
                        ui.label(
                            RichText::new("gemini-dock")
                                .size(FONT_CONTROL)
                                .strong()
                                .color(p.text_primary),
                        );
                    }

                    if !self.show_onboarding && ctx_pct >= 1.0 && !is_compact {
                        Frame::none()
                            .fill(p.bg_surface)
                            .rounding(Rounding::same(RADIUS_BTN))
                            .inner_margin(Margin::symmetric(8.0, 3.0))
                            .show(ui, |ui| {
                                ui.horizontal_centered(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.label(
                                        RichText::new(format!("CTX {:>2.0}%", ctx_pct))
                                            .size(FONT_META)
                                            .monospace()
                                            .color(p.text_muted),
                                    );
                                    let (bar_r, _) = ui
                                        .allocate_exact_size(Vec2::new(36.0, 4.0), Sense::hover());
                                    ui.painter().rect_filled(
                                        bar_r,
                                        Rounding::same(2.0),
                                        p.bg_surface_active,
                                    );
                                    let fill_w = (bar_r.width() * (ctx_pct / 100.0)).max(2.0);
                                    let fill_r = Rect::from_min_size(
                                        bar_r.min,
                                        Vec2::new(fill_w, bar_r.height()),
                                    );
                                    let bar_col = if ctx_pct >= 80.0 { p.amber } else { p.accent };
                                    ui.painter()
                                        .rect_filled(fill_r, Rounding::same(2.0), bar_col);
                                });
                            })
                            .response
                            .on_hover_text(s.ctx_auto_compact);
                    }

                    let show_inspector_btn = !is_compact && !self.show_onboarding;
                    let show_web_open_btn = !self.show_onboarding
                        && self.app_mode == AppMode::GeminiWeb
                        && !self.show_embedded_web_stage();
                    let web_icon_only = screen_w < 540.0;
                    let web_btn_w = if !show_web_open_btn {
                        0.0
                    } else if web_icon_only {
                        34.0
                    } else {
                        let g = ui.painter().layout_no_wrap(
                            s.web_open_snap_btn.to_string(),
                            FontId::proportional(FONT_META),
                            p.accent_text,
                        );
                        (g.size().x + 36.0).clamp(88.0, 176.0)
                    };
                    let right_w = (if show_inspector_btn { 200.0 } else { 166.0 }) + web_btn_w;
                    let drag_w = (bar_rect.right() - ui.cursor().left() - right_w).max(16.0);
                    let (drag_rect, drag_resp) =
                        ui.allocate_exact_size(Vec2::new(drag_w, 34.0), Sense::click_and_drag());

                    if !self.show_onboarding && screen_w >= 680.0 && drag_w >= 90.0 {
                        if let Some(ws_name) =
                            self.workspace_root.file_name().and_then(|n| n.to_str())
                        {
                            let g = ui.painter().layout_no_wrap(
                                ws_name.to_string(),
                                FontId::proportional(FONT_META),
                                p.text_muted,
                            );
                            let half_w = g.size().x * 0.5 + 8.0;
                            let cx = if bar_rect.center().x - half_w >= drag_rect.left()
                                && bar_rect.center().x + half_w <= drag_rect.right()
                            {
                                bar_rect.center().x
                            } else {
                                drag_rect.center().x
                            };
                            ui.painter().galley(
                                Pos2::new(
                                    cx - g.size().x * 0.5,
                                    drag_rect.center().y - g.size().y * 0.5,
                                ),
                                g,
                                p.text_muted,
                            );
                        }
                    }

                    let ptr_below_resize = match ctx.input(|i| i.pointer.interact_pos()) {
                        Some(pos) => pos.y > RESIZE_BORDER_PX,
                        None => true,
                    };
                    if drag_resp.double_clicked() && ptr_below_resize {
                        self.is_maximized = !self.is_maximized;
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(self.is_maximized));
                    } else if drag_resp.drag_started() && ptr_below_resize {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;

                        if icons::ghost_icon_button(
                            ui,
                            Icon::Close,
                            28.0,
                            false,
                            true,
                            s.close_tooltip,
                        )
                        .clicked()
                        {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }

                        let (max_icon, max_tip) = if self.is_maximized {
                            (Icon::Restore, s.restore_tooltip)
                        } else {
                            (Icon::Maximize, s.max_tooltip)
                        };
                        if icons::ghost_icon_button(ui, max_icon, 28.0, false, false, max_tip)
                            .clicked()
                        {
                            self.is_maximized = !self.is_maximized;
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(self.is_maximized));
                        }

                        if icons::ghost_icon_button(
                            ui,
                            Icon::Minimize,
                            28.0,
                            false,
                            false,
                            s.min_tooltip,
                        )
                        .clicked()
                        {
                            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                        }

                        let (div_r, _) =
                            ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
                        ui.painter().line_segment(
                            [
                                Pos2::new(div_r.center().x, div_r.top()),
                                Pos2::new(div_r.center().x, div_r.bottom()),
                            ],
                            Stroke::new(1.0_f32, p.border_subtle),
                        );

                        if show_inspector_btn
                            && icons::ghost_icon_button(
                                ui,
                                Icon::Inspector,
                                28.0,
                                self.show_inspector,
                                false,
                                s.panel_toggle,
                            )
                            .clicked()
                        {
                            self.show_inspector = !self.show_inspector;
                        }

                        let (dock_icon, dock_tip) = if self.docked_right {
                            (Icon::Undock, s.undock_tooltip)
                        } else {
                            (Icon::DockRight, s.dock_right_tooltip)
                        };
                        if icons::ghost_icon_button(
                            ui,
                            dock_icon,
                            28.0,
                            self.docked_right,
                            false,
                            dock_tip,
                        )
                        .clicked()
                        {
                            let ppp = ctx.pixels_per_point().max(1.0);
                            if !self.docked_right {
                                self.dock_window_right(ctx);
                            } else {
                                self.docked_right = false;
                                let wa = primary_monitor_work_area_pt();
                                let (max_w, max_h) = wa
                                    .map(|(w, h)| ((w * 0.88).max(400.0), (h * 0.88).max(420.0)))
                                    .unwrap_or((WIDE_DEFAULT_WIDTH, WIDE_DEFAULT_HEIGHT));
                                let (restore_pos, restore_sz) =
                                    if let Some((prev_pos, prev_sz)) = self.pre_dock_rect.take() {
                                        let w = prev_sz.x.clamp(400.0, max_w);
                                        let h = prev_sz.y.clamp(420.0, max_h);
                                        let (x, y) = if let Some((wa_w, wa_h)) = wa {
                                            (
                                                prev_pos.x.clamp(0.0, (wa_w - w).max(0.0)),
                                                prev_pos.y.clamp(0.0, (wa_h - h).max(0.0)),
                                            )
                                        } else {
                                            (prev_pos.x.max(0.0), prev_pos.y.max(0.0))
                                        };
                                        (Pos2::new(x, y), Vec2::new(w, h))
                                    } else {
                                        let w = WIDE_DEFAULT_WIDTH.min(max_w);
                                        let h = WIDE_DEFAULT_HEIGHT.min(max_h);
                                        let (x, y) = wa
                                            .map(|(wa_w, wa_h)| {
                                                (
                                                    ((wa_w - w) * 0.5).max(0.0),
                                                    ((wa_h - h) * 0.5).max(0.0),
                                                )
                                            })
                                            .unwrap_or((80.0, 60.0));
                                        (Pos2::new(x, y), Vec2::new(w, h))
                                    };
                                let applied_px = self.native_hwnd.is_some_and(|hwnd| {
                                    set_window_outer_rect_px(
                                        hwnd,
                                        (restore_pos.x * ppp).round() as i32,
                                        (restore_pos.y * ppp).round() as i32,
                                        (restore_sz.x * ppp).round() as i32,
                                        (restore_sz.y * ppp).round() as i32,
                                    )
                                });
                                if !applied_px {
                                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(
                                        restore_pos,
                                    ));
                                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(restore_sz));
                                }
                            }
                        }

                        let pin_icon = if self.always_on_top {
                            Icon::PinFilled
                        } else {
                            Icon::Pin
                        };
                        if icons::ghost_icon_button(
                            ui,
                            pin_icon,
                            28.0,
                            self.always_on_top,
                            false,
                            s.pin_tooltip,
                        )
                        .clicked()
                        {
                            self.always_on_top = !self.always_on_top;
                            if !self.always_on_top {
                                self.fullscreen_yielded = false;
                            }
                            let level = if self.always_on_top {
                                WindowLevel::AlwaysOnTop
                            } else {
                                WindowLevel::Normal
                            };
                            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
                        }

                        if show_web_open_btn
                            && titlebar_web_open_btn(
                                ui,
                                s.web_open_snap_btn,
                                s.web_open_snap_tooltip,
                                web_icon_only,
                                p,
                            )
                            .clicked()
                        {
                            self.launch_and_snap_gemini_web(ctx, false);
                        }
                    });
                });
            });
    }

    fn backend_dot_color(&self, p: Palette) -> Color32 {
        if self.app_mode == AppMode::GeminiWeb {
            return p.green;
        }
        if self.swarm.active_worker().status == WorkerStatus::Error {
            return p.red;
        }
        match self.backend_kind {
            BackendKind::GeminiCli if self.is_gemini_ready() => p.green,
            BackendKind::AntigravityCli if self.agy_cli_ok => p.green,
            BackendKind::LocalOpenAi if matches!(self.local_test, ConnTestState::Ok(_)) => p.green,
            BackendKind::LocalOpenAi => p.accent,
            _ => p.amber,
        }
    }

    // -----------------------------------------------------------------------
    // 2. Labeled Collapsible Sidebar (208px <-> 54px) & Compact Top Strip (<720px)
    // -----------------------------------------------------------------------

    fn start_new_chat(&mut self) {
        self.overlay = OverlayKind::None;
        self.swarm_active_session = false;
        self.swarm.reset_dynamic(&[]);
        if self.app_mode == AppMode::GeminiWeb {
            if let Some(web) = self.embedded_web.as_ref() {
                web.go_home();
            }
        }
    }

    fn toggle_overlay(&mut self, target: OverlayKind) {
        if self.overlay == target {
            self.overlay = OverlayKind::None;
        } else {
            self.overlay = target;
            if target == OverlayKind::Search {
                self.search_needs_focus = true;
                self.search_selected = 0;
                if self.search_query.trim().is_empty() {
                    self.search_tab = SearchTab::Conversations;
                }
            }
        }
    }

    fn open_saved_session(&mut self, session_id: i64) {
        let s = tr(self.lang);
        let session_ws = self
            .saved_sessions
            .iter()
            .find(|r| r.id == session_id)
            .map(|r| r.workspace_root.clone())
            .unwrap_or_default();

        let Some(ref store) = self.store else {
            return;
        };
        if let Ok(msgs) = store.load_messages(session_id) {
            if !session_ws.trim().is_empty() {
                let ws_path = PathBuf::from(session_ws.trim());
                if !same_path_entry(&ws_path, &self.workspace_root) {
                    if ws_path.is_dir() {
                        self.reload_workspace(ws_path);
                    } else {
                        self.set_toast(s.toast_session_workspace_missing);
                    }
                }
            }
            self.swarm_active_session = false;
            self.swarm.reset_dynamic(&[]);
            let w = self.swarm.active_worker_mut();
            w.messages = msgs;
            w.session_db_id = Some(session_id);
            self.overlay = OverlayKind::None;
        }
    }

    fn draw_left_sidebar(&mut self, ctx: &egui::Context, p: Palette) {
        let s = tr(self.lang);
        let collapsed = self.sidebar_collapsed;
        let width = if collapsed {
            SIDEBAR_COLLAPSED_W
        } else {
            SIDEBAR_EXPANDED_W
        };
        let active_ctx_count = self
            .agent_rules
            .iter()
            .filter(|r| self.enabled_rule_paths.contains(&r.path))
            .count()
            + self.pinned_skill_count();
        let active_session_id = self.swarm.active_worker().session_db_id;
        let mut open_session_id: Option<i64> = None;
        let mut delete_session_id: Option<i64> = None;

        egui::SidePanel::left("labeled_sidebar")
            .exact_width(width)
            .resizable(false)
            .frame(
                Frame::none()
                    .fill(p.bg_rail)
                    .inner_margin(Margin::symmetric(if collapsed { 9.0 } else { 10.0 }, 12.0)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;

                if sidebar_nav_item(ui, Icon::NewChat, s.rail_new_chat, false, collapsed, p)
                    .clicked()
                {
                    self.start_new_chat();
                }

                let rules_badge = if active_ctx_count > 0 {
                    Some(active_ctx_count.to_string())
                } else {
                    None
                };
                if sidebar_nav_item_meta(
                    ui,
                    Icon::FileText,
                    s.rail_skills_rules,
                    self.overlay == OverlayKind::SkillsMcp,
                    collapsed,
                    NavMeta {
                        badge: rules_badge.as_deref(),
                        dot: None,
                    },
                    p,
                )
                .clicked()
                {
                    self.toggle_overlay(OverlayKind::SkillsMcp);
                }

                if sidebar_nav_item(
                    ui,
                    Icon::Search,
                    s.rail_search,
                    self.overlay == OverlayKind::Search,
                    collapsed,
                    p,
                )
                .clicked()
                {
                    self.toggle_overlay(OverlayKind::Search);
                }

                if !collapsed {
                    ui.add_space(4.0);
                    settings_row_divider(ui, p);
                    ui.add_space(4.0);

                    let footer_reserve = CONTROL_HEIGHT + 14.0;
                    let list_h = (ui.available_height() - footer_reserve).max(48.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), list_h),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ScrollArea::vertical()
                                .id_salt("sidebar_sessions_scroll")
                                .max_height(list_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    if self.saved_sessions.is_empty() {
                                        ui.add_space(10.0);
                                        ui.horizontal(|ui| {
                                            ui.add_space(8.0);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(s.sidebar_sessions_empty)
                                                        .size(FONT_META)
                                                        .color(p.text_muted),
                                                )
                                                .wrap(),
                                            );
                                        });
                                    } else {
                                        let groups = group_sessions_by_workspace(
                                            &self.saved_sessions,
                                            &self.workspace_root,
                                            s.sessions_default_group,
                                        );
                                        for (g_idx, (group_name, items)) in
                                            groups.into_iter().enumerate()
                                        {
                                            if g_idx > 0 {
                                                ui.add_space(8.0);
                                            }
                                            centered_row(ui, 20.0, |ui| {
                                                ui.add_space(6.0);
                                                ui.spacing_mut().item_spacing.x = 5.0;
                                                paint_inline_icon(
                                                    ui,
                                                    Icon::Folder,
                                                    11.5,
                                                    p.text_muted,
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&group_name)
                                                            .size(11.0)
                                                            .strong()
                                                            .color(p.text_muted),
                                                    )
                                                    .truncate(),
                                                );
                                            });
                                            for rec in items {
                                                let is_active = active_session_id == Some(rec.id);
                                                let (clicked_open, clicked_del) =
                                                    sidebar_session_row(
                                                        ui,
                                                        rec.id,
                                                        &rec.title,
                                                        is_active,
                                                        s.delete_session_tooltip,
                                                        p,
                                                    );
                                                if clicked_del {
                                                    delete_session_id = Some(rec.id);
                                                } else if clicked_open {
                                                    open_session_id = Some(rec.id);
                                                }
                                            }
                                        }
                                    }
                                });
                        },
                    );
                }

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let settings_open = matches!(self.overlay, OverlayKind::Settings(_));
                    if sidebar_nav_item(
                        ui,
                        Icon::Settings,
                        s.rail_settings,
                        settings_open,
                        collapsed,
                        p,
                    )
                    .clicked()
                    {
                        if settings_open {
                            self.overlay = OverlayKind::None;
                        } else {
                            self.overlay = OverlayKind::Settings(SettingsTab::General);
                        }
                    }
                });
            });

        if let Some(sid) = delete_session_id {
            self.delete_saved_session(sid);
        } else if let Some(sid) = open_session_id {
            self.open_saved_session(sid);
        }
    }

    fn draw_compact_nav(&mut self, ctx: &egui::Context, p: Palette) {
        let s = tr(self.lang);
        egui::TopBottomPanel::top("compact_nav")
            .exact_height(38.0)
            .frame(
                Frame::none()
                    .fill(p.bg_rail)
                    .inner_margin(Margin::symmetric(10.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    if icons::ghost_icon_button(
                        ui,
                        Icon::NewChat,
                        28.0,
                        false,
                        false,
                        s.rail_new_chat,
                    )
                    .clicked()
                    {
                        self.start_new_chat();
                    }
                    if icons::ghost_icon_button(
                        ui,
                        Icon::FileText,
                        28.0,
                        self.overlay == OverlayKind::SkillsMcp,
                        false,
                        s.rail_skills_rules,
                    )
                    .clicked()
                    {
                        self.toggle_overlay(OverlayKind::SkillsMcp);
                    }
                    if icons::ghost_icon_button(
                        ui,
                        Icon::Search,
                        28.0,
                        self.overlay == OverlayKind::Search,
                        false,
                        s.rail_search,
                    )
                    .clicked()
                    {
                        self.toggle_overlay(OverlayKind::Search);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let settings_open = matches!(self.overlay, OverlayKind::Settings(_));
                        if icons::ghost_icon_button(
                            ui,
                            Icon::Settings,
                            28.0,
                            settings_open,
                            false,
                            s.rail_settings,
                        )
                        .clicked()
                        {
                            if settings_open {
                                self.overlay = OverlayKind::None;
                            } else {
                                self.overlay = OverlayKind::Settings(SettingsTab::General);
                            }
                        }

                        if icons::ghost_icon_button(
                            ui,
                            Icon::Inspector,
                            28.0,
                            self.show_inspector,
                            false,
                            s.panel_toggle,
                        )
                        .clicked()
                        {
                            self.show_inspector = !self.show_inspector;
                        }
                    });
                });
            });
    }

    // -----------------------------------------------------------------------
    // 3. Collapsible Right Inspector (Diff & Sandboxed Terminal)
    // -----------------------------------------------------------------------

    fn draw_right_inspector(&mut self, ctx: &egui::Context, p: Palette, is_compact: bool) {
        if !self.show_inspector || is_compact || self.show_onboarding {
            return;
        }
        let s = tr(self.lang);
        egui::SidePanel::right("right_inspector")
            .default_width(350.0)
            .width_range(280.0..=520.0)
            .frame(
                Frame::none()
                    .fill(p.bg_rail)
                    .inner_margin(Margin::same(SPACE_CARD_PAD)),
            )
            .show(ctx, |ui| {
                centered_row(ui, CONTROL_HEIGHT, |ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                    if tab_btn(ui, s.diff_tab, self.inspector_tab == InspectorTab::Diff, p)
                        .clicked()
                    {
                        self.inspector_tab = InspectorTab::Diff;
                    }
                    if tab_btn(
                        ui,
                        s.terminal_tab,
                        self.inspector_tab == InspectorTab::Terminal,
                        p,
                    )
                    .clicked()
                    {
                        self.inspector_tab = InspectorTab::Terminal;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::ghost_icon_button(
                            ui,
                            Icon::Close,
                            26.0,
                            false,
                            false,
                            s.close_btn,
                        )
                        .clicked()
                        {
                            self.show_inspector = false;
                        }
                    });
                });
                ui.add_space(SPACE_CARD_GAP);

                match self.inspector_tab {
                    InspectorTab::Diff => {
                        let diff_opt = self.swarm.active_worker().last_diff.clone();
                        if let Some(diff) = diff_opt {
                            ui.label(
                                RichText::new(&diff.path)
                                    .monospace()
                                    .strong()
                                    .size(FONT_CODE)
                                    .color(p.text_primary),
                            );
                            ui.add_space(SPACE_CONTROL_GAP);
                            Frame::none()
                                .fill(p.bg_surface)
                                .rounding(Rounding::same(RADIUS_BTN))
                                .inner_margin(Margin::symmetric(10.0, 8.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}: {}",
                                            s.diff_reason_label, diff.reason
                                        ))
                                        .size(FONT_META)
                                        .color(p.text_secondary),
                                    );
                                });
                            ui.add_space(SPACE_CONTROL_GAP);
                            centered_row(ui, CONTROL_HEIGHT, |ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                                if theme::primary_button(ui, s.apply_btn, &p).clicked() {
                                    ctx.copy_text(diff.unified_diff.clone());
                                    self.set_toast(s.toast_diff_copied);
                                }
                                if theme::secondary_button(ui, s.undo_btn, &p).clicked() {
                                    self.perform_undo_checkpoint();
                                }
                            });
                            ui.add_space(SPACE_CARD_GAP);
                            ScrollArea::both().id_salt("diff_scroll").show(ui, |ui| {
                                Frame::none()
                                    .fill(p.bg_code_body)
                                    .rounding(Rounding::same(RADIUS_CARD))
                                    .inner_margin(Margin::same(12.0))
                                    .show(ui, |ui| {
                                        for line in diff.unified_diff.lines() {
                                            let col = if line.starts_with('+') {
                                                p.green
                                            } else if line.starts_with('-') {
                                                p.red
                                            } else if line.starts_with("@@") {
                                                p.accent_soft
                                            } else {
                                                p.text_secondary
                                            };
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(line)
                                                        .monospace()
                                                        .size(FONT_META)
                                                        .color(col),
                                                )
                                                .selectable(true),
                                            );
                                        }
                                    });
                            });
                        } else {
                            ui.add_space(20.0);
                            ui.label(
                                RichText::new(s.diff_empty)
                                    .size(FONT_CONTROL)
                                    .color(p.text_muted),
                            );
                        }
                    }
                    InspectorTab::Terminal => {
                        let resp = tonal_text_edit(
                            ui,
                            "term_cmd_input",
                            &mut self.term_cmd,
                            s.terminal_placeholder,
                            f32::INFINITY,
                            false,
                            p,
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            let c = self.term_cmd.trim().to_string();
                            self.term_cmd.clear();
                            if !c.is_empty() {
                                self.run_sandbox_command(c, false);
                            }
                        }
                        if self.term_running {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(s.terminal_running)
                                    .size(FONT_META)
                                    .color(p.accent_soft),
                            );
                        }
                        ui.add_space(SPACE_CONTROL_GAP);
                        ScrollArea::vertical()
                            .id_salt("term_scroll")
                            .show(ui, |ui| {
                                let logs = &self.swarm.active_worker().tool_logs;
                                if logs.is_empty() {
                                    ui.label(
                                        RichText::new(s.terminal_empty)
                                            .size(FONT_CONTROL)
                                            .color(p.text_muted),
                                    );
                                } else {
                                    for l in logs {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(l)
                                                    .monospace()
                                                    .size(FONT_META)
                                                    .color(p.text_secondary),
                                            )
                                            .selectable(true),
                                        );
                                    }
                                }
                            });
                    }
                }
            });
    }

    // -----------------------------------------------------------------------
    // 4. First-Run Guided Setup Screen (Single-Screen, Zero Scrollbar at 1120x760)
    // -----------------------------------------------------------------------

    fn draw_onboarding(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: Palette) {
        let s = tr(self.lang);

        ScrollArea::vertical()
            .id_salt("onboarding_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let top_pad = ((ui.available_height() - 560.0) * 0.25).clamp(8.0, 24.0);
                ui.add_space(top_pad);

                centered_column(ui, 640.0, |ui, content_w| {
                    ui.spacing_mut().item_spacing.y = 12.0;

                    // Centered Header
                    ui.allocate_ui_with_layout(
                        Vec2::new(content_w, 0.0),
                        Layout::top_down(Align::Center),
                        |ui| {
                            icons::brand_mark_widget(ui, 38.0);
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(s.setup_title)
                                    .size(21.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.add_space(3.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(s.setup_subtitle)
                                        .size(FONT_CONTROL)
                                        .color(p.text_secondary),
                                )
                                .wrap(),
                            );
                        },
                    );

                    let section_frame = || {
                        Frame::none()
                            .fill(p.bg_surface)
                            .rounding(Rounding::same(RADIUS_CARD))
                            .inner_margin(Margin::symmetric(SPACE_CARD_PAD, 14.0))
                    };
                    let inner_w = (content_w - SPACE_CARD_PAD * 2.0).max(200.0);

                    // Section 1: Language & Theme
                    section_frame().show(ui, |ui| {
                        ui.set_width(inner_w);
                        ui.label(
                            RichText::new(s.setup_step_appearance)
                                .size(FONT_CONTROL)
                                .strong()
                                .color(p.text_primary),
                        );
                        ui.add_space(6.0);

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing =
                                Vec2::new(SPACE_CONTROL_GAP, SPACE_CONTROL_GAP);
                            let mut picked_lang = None;
                            for l in Lang::ALL {
                                if tab_btn(ui, l.native_name(), self.lang == l, p).clicked() {
                                    picked_lang = Some(l);
                                }
                            }
                            if let Some(l) = picked_lang {
                                self.set_lang(ctx, l);
                            }
                        });

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = SPACE_CARD_GAP;
                            let card_w = ((inner_w - SPACE_CARD_GAP) * 0.5).clamp(120.0, 320.0);
                            if theme_mode_card(
                                ui,
                                card_w,
                                46.0,
                                ThemeMode::Dark,
                                s.theme_dark,
                                self.theme_mode == ThemeMode::Dark,
                                p,
                            )
                            .clicked()
                            {
                                self.set_theme(ctx, ThemeMode::Dark);
                            }
                            if theme_mode_card(
                                ui,
                                card_w,
                                46.0,
                                ThemeMode::Light,
                                s.theme_light,
                                self.theme_mode == ThemeMode::Light,
                                p,
                            )
                            .clicked()
                            {
                                self.set_theme(ctx, ThemeMode::Light);
                            }
                        });
                    });

                    // Section 2: Mode Selection (Hero Gemini Web + Collapsible Direct Execution)
                    section_frame().show(ui, |ui| {
                        ui.set_width(inner_w);
                        ui.label(
                            RichText::new(s.setup_step_backend)
                                .size(FONT_CONTROL)
                                .strong()
                                .color(p.text_primary),
                        );
                        ui.add_space(8.0);

                        // Hero Card (Selected by default): Built-in on Windows, paired on Linux
                        let web_active = self.app_mode == AppMode::GeminiWeb;
                        let embedded_supported = EmbeddedGeminiWeb::is_supported();
                        let hero_title = if embedded_supported {
                            s.web_embedded_hero_title
                        } else {
                            s.web_hero_title
                        };
                        let hero_desc = if embedded_supported {
                            s.web_embedded_hero_desc
                        } else {
                            s.web_hero_desc
                        };
                        let hero_badge = if embedded_supported {
                            s.web_embedded_badge.to_string()
                        } else {
                            self.detected_browser_name
                                .as_deref()
                                .map(|b| format!("{b} {}", s.web_browser_detected_suffix))
                                .unwrap_or_else(|| s.web_browser_fallback_badge.to_string())
                        };
                        settings_backend_frame(&p, web_active).show(ui, |ui| {
                            ui.set_width((inner_w - 32.0).max(160.0));
                            ui.add_space(6.0);
                            centered_row(ui, CONTROL_HEIGHT, |ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                                paint_status_dot(ui, p.green);
                                ui.label(
                                    RichText::new(hero_title)
                                        .strong()
                                        .size(FONT_CONTROL)
                                        .color(p.text_primary),
                                );
                                origin_tag(ui, &hero_badge, p);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if web_active {
                                        active_tag(ui, s.login_active_badge, p);
                                    } else if theme::ghost_button(ui, s.web_switch_btn, &p)
                                        .clicked()
                                    {
                                        self.app_mode = AppMode::GeminiWeb;
                                        self.onboarding_direct_expanded = false;
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(hero_desc)
                                        .size(FONT_META)
                                        .color(p.text_secondary),
                                )
                                .wrap(),
                            );
                            if embedded_supported {
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(s.web_login_notice)
                                            .size(FONT_META)
                                            .color(p.amber),
                                    )
                                    .wrap(),
                                );
                                if theme::ghost_button(ui, s.web_login_notice_btn, &p).clicked() {
                                    self.app_mode = AppMode::GeminiWeb;
                                    self.overlay = OverlayKind::None;
                                    if self.finish_onboarding_workspace() {
                                        self.launch_and_snap_gemini_web(ctx, false);
                                    }
                                }
                            }
                            ui.add_space(6.0);
                        });

                        ui.add_space(SPACE_CONTROL_GAP);

                        // Collapsible Secondary Card: Direct Execution (API Key / Local AI / CLI)
                        if collapsible_toggle_btn(
                            ui,
                            s.web_direct_collapsible,
                            self.onboarding_direct_expanded,
                            p,
                        )
                        .clicked()
                        {
                            self.onboarding_direct_expanded = !self.onboarding_direct_expanded;
                            if self.onboarding_direct_expanded {
                                self.app_mode = AppMode::Direct;
                                self.refresh_cli_probes();
                            }
                        }
                        if self.onboarding_direct_expanded {
                            ui.add_space(8.0);
                            self.draw_direct_api_key_card(ui, inner_w, p);
                            ui.add_space(SPACE_CONTROL_GAP);
                            self.draw_other_backends_collapsible(ui, ctx, inner_w, p);
                        }
                    });

                    // Section 3: Workspace Folder + Primary CTA
                    section_frame().show(ui, |ui| {
                        ui.set_width(inner_w);
                        ui.label(
                            RichText::new(s.setup_step_workspace)
                                .size(FONT_CONTROL)
                                .strong()
                                .color(p.text_primary),
                        );
                        if self.workspace_is_unsafe_cwd {
                            ui.add_space(3.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(s.workspace_unsafe_hint)
                                        .size(FONT_META)
                                        .color(p.amber),
                                )
                                .wrap(),
                            );
                        }
                        ui.add_space(6.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(inner_w, CONTROL_HEIGHT),
                            Layout::right_to_left(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                                if theme::secondary_button(ui, s.browse_folder_btn, &p).clicked() {
                                    self.trigger_folder_picker(FolderPickTarget::Workspace);
                                }
                                tonal_text_edit(
                                    ui,
                                    "setup_workspace_input",
                                    &mut self.workspace_input,
                                    "~/projects/...",
                                    f32::INFINITY,
                                    false,
                                    p,
                                );
                            },
                        );
                        ui.add_space(10.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                            if self.app_mode == AppMode::GeminiWeb {
                                if EmbeddedGeminiWeb::is_supported() {
                                    if theme::primary_button(ui, s.web_embedded_start_btn, &p)
                                        .clicked()
                                    {
                                        self.finish_onboarding_workspace();
                                    }
                                } else {
                                    if theme::primary_button(ui, s.web_start_with_btn, &p).clicked()
                                        && self.finish_onboarding_workspace()
                                    {
                                        self.launch_and_snap_gemini_web(ctx, false);
                                    }
                                    if theme::secondary_button(ui, s.web_start_only_btn, &p)
                                        .clicked()
                                    {
                                        self.finish_onboarding_workspace();
                                    }
                                }
                            } else if theme::primary_button(ui, s.setup_start_btn, &p).clicked() {
                                self.finish_onboarding_workspace();
                            }
                        });
                    });
                    ui.add_space(12.0);
                });
            });
    }

    fn finish_onboarding_workspace(&mut self) -> bool {
        let s = tr(self.lang);
        let raw = self.workspace_input.trim();
        if !raw.is_empty() {
            let cand = expand_tilde(raw);
            if !cand.is_dir() {
                self.set_toast(s.toast_workspace_invalid);
                return false;
            }
            if !same_path_entry(&cand, &self.workspace_root) || self.workspace_is_unsafe_cwd {
                self.reload_workspace(cand);
            }
        }
        self.show_onboarding = false;
        self.persist_settings();
        true
    }

    fn draw_direct_api_key_card(&mut self, ui: &mut egui::Ui, inner_w: f32, p: Palette) {
        let s = tr(self.lang);
        let has_key = self.has_direct_gemini_api_key();
        let active = self.app_mode == AppMode::Direct
            && self.backend_kind == BackendKind::GeminiCli
            && has_key;
        let dot_col = match &self.api_key_test {
            ConnTestState::Ok(_) => p.green,
            ConnTestState::Failed(_) => p.red,
            _ if has_key => p.green,
            _ => p.accent,
        };

        settings_backend_frame(&p, active).show(ui, |ui| {
            ui.set_width((inner_w - 32.0).max(160.0));
            ui.add_space(6.0);
            centered_row(ui, CONTROL_HEIGHT, |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                paint_status_dot(ui, dot_col);
                ui.add(
                    egui::Label::new(
                        RichText::new(s.connect_api_key_title)
                            .strong()
                            .size(FONT_CONTROL)
                            .color(p.text_primary),
                    )
                    .wrap(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if matches!(self.api_key_test, ConnTestState::Ok(_))
                        || (has_key && !matches!(self.api_key_test, ConnTestState::Failed(_)))
                    {
                        active_tag(ui, &format!("{} ✓", s.cli_connected), p);
                    }
                });
            });
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(s.connect_api_key_desc)
                        .size(FONT_META)
                        .color(p.text_secondary),
                )
                .wrap(),
            );
            ui.add_space(4.0);
            ui.hyperlink_to(
                RichText::new(s.connect_api_key_get_link)
                    .size(FONT_META)
                    .color(p.accent_text),
                "https://aistudio.google.com/apikey",
            );
            ui.add_space(8.0);

            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), CONTROL_HEIGHT),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                    if has_key && theme::ghost_button(ui, s.clear_btn, &p).clicked() {
                        self.gemini_api_key = None;
                        self.gemini_api_key_from_env = false;
                        self.gemini_api_key_input.clear();
                        self.api_key_test = ConnTestState::Idle;
                        self.gemini_auth_status = probe_gemini_auth_status(None);
                        if !self.show_onboarding {
                            self.persist_settings();
                        }
                        self.set_toast(s.toast_settings_saved);
                    }
                    if theme::primary_button(ui, s.connect_api_key_save_test, &p).clicked() {
                        let clean = self.gemini_api_key_input.trim().to_string();
                        if clean.is_empty() {
                            self.gemini_api_key = None;
                            self.gemini_api_key_from_env = false;
                            self.api_key_test = ConnTestState::Idle;
                            self.gemini_auth_status = probe_gemini_auth_status(None);
                            if !self.show_onboarding {
                                self.persist_settings();
                            }
                            self.set_toast(s.toast_settings_saved);
                        } else {
                            self.gemini_api_key = Some(clean.clone());
                            self.gemini_api_key_from_env = false;
                            self.app_mode = AppMode::Direct;
                            self.set_backend(BackendKind::GeminiCli);
                            if !self.show_onboarding {
                                self.persist_settings();
                            }
                            self.trigger_api_key_test(clean);
                        }
                    }
                    tonal_text_edit(
                        ui,
                        "direct_gemini_api_key_input",
                        &mut self.gemini_api_key_input,
                        "AIza...",
                        f32::INFINITY,
                        true,
                        p,
                    );
                },
            );
            draw_conn_test_state_block(ui, &self.api_key_test, s, p);
            ui.add_space(6.0);
        });
    }

    fn draw_google_cli_card(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        inner_w: f32,
        p: Palette,
    ) {
        let s = tr(self.lang);
        let cli_authed = self.gemini_cli_ok
            && (self.gemini_auth_status == GeminiAuthStatus::Configured
                || matches!(self.gemini_test, ConnTestState::Ok(_)));
        let active = self.app_mode == AppMode::Direct
            && self.backend_kind == BackendKind::GeminiCli
            && !self.has_direct_gemini_api_key();
        let (dot_col, status_lbl, status_col) = if !self.gemini_cli_ok {
            (p.text_muted, s.cli_missing, p.text_muted)
        } else if cli_authed {
            (p.green, s.cli_connected, p.green)
        } else {
            (p.green, s.cli_installed_badge, p.green)
        };

        settings_backend_frame(&p, active).show(ui, |ui| {
            ui.set_width((inner_w - 32.0).max(160.0));
            ui.add_space(6.0);
            centered_row(ui, CONTROL_HEIGHT, |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                paint_status_dot(ui, dot_col);
                ui.label(
                    RichText::new(s.connect_google_title)
                        .strong()
                        .size(FONT_CONTROL)
                        .color(p.text_primary),
                );
                ui.label(RichText::new(status_lbl).size(FONT_META).color(status_col));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if active {
                        active_tag(ui, s.login_active_badge, p);
                    } else if self.gemini_cli_ok
                        && theme::ghost_button(ui, s.login_use_backend_btn, &p).clicked()
                    {
                        self.app_mode = AppMode::Direct;
                        self.set_backend(BackendKind::GeminiCli);
                    }
                });
            });
            ui.add_space(5.0);

            // Concise honest notice on Google's individual OAuth deprecation
            Frame::none()
                .fill(p.amber_tint)
                .rounding(Rounding::same(RADIUS_BTN))
                .inner_margin(Margin::symmetric(10.0, 6.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            RichText::new(s.gemini_cli_oauth_deprecation_note)
                                .size(FONT_META)
                                .color(p.text_secondary),
                        )
                        .wrap(),
                    );
                });
            ui.add_space(8.0);

            // Completely hide npm install command & Install button when gemini CLI is already installed
            if !self.gemini_cli_ok {
                Frame::none()
                    .fill(p.bg_code_body)
                    .rounding(Rounding::same(RADIUS_BTN))
                    .inner_margin(Margin::symmetric(10.0, 5.0))
                    .show(ui, |ui| {
                        centered_row(ui, 26.0, |ui| {
                            ui.label(
                                RichText::new(GEMINI_CLI_INSTALL_CMD)
                                    .monospace()
                                    .size(FONT_META)
                                    .color(p.text_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::ghost_button(ui, s.copy_btn, &p).clicked() {
                                    ctx.copy_text(GEMINI_CLI_INSTALL_CMD.to_string());
                                    self.set_toast(s.toast_install_cmd_copied);
                                }
                            });
                        });
                    });
                ui.add_space(SPACE_CONTROL_GAP);
            }

            let is_installing = matches!(self.gemini_install_state, InstallState::Installing);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(SPACE_CONTROL_GAP, 6.0);
                if self.gemini_cli_ok {
                    if theme::secondary_button(ui, s.login_official_signin_btn, &p).clicked() {
                        self.set_backend(BackendKind::GeminiCli);
                        self.launch_official_gemini_signin();
                    }
                    if theme::ghost_button(ui, s.login_test_btn, &p).clicked() {
                        self.trigger_backend_test(BackendKind::GeminiCli);
                    }
                } else if is_installing {
                    if theme::secondary_button(ui, s.cancel_btn, &p).clicked() {
                        self.gemini_install_cancel.store(true, Ordering::SeqCst);
                    }
                } else if theme::secondary_button(ui, s.login_install_btn, &p).clicked() {
                    self.set_backend(BackendKind::GeminiCli);
                    self.trigger_in_app_gemini_install();
                }
            });
            draw_conn_test_state_block(ui, &self.gemini_test, s, p);
            if !self.gemini_cli_ok
                || !matches!(
                    self.gemini_install_state,
                    InstallState::Idle | InstallState::Installed
                )
            {
                let mut copy_node_cmd = false;
                draw_install_status_inline(
                    ui,
                    &self.gemini_install_state,
                    s,
                    p,
                    &mut copy_node_cmd,
                );
                if copy_node_cmd {
                    let cmd = node_install_command();
                    ctx.copy_text(cmd.to_string());
                    self.set_toast(s.toast_copied);
                }
            }
            ui.add_space(6.0);
        });
    }

    fn draw_other_backends_collapsible(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        inner_w: f32,
        p: Palette,
    ) {
        let s = tr(self.lang);
        if collapsible_toggle_btn(ui, s.connect_other_toggle, self.other_backends_expanded, p)
            .clicked()
        {
            self.other_backends_expanded = !self.other_backends_expanded;
            if self.other_backends_expanded {
                self.refresh_cli_probes();
            }
        }
        if !self.other_backends_expanded {
            return;
        }
        ui.add_space(8.0);

        // 1. Antigravity CLI (agy) Card
        let agy_active =
            self.app_mode == AppMode::Direct && self.backend_kind == BackendKind::AntigravityCli;
        settings_backend_frame(&p, agy_active).show(ui, |ui| {
            ui.set_width((inner_w - 32.0).max(160.0));
            ui.add_space(6.0);
            centered_row(ui, CONTROL_HEIGHT, |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                paint_status_dot(
                    ui,
                    if self.agy_cli_ok {
                        p.green
                    } else {
                        p.text_muted
                    },
                );
                ui.label(
                    RichText::new("Antigravity CLI (agy)")
                        .strong()
                        .size(FONT_CONTROL)
                        .color(p.text_primary),
                );
                ui.label(
                    RichText::new(if self.agy_cli_ok {
                        s.cli_installed_badge
                    } else {
                        s.cli_missing
                    })
                    .size(FONT_META)
                    .color(if self.agy_cli_ok {
                        p.green
                    } else {
                        p.text_muted
                    }),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if agy_active {
                        active_tag(ui, s.login_active_badge, p);
                    } else if self.agy_cli_ok
                        && theme::ghost_button(ui, s.login_use_backend_btn, &p).clicked()
                    {
                        self.app_mode = AppMode::Direct;
                        self.set_backend(BackendKind::AntigravityCli);
                    }
                });
            });
            ui.add_space(5.0);
            if self.agy_cli_ok {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(SPACE_CONTROL_GAP, 6.0);
                    if theme::ghost_button(ui, s.login_test_btn, &p).clicked() {
                        self.trigger_backend_test(BackendKind::AntigravityCli);
                    }
                });
            } else {
                ui.hyperlink_to(
                    RichText::new(s.agy_download_link)
                        .size(FONT_META)
                        .color(p.accent_text),
                    "https://antigravity.google",
                );
            }
            draw_conn_test_state_block(ui, &self.agy_test, s, p);
            ui.add_space(6.0);
        });

        ui.add_space(SPACE_CONTROL_GAP);

        // 2. Gemini CLI (Enterprise / Vertex AI) Card
        self.draw_google_cli_card(ui, ctx, inner_w, p);

        ui.add_space(SPACE_CONTROL_GAP);

        // 3. Local OpenAI-Compatible AI Card with 1-click presets
        let local_active =
            self.app_mode == AppMode::Direct && self.backend_kind == BackendKind::LocalOpenAi;
        let local_dot = if matches!(self.local_test, ConnTestState::Ok(_)) {
            p.green
        } else if matches!(self.local_test, ConnTestState::Failed(_)) {
            p.red
        } else {
            p.accent
        };
        settings_backend_frame(&p, local_active).show(ui, |ui| {
            ui.set_width((inner_w - 32.0).max(160.0));
            ui.add_space(6.0);
            centered_row(ui, CONTROL_HEIGHT, |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                paint_status_dot(ui, local_dot);
                ui.label(
                    RichText::new(s.settings_local_api)
                        .strong()
                        .size(FONT_CONTROL)
                        .color(p.text_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if local_active {
                        active_tag(ui, s.login_active_badge, p);
                    } else if theme::ghost_button(ui, s.login_use_backend_btn, &p).clicked() {
                        self.app_mode = AppMode::Direct;
                        self.set_backend(BackendKind::LocalOpenAi);
                    }
                });
            });
            ui.add_space(6.0);

            // 1-click presets: Ollama / LM Studio / llama.cpp
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for (label, url, model) in [
                    ("Ollama (:11434)", "http://127.0.0.1:11434", "qwen2.5-coder"),
                    ("LM Studio (:1234)", "http://127.0.0.1:1234", "local-model"),
                    ("llama.cpp (:8080)", "http://127.0.0.1:8080", "local-model"),
                ] {
                    let is_cur = self
                        .local_config
                        .base_url
                        .trim()
                        .trim_end_matches('/')
                        .eq_ignore_ascii_case(url);
                    if tab_btn(ui, label, is_cur, p).clicked() {
                        self.local_config.base_url = url.to_string();
                        self.local_config.model = model.to_string();
                        self.set_backend(BackendKind::LocalOpenAi);
                        if !self.show_onboarding {
                            self.persist_settings();
                        }
                    }
                }
            });
            ui.add_space(8.0);

            let card_inner_w = ui.available_width();
            let label_w = 104.0;
            let field_w = (card_inner_w - label_w - SPACE_CONTROL_GAP).max(140.0);

            centered_row(ui, CONTROL_HEIGHT, |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                ui.add_sized(
                    Vec2::new(label_w, CONTROL_HEIGHT),
                    egui::Label::new(
                        RichText::new(s.login_local_url_label)
                            .size(FONT_META)
                            .color(p.text_secondary),
                    ),
                );
                tonal_text_edit(
                    ui,
                    "local_url_input",
                    &mut self.local_config.base_url,
                    "http://127.0.0.1:11434",
                    field_w,
                    false,
                    p,
                );
            });
            ui.add_space(6.0);

            centered_row(ui, CONTROL_HEIGHT, |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                ui.add_sized(
                    Vec2::new(label_w, CONTROL_HEIGHT),
                    egui::Label::new(
                        RichText::new(s.login_local_model_label)
                            .size(FONT_META)
                            .color(p.text_secondary),
                    ),
                );
                tonal_text_edit(
                    ui,
                    "local_model_input",
                    &mut self.local_config.model,
                    "qwen2.5-coder",
                    field_w,
                    false,
                    p,
                );
            });
            ui.add_space(6.0);

            centered_row(ui, CONTROL_HEIGHT, |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                ui.add_sized(
                    Vec2::new(label_w, CONTROL_HEIGHT),
                    egui::Label::new(
                        RichText::new(s.login_local_api_key)
                            .size(FONT_META)
                            .color(p.text_secondary),
                    ),
                );
                tonal_text_edit(
                    ui,
                    "local_key_input",
                    &mut self.local_api_key_input,
                    "",
                    field_w,
                    true,
                    p,
                );
            });
            ui.add_space(8.0);

            let mut sync_and_save_local = false;
            let mut run_local_test = false;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(SPACE_CONTROL_GAP, 6.0);
                if theme::secondary_button(ui, s.save_btn, &p).clicked() {
                    sync_and_save_local = true;
                }
                if theme::ghost_button(ui, s.login_test_btn, &p).clicked() {
                    sync_and_save_local = true;
                    run_local_test = true;
                }
            });
            if sync_and_save_local {
                let key = self.local_api_key_input.trim();
                self.local_api_key_from_env = false;
                self.local_config.api_key = if key.is_empty() {
                    None
                } else {
                    Some(key.to_string())
                };
                self.sync_fallback_local_policy();
                if !self.show_onboarding {
                    self.persist_settings();
                }
                if !run_local_test {
                    self.set_toast(s.toast_settings_saved);
                }
            }
            if run_local_test {
                self.trigger_backend_test(BackendKind::LocalOpenAi);
            }
            draw_conn_test_state_block(ui, &self.local_test, s, p);
            ui.add_space(6.0);
        });
    }

    // -----------------------------------------------------------------------
    // 5a. Single-Window Embedded Gemini Web Stage (WebView2 on Windows)
    // -----------------------------------------------------------------------

    fn draw_embedded_web_stage(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: Palette,
        is_compact: bool,
    ) {
        let s = tr(self.lang);
        let avail_w = ui.available_width();
        let active_ctx_count = self
            .agent_rules
            .iter()
            .filter(|r| self.enabled_rule_paths.contains(&r.path))
            .count()
            + self.pinned_skill_count();
        let icon_only_actions = avail_w < 540.0;

        let mut do_home = false;
        let mut do_reload = false;
        let mut do_record = false;
        let mut do_external = false;
        let mut open_skills = false;
        let mut toggled_wf: Option<WorkflowKind> = None;

        // Thin 34px Top Bar right above the embedded WebView2 surface
        Frame::none()
            .fill(p.bg_surface)
            .rounding(Rounding {
                nw: RADIUS_CARD,
                ne: RADIUS_CARD,
                sw: 0.0,
                se: 0.0,
            })
            .stroke(Stroke::new(1.0_f32, p.border_subtle))
            .inner_margin(Margin::symmetric(10.0, 0.0))
            .show(ui, |ui| {
                ui.set_width((avail_w - 20.0).max(120.0));
                centered_row(ui, EMBEDDED_WEB_BAR_H, |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    paint_status_dot(ui, p.green);
                    ui.label(
                        RichText::new(s.mode_gemini_web)
                            .strong()
                            .size(FONT_CONTROL)
                            .color(p.text_primary),
                    );
                    if !is_compact && avail_w >= 520.0 {
                        origin_tag(ui, s.web_persistent_login_tag, p);
                    }
                    if active_ctx_count > 0 && avail_w >= 460.0 {
                        let ctx_lbl = format!("{} {active_ctx_count}", s.rail_skills_rules);
                        if footer_action_btn(ui, Icon::FileText, &ctx_lbl, false, p).clicked() {
                            open_skills = true;
                        }
                    }
                    if avail_w >= 760.0 {
                        for wf in [WorkflowKind::Plan, WorkflowKind::Review, WorkflowKind::Fix] {
                            let active = self.active_workflows.contains(&wf);
                            let resp =
                                embedded_wf_chip(ui, wf.cmd(), active, p).on_hover_text(wf.desc(s));
                            if resp.clicked() {
                                toggled_wf = Some(wf);
                            }
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        if icon_only_actions {
                            if icons::ghost_icon_button(
                                ui,
                                Icon::Handoff,
                                24.0,
                                false,
                                false,
                                s.web_external_tooltip,
                            )
                            .clicked()
                            {
                                do_external = true;
                            }
                            if icons::ghost_icon_button(
                                ui,
                                Icon::Copy,
                                24.0,
                                false,
                                false,
                                s.web_record_reply_tooltip,
                            )
                            .clicked()
                            {
                                do_record = true;
                            }
                            if icons::ghost_icon_button(
                                ui,
                                Icon::Refresh,
                                24.0,
                                false,
                                false,
                                s.web_reload_btn,
                            )
                            .clicked()
                            {
                                do_reload = true;
                            }
                            if icons::ghost_icon_button(
                                ui,
                                Icon::Spark,
                                24.0,
                                false,
                                false,
                                s.web_home_btn,
                            )
                            .clicked()
                            {
                                do_home = true;
                            }
                        } else {
                            if footer_action_btn(ui, Icon::Handoff, s.web_external_btn, false, p)
                                .on_hover_text(s.web_external_tooltip)
                                .clicked()
                            {
                                do_external = true;
                            }
                            if footer_action_btn(ui, Icon::Copy, s.web_record_short_btn, false, p)
                                .on_hover_text(s.web_record_reply_tooltip)
                                .clicked()
                            {
                                do_record = true;
                            }
                            if footer_action_btn(ui, Icon::Refresh, s.web_reload_btn, false, p)
                                .on_hover_text(s.web_reload_btn)
                                .clicked()
                            {
                                do_reload = true;
                            }
                            if footer_action_btn(ui, Icon::Spark, s.web_home_btn, false, p)
                                .on_hover_text(s.web_home_btn)
                                .clicked()
                            {
                                do_home = true;
                            }
                        }
                    });
                });
            });

        // Honest login guidance: Google may refuse sign-in inside an embedded WebView. We never
        // spoof the User-Agent or hook private endpoints — offer the zero-risk official browser
        // Chrome/Edge `--app` split window instead.
        if EmbeddedGeminiWeb::is_supported() && rect_available_banner(avail_w) {
            let banner_resp = Frame::none()
                .fill(p.amber_tint)
                .rounding(Rounding {
                    nw: 0.0,
                    ne: 0.0,
                    sw: 0.0,
                    se: 0.0,
                })
                .inner_margin(Margin::symmetric(10.0, 5.0))
                .show(ui, |ui| {
                    ui.set_width((avail_w - 20.0).max(120.0));
                    let mut btn_clicked = false;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                        paint_status_dot(ui, p.amber);
                        ui.add(
                            egui::Label::new(
                                RichText::new(s.web_login_notice)
                                    .size(FONT_META)
                                    .color(p.text_secondary),
                            )
                            .wrap(),
                        );
                        if footer_action_btn(ui, Icon::Handoff, s.web_login_notice_btn, false, p)
                            .clicked()
                        {
                            btn_clicked = true;
                        }
                    });
                    btn_clicked
                })
                .inner;
            if banner_resp {
                self.launch_and_snap_gemini_web(ctx, false);
            }
        }

        if let Some(wf) = toggled_wf {
            self.toggle_workflow(wf);
        }
        if open_skills {
            self.toggle_overlay(OverlayKind::SkillsMcp);
        }
        if do_home {
            if let Some(web) = self.embedded_web.as_ref() {
                web.go_home();
            }
        }
        if do_reload {
            if let Some(web) = self.embedded_web.as_ref() {
                web.reload();
            }
        }
        if do_record {
            self.record_gemini_web_reply_from_clipboard();
        }
        if do_external {
            self.launch_and_snap_gemini_web(ctx, false);
        }

        // Remaining center space: WebView2 native child HWND viewport
        let rem = ui.available_size();
        let viewport_size = Vec2::new(rem.x.max(1.0), rem.y.max(1.0));
        let (rect, _) = ui.allocate_exact_size(viewport_size, Sense::hover());
        let vp_rounding = Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: RADIUS_CARD,
            se: RADIUS_CARD,
        };
        ui.painter().rect_filled(rect, vp_rounding, p.bg_code_body);
        ui.painter()
            .rect_stroke(rect, vp_rounding, Stroke::new(1.0_f32, p.border_subtle));

        let blocked = self.is_webview_blocked(ctx);
        let ppp = ctx.pixels_per_point().max(1.0);
        let (x, y, w, h) = rect_to_physical_px(rect, ppp);

        if !self.screenshot_mode && !blocked && rect.width() >= 24.0 && rect.height() >= 24.0 {
            if self.embedded_web.is_none() && !self.embedded_web_init_attempted {
                if let Some(hwnd) = self.native_hwnd {
                    self.embedded_web_init_attempted = true;
                    match EmbeddedGeminiWeb::create(hwnd, x, y, w, h, true) {
                        Ok(web) => {
                            self.embedded_web = Some(web);
                        }
                        Err(err) => {
                            self.embedded_web_error = Some(err);
                            self.set_toast(s.toast_web_embedded_fallback);
                        }
                    }
                }
            }
            if let Some(web) = self.embedded_web.as_mut() {
                web.set_bounds_px(x, y, w, h);
                web.set_visible(true);
            }
        } else if let Some(web) = self.embedded_web.as_mut() {
            web.set_visible(false);
        }

        // Subtle placeholder card for screenshot demo or while native WebView2 is absent
        let show_placeholder = (self.screenshot_mode || self.embedded_web.is_none())
            && !blocked
            && rect.height() >= 140.0;
        if show_placeholder {
            let card_w = (rect.width() - 48.0).clamp(240.0, 480.0);
            let card_h = (rect.height() - 32.0).clamp(120.0, 210.0);
            let card_rect = Rect::from_center_size(rect.center(), Vec2::new(card_w, card_h));
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                Frame::none()
                    .fill(p.bg_surface)
                    .rounding(Rounding::same(RADIUS_CARD))
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(Margin::symmetric(20.0, 18.0))
                    .show(ui, |ui| {
                        ui.set_width((card_w - 40.0).max(160.0));
                        ui.vertical_centered(|ui| {
                            icons::brand_mark_widget(ui, 30.0);
                            ui.add_space(8.0);
                            origin_tag(ui, "https://gemini.google.com/app", p);
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(s.web_embedded_stage_title)
                                    .strong()
                                    .size(FONT_SECTION)
                                    .color(p.text_primary),
                            );
                            ui.add_space(5.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(s.web_embedded_stage_desc)
                                        .size(FONT_META)
                                        .color(p.text_secondary),
                                )
                                .wrap(),
                            );
                            ui.add_space(10.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                origin_tag(ui, s.web_embedded_badge, p);
                                origin_tag(ui, s.web_persistent_login_tag, p);
                                origin_tag(ui, s.settings_secret_guard_title, p);
                            });
                        });
                    });
            });
        }
    }

    // -----------------------------------------------------------------------
    // 5. Inviting Empty State + Workflow Chips + Quick-Start Cards
    // -----------------------------------------------------------------------

    fn draw_welcome(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: Palette,
        is_compact: bool,
    ) {
        let s = tr(self.lang);

        ScrollArea::vertical()
            .id_salt("welcome_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let top_pad = if is_compact {
                    20.0
                } else {
                    ((ui.available_height() - 360.0) * 0.28).clamp(24.0, 88.0)
                };
                ui.add_space(top_pad);

                let mut toggled_wf: Option<WorkflowKind> = None;
                let mut clicked_prompt: Option<String> = None;

                centered_column(ui, 660.0, |ui, content_w| {
                    // 1. Centered Hero: Icon + Heading + Subtitle
                    ui.allocate_ui_with_layout(
                        Vec2::new(content_w, 0.0),
                        Layout::top_down(Align::Center),
                        |ui| {
                            icons::brand_mark_widget(ui, 40.0);
                            ui.add_space(12.0);
                            ui.label(
                                RichText::new(s.welcome_title)
                                    .size(if is_compact { 20.0 } else { FONT_WELCOME })
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.add_space(6.0);
                            let sub_w = content_w.min(520.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(sub_w, 0.0),
                                Layout::top_down(Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(s.welcome_sub)
                                                .size(FONT_CONTROL)
                                                .color(p.text_secondary),
                                        )
                                        .wrap(),
                                    );
                                },
                            );
                        },
                    );

                    ui.add_space(22.0);

                    // 2. Centered Combinable Multi-Mode Workflow Chips
                    ui.allocate_ui_with_layout(
                        Vec2::new(content_w, 0.0),
                        Layout::top_down(Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new(s.workflow_section_label)
                                    .size(FONT_META)
                                    .strong()
                                    .color(p.text_muted),
                            );
                        },
                    );
                    ui.add_space(8.0);

                    let mut chip_sizes: Vec<(WorkflowKind, f32)> =
                        Vec::with_capacity(WorkflowKind::ALL.len());
                    for wf in WorkflowKind::ALL {
                        let g = ui.painter().layout_no_wrap(
                            wf.cmd().to_string(),
                            FontId::monospace(FONT_META),
                            p.text_primary,
                        );
                        chip_sizes.push((wf, g.size().x + 20.0));
                    }

                    let mut wf_rows: Vec<Vec<(WorkflowKind, f32)>> = Vec::new();
                    let mut cur_row: Vec<(WorkflowKind, f32)> = Vec::new();
                    let mut cur_w = 0.0_f32;
                    for (wf, cw) in chip_sizes {
                        let add_w = if cur_row.is_empty() {
                            cw
                        } else {
                            SPACE_CONTROL_GAP + cw
                        };
                        if !cur_row.is_empty() && cur_w + add_w > content_w {
                            wf_rows.push(std::mem::take(&mut cur_row));
                            cur_w = 0.0;
                        }
                        cur_w += if cur_row.is_empty() {
                            cw
                        } else {
                            SPACE_CONTROL_GAP + cw
                        };
                        cur_row.push((wf, cw));
                    }
                    if !cur_row.is_empty() {
                        wf_rows.push(cur_row);
                    }

                    for (r_idx, row) in wf_rows.into_iter().enumerate() {
                        if r_idx > 0 {
                            ui.add_space(6.0);
                        }
                        let row_w: f32 = row.iter().map(|(_, w)| *w).sum::<f32>()
                            + SPACE_CONTROL_GAP * (row.len().saturating_sub(1) as f32);
                        let row_pad = ((content_w - row_w) * 0.5).max(0.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            if row_pad > 0.0 {
                                ui.add_space(row_pad);
                            }
                            for (c_idx, (wf, _)) in row.into_iter().enumerate() {
                                if c_idx > 0 {
                                    ui.add_space(SPACE_CONTROL_GAP);
                                }
                                let active = self.active_workflows.contains(&wf);
                                if workflow_chip(ui, wf.cmd(), wf.desc(s), active, p).clicked() {
                                    toggled_wf = Some(wf);
                                }
                            }
                        });
                    }

                    ui.add_space(20.0);

                    // 3. Three Borderless Tonal Quick-Start Cards (exact content_w symmetry)
                    let cards = [
                        (
                            Icon::Spark,
                            s.card_review_title,
                            s.card_review_desc,
                            s.card_review_prompt,
                        ),
                        (
                            Icon::Bolt,
                            s.card_bug_title,
                            s.card_bug_desc,
                            s.card_bug_prompt,
                        ),
                        (
                            Icon::Folder,
                            s.card_folder_title,
                            s.card_folder_desc,
                            s.card_folder_prompt,
                        ),
                    ];

                    let stack_cards = is_compact || content_w < 540.0;
                    if stack_cards {
                        for (idx, (icon, title, desc, prompt)) in cards.into_iter().enumerate() {
                            if idx > 0 {
                                ui.add_space(SPACE_CONTROL_GAP);
                            }
                            if quick_card(ui, content_w, 68.0, icon, title, desc, p).clicked() {
                                clicked_prompt = Some(prompt.to_string());
                            }
                        }
                    } else {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let card_w = ((content_w - SPACE_CARD_GAP * 2.0) / 3.0).max(160.0);
                            for (i, (icon, title, desc, prompt)) in cards.into_iter().enumerate() {
                                if i > 0 {
                                    ui.add_space(SPACE_CARD_GAP);
                                }
                                if quick_card(ui, card_w, 108.0, icon, title, desc, p).clicked() {
                                    clicked_prompt = Some(prompt.to_string());
                                }
                            }
                        });
                    }

                    // 4. Centered Shortcut Hint Bar
                    if !is_compact {
                        ui.add_space(20.0);
                        let hint_text = self.format_shortcut_hint_bar();
                        ui.allocate_ui_with_layout(
                            Vec2::new(content_w, 0.0),
                            Layout::top_down(Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(hint_text)
                                            .size(FONT_META)
                                            .color(p.text_muted),
                                    )
                                    .wrap(),
                                );
                            },
                        );
                    }
                    ui.add_space(12.0);
                });

                if let Some(wf) = toggled_wf {
                    self.toggle_workflow(wf);
                    self.composer_needs_focus = true;
                } else if let Some(prompt) = clicked_prompt {
                    self.try_send_input(ctx, Some(prompt));
                }
            });
    }

    // -----------------------------------------------------------------------
    // 6. Editorial Chat Stream (Borderless Bubbles + Dynamic /swarm Strip)
    // -----------------------------------------------------------------------

    fn draw_chat_stream(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: Palette,
        is_compact: bool,
    ) {
        let s = tr(self.lang);
        let now = ui.input(|i| i.time);
        let dark_mode = self.theme_mode.is_dark();
        let active_worker_idx = self.swarm.active_index;
        let copied_msg = self.copied_msg_idx;
        let mut pending_action: Option<ChatAction> = None;
        let mut switch_worker_to: Option<usize> = None;

        let avail_w = ui.available_width();
        let content_w = if is_compact {
            avail_w
        } else {
            avail_w.min(CHAT_MAX_WIDTH)
        };
        let side_pad = ((avail_w - content_w) * 0.5).max(0.0);

        // Quiet inline dynamic `/swarm` subtask progress strip when >1 subtask active
        if self.swarm_active_session && self.swarm.workers.len() > 1 {
            ui.horizontal(|ui| {
                ui.add_space(side_pad);
                Frame::none()
                    .fill(p.bg_surface)
                    .rounding(Rounding::same(RADIUS_CARD))
                    .inner_margin(Margin::symmetric(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.set_width((content_w - 24.0).max(180.0));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(SPACE_CONTROL_GAP, 4.0);
                            paint_inline_icon(ui, Icon::Swarm, 14.0, p.accent_text);
                            ui.label(
                                RichText::new(s.swarm_progress_hdr)
                                    .size(FONT_META)
                                    .strong()
                                    .color(p.text_muted),
                            );
                            for (idx, worker) in self.swarm.workers.iter().enumerate() {
                                let selected = idx == active_worker_idx;
                                let dot_col = match worker.status {
                                    WorkerStatus::Running => p.accent,
                                    WorkerStatus::Done => p.green,
                                    WorkerStatus::Error => p.red,
                                    WorkerStatus::WaitingApproval => p.amber,
                                    WorkerStatus::Idle | WorkerStatus::Cancelled => p.text_muted,
                                };
                                let lbl = format!(
                                    "{} · {}",
                                    worker.title,
                                    worker_status_label(worker.status, s)
                                );
                                if subtask_chip(ui, &lbl, dot_col, selected, p).clicked() {
                                    switch_worker_to = Some(idx);
                                }
                            }
                        });
                    });
            });
            ui.add_space(SPACE_CONTROL_GAP);
        }

        if let Some(idx) = switch_worker_to {
            self.swarm.active_index = idx;
        }
        let active_worker_idx = self.swarm.active_index;

        ScrollArea::vertical()
            .id_salt(("chat_stream", active_worker_idx))
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let w = &self.swarm.workers[active_worker_idx];
                let has_diff = w.last_diff.is_some();
                let msg_count = w.messages.len();

                ui.horizontal(|ui| {
                    ui.add_space(side_pad);
                    ui.vertical(|ui| {
                        ui.set_width(content_w);
                        ui.set_max_width(content_w);

                        if let Some(ref banner) = w.compaction_banner {
                            Frame::none()
                                .fill(p.bg_surface)
                                .rounding(Rounding::same(RADIUS_BTN))
                                .inner_margin(Margin::symmetric(12.0, 8.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(banner)
                                            .size(FONT_META)
                                            .color(p.text_secondary),
                                    );
                                });
                            ui.add_space(SPACE_CARD_GAP);
                        }

                        for (idx, msg) in w.messages.iter().enumerate() {
                            match msg.role {
                                MessageRole::User => {
                                    let bubble_max = (content_w * 0.85).max(160.0);
                                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                                        Frame::none()
                                            .fill(p.bg_surface_elevated)
                                            .rounding(Rounding::same(RADIUS_CARD))
                                            .inner_margin(Margin::symmetric(14.0, 10.0))
                                            .show(ui, |ui| {
                                                ui.set_max_width(bubble_max);
                                                ui.with_layout(
                                                    Layout::top_down(Align::LEFT),
                                                    |ui| {
                                                        render_user_message_content(
                                                            ui,
                                                            &msg.content,
                                                            p,
                                                        );
                                                    },
                                                );
                                            })
                                            .response
                                            .on_hover_text(s.role_you);
                                    });
                                    ui.add_space(SPACE_CARD_GAP);
                                }
                                MessageRole::System | MessageRole::Tool => {
                                    Frame::none()
                                        .fill(p.bg_surface)
                                        .rounding(Rounding::same(RADIUS_BTN))
                                        .inner_margin(Margin::symmetric(12.0, 6.0))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(&msg.content)
                                                    .size(FONT_META)
                                                    .color(p.text_muted),
                                            );
                                        });
                                    ui.add_space(SPACE_CARD_GAP);
                                }
                                MessageRole::Assistant => {
                                    centered_row(ui, 20.0, |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        icons::brand_mark_widget(ui, 16.0);
                                        ui.label(
                                            RichText::new(s.role_assistant)
                                                .size(FONT_META)
                                                .strong()
                                                .color(p.text_secondary),
                                        );
                                    });
                                    ui.add_space(6.0);

                                    let md_labels = MarkdownLabels {
                                        copy: s.copy_btn,
                                        copied: s.copied_btn,
                                    };
                                    let md_out = markdown::render_markdown(
                                        ui,
                                        ("msg_md", active_worker_idx, idx),
                                        &msg.content,
                                        md_labels,
                                        dark_mode,
                                    );
                                    if md_out.copied_code {
                                        pending_action =
                                            Some(ChatAction::Toast(s.toast_copied.to_string()));
                                    }

                                    ui.add_space(SPACE_CONTROL_GAP);
                                    let is_copied = match copied_msg {
                                        Some((ci, ts)) => {
                                            ci == idx && now >= ts && (now - ts) < COPY_BADGE_SECS
                                        }
                                        None => false,
                                    };
                                    if is_copied {
                                        ctx.request_repaint_after(Duration::from_millis(250));
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        let copy_lbl =
                                            if is_copied { s.copied_btn } else { s.copy_btn };
                                        let copy_icon =
                                            if is_copied { Icon::Check } else { Icon::Copy };
                                        if footer_action_btn(ui, copy_icon, copy_lbl, is_copied, p)
                                            .clicked()
                                        {
                                            pending_action = Some(ChatAction::CopyText {
                                                msg_idx: idx,
                                                text: msg.content.clone(),
                                            });
                                        }

                                        if footer_action_btn(
                                            ui,
                                            Icon::Handoff,
                                            s.copy_handoff_btn,
                                            false,
                                            p,
                                        )
                                        .on_hover_text(s.copy_handoff_tooltip)
                                        .clicked()
                                        {
                                            pending_action =
                                                Some(ChatAction::CopyHandoff { msg_idx: idx });
                                        }

                                        if footer_action_btn(ui, Icon::Retry, s.retry_btn, false, p)
                                            .clicked()
                                        {
                                            pending_action = Some(ChatAction::RetryFrom(idx));
                                        }

                                        if has_diff
                                            && idx + 1 == msg_count
                                            && footer_action_btn(
                                                ui,
                                                Icon::Undo,
                                                s.undo_btn,
                                                false,
                                                p,
                                            )
                                            .clicked()
                                        {
                                            pending_action = Some(ChatAction::UndoCheckpoint);
                                        }
                                    });
                                    if idx + 1 < msg_count {
                                        ui.add_space(20.0);
                                    } else {
                                        ui.add_space(4.0);
                                    }
                                }
                            }
                        }

                        if self.app_mode == AppMode::GeminiWeb && msg_count > 0 {
                            Frame::none()
                                .fill(p.bg_surface)
                                .rounding(Rounding::same(RADIUS_CARD))
                                .inner_margin(Margin::symmetric(10.0, 6.0))
                                .show(ui, |ui| {
                                    ui.set_width((content_w - 20.0).max(160.0));
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                        paint_status_dot(ui, p.green);
                                        ui.label(
                                            RichText::new(s.web_bar_hint)
                                                .size(FONT_META)
                                                .strong()
                                                .color(p.text_muted),
                                        );
                                        if footer_action_btn(
                                            ui,
                                            Icon::FileText,
                                            s.web_record_reply_btn,
                                            true,
                                            p,
                                        )
                                        .on_hover_text(s.web_record_reply_tooltip)
                                        .clicked()
                                        {
                                            pending_action = Some(ChatAction::WebRecordReply);
                                        }
                                        if footer_action_btn(
                                            ui,
                                            Icon::Copy,
                                            s.web_recopy_btn,
                                            false,
                                            p,
                                        )
                                        .clicked()
                                        {
                                            pending_action = Some(ChatAction::WebRecopyLast);
                                        }
                                        if footer_action_btn(
                                            ui,
                                            Icon::Handoff,
                                            s.web_focus_btn,
                                            false,
                                            p,
                                        )
                                        .clicked()
                                        {
                                            pending_action = Some(ChatAction::WebFocusWindow);
                                        }
                                    });
                                });
                            ui.add_space(SPACE_CONTROL_GAP);
                        }

                        if w.status == WorkerStatus::Running {
                            Frame::none()
                                .fill(p.bg_surface)
                                .rounding(Rounding::same(RADIUS_BTN))
                                .inner_margin(Margin::symmetric(12.0, 6.0))
                                .show(ui, |ui| {
                                    centered_row(ui, 24.0, |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        paint_status_dot(ui, p.accent);
                                        let act = w
                                            .active_activity
                                            .as_deref()
                                            .unwrap_or(s.thinking_label);
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {} · {:.1}s",
                                                s.running_label,
                                                act,
                                                w.elapsed_secs()
                                            ))
                                            .size(FONT_META)
                                            .color(p.text_secondary),
                                        );
                                        if footer_action_btn(ui, Icon::Stop, s.stop, false, p)
                                            .clicked()
                                        {
                                            pending_action = Some(ChatAction::StopActive);
                                        }
                                    });
                                });
                            ctx.request_repaint_after(Duration::from_millis(120));
                            ui.add_space(SPACE_CARD_GAP);
                        }

                        if let Some(ref pend) = w.pending_approval {
                            Frame::none()
                                .fill(p.red_tint)
                                .rounding(Rounding::same(RADIUS_CARD))
                                .inner_margin(Margin::same(SPACE_CARD_PAD))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(s.approval_title)
                                            .strong()
                                            .size(FONT_CONTROL)
                                            .color(p.red),
                                    );
                                    ui.label(
                                        RichText::new(&pend.reason)
                                            .size(FONT_META)
                                            .color(p.text_secondary),
                                    );
                                    ui.add_space(6.0);
                                    ui.code(format!("$ {}", pend.command));
                                    ui.add_space(SPACE_CONTROL_GAP);
                                    let cmd_c = pend.command.clone();
                                    centered_row(ui, CONTROL_HEIGHT, |ui| {
                                        ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                                        if theme::primary_button(ui, s.allow_btn, &p).clicked() {
                                            pending_action = Some(ChatAction::AllowShell(cmd_c));
                                        }
                                        if theme::secondary_button(ui, s.deny_btn, &p).clicked() {
                                            pending_action = Some(ChatAction::DenyShell);
                                        }
                                    });
                                });
                            ui.add_space(SPACE_CARD_GAP);
                        }
                    });
                });
            });

        if let Some(act) = pending_action {
            match act {
                ChatAction::CopyText { msg_idx, text } => {
                    ctx.copy_text(text);
                    self.copied_msg_idx = Some((msg_idx, now));
                    self.set_toast(s.toast_copied);
                }
                ChatAction::CopyHandoff { msg_idx } => {
                    let block = self.format_handoff_markdown(msg_idx);
                    ctx.copy_text(block);
                    self.set_toast(s.toast_handoff_copied);
                }
                ChatAction::RetryFrom(msg_idx) => {
                    let retry_prompt = self.swarm.active_worker().messages[..msg_idx]
                        .iter()
                        .rev()
                        .find(|m| m.role == MessageRole::User)
                        .map(|m| m.content.clone());
                    if let Some(prompt) = retry_prompt {
                        self.dispatch_prompt(prompt, false);
                    }
                }
                ChatAction::UndoCheckpoint => {
                    self.perform_undo_checkpoint();
                }
                ChatAction::StopActive => {
                    self.swarm.stop_active();
                    self.set_toast(s.toast_stopped);
                }
                ChatAction::AllowShell(cmd) => {
                    self.run_sandbox_command(cmd, true);
                }
                ChatAction::DenyShell => {
                    let aw = self.swarm.active_worker_mut();
                    aw.pending_approval = None;
                    aw.status = WorkerStatus::Idle;
                }
                ChatAction::WebRecordReply => {
                    self.record_gemini_web_reply_from_clipboard();
                }
                ChatAction::WebRecopyLast => {
                    let fallback_last_user = self
                        .swarm
                        .active_worker()
                        .messages
                        .iter()
                        .rev()
                        .find(|m| m.role == MessageRole::User)
                        .map(|m| m.content.clone());
                    if let Some(bundle) = self.last_web_bundle.clone().or(fallback_last_user) {
                        self.copy_text_to_clipboard_now(&bundle);
                        self.set_toast(s.toast_copied);
                    }
                }
                ChatAction::WebFocusWindow => {
                    self.focus_gemini_web_only(ctx, false);
                }
                ChatAction::Toast(msg) => {
                    self.set_toast(msg);
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // 7. Borderless Composer + Active Rules Indicator + Auto-Edit Toggle
    // -----------------------------------------------------------------------

    fn draw_composer(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: Palette,
        is_compact: bool,
    ) {
        let s = tr(self.lang);
        let avail_w = ui.available_width();
        let content_w = if is_compact {
            avail_w
        } else {
            avail_w.min(CHAT_MAX_WIDTH)
        };
        let side_pad = ((avail_w - content_w) * 0.5).max(0.0);

        let (trigger, popup_query, popup_items) = self.compute_autocomplete();
        if popup_query != self.last_popup_query {
            self.last_popup_query = popup_query;
            self.popup_selected = 0;
        }
        let mut popup_applied = false;
        if !popup_items.is_empty() {
            if self.popup_selected >= popup_items.len() {
                self.popup_selected = popup_items.len() - 1;
            }
            if self.composer_focused_last_frame && !self.ime_composing {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                    self.popup_selected = (self.popup_selected + 1) % popup_items.len();
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
                    self.popup_selected =
                        (self.popup_selected + popup_items.len() - 1) % popup_items.len();
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
                    if let Some(sel) = popup_items.get(self.popup_selected).cloned() {
                        self.apply_popup_selection(&sel);
                        popup_applied = true;
                    }
                }
            }
        }

        // Visibly verifiable active workflows, pinned skills & enabled rules above composer
        self.draw_active_context_bar(ui, side_pad, content_w, p);

        // Sleek 1-line unconnected banner when Direct mode has no configured backend
        if self.app_mode == AppMode::Direct && !self.has_connected_backend() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if side_pad > 0.0 {
                    ui.add_space(side_pad);
                }
                Frame::none()
                    .fill(p.amber_tint)
                    .rounding(Rounding::same(RADIUS_CARD))
                    .inner_margin(Margin::symmetric(12.0, 6.0))
                    .show(ui, |ui| {
                        ui.set_width((content_w - 24.0).max(180.0));
                        centered_row(ui, 28.0, |ui| {
                            ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                            paint_status_dot(ui, p.amber);
                            ui.label(
                                RichText::new(s.unconnected_banner_msg)
                                    .size(FONT_META)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::primary_button(ui, s.unconnected_banner_cta, &p).clicked()
                                {
                                    self.overlay = OverlayKind::Settings(SettingsTab::Account);
                                }
                            });
                        });
                    });
            });
            ui.add_space(6.0);
        }

        // Inline Secret Guard Banner (borderless tonal alert)
        if !self.pending_secret_hits.is_empty() {
            let mut kinds: Vec<&str> = self.pending_secret_hits.iter().map(|h| h.kind).collect();
            kinds.sort_unstable();
            kinds.dedup();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if side_pad > 0.0 {
                    ui.add_space(side_pad);
                }
                Frame::none()
                    .fill(p.amber_tint)
                    .rounding(Rounding::same(RADIUS_CARD))
                    .inner_margin(Margin::symmetric(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width((content_w - 24.0).max(180.0));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                                paint_inline_icon(ui, Icon::Shield, 15.0, p.amber);
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {}",
                                        s.secret_guard_title,
                                        kinds.join(", ")
                                    ))
                                    .size(FONT_META)
                                    .strong()
                                    .color(p.amber),
                                );
                                if theme::primary_button(ui, s.secret_mask_send, &p).clicked() {
                                    if let Some(prompt) = self.pending_secret_prompt.take() {
                                        let wfs =
                                            std::mem::take(&mut self.pending_secret_workflows);
                                        let skip_fetch = self.pending_secret_skip_async_fetch;
                                        self.pending_secret_skip_async_fetch = false;
                                        let masked_prompt = SecurityGuard::mask_secrets(&prompt);
                                        redact_secret_chips(&mut self.chips);
                                        self.pending_secret_hits.clear();
                                        self.input.clear();
                                        if wfs.is_empty() {
                                            if self.app_mode == AppMode::GeminiWeb {
                                                self.dispatch_to_gemini_web(
                                                    &[],
                                                    masked_prompt,
                                                    true,
                                                );
                                            } else {
                                                self.dispatch_prompt(masked_prompt, false);
                                            }
                                        } else if skip_fetch {
                                            self.dispatch_composed_workflows(&wfs, masked_prompt);
                                        } else {
                                            self.dispatch_with_workflows(wfs, masked_prompt);
                                        }
                                    }
                                }
                                if theme::secondary_button(ui, s.secret_send_anyway, &p).clicked() {
                                    if let Some(prompt) = self.pending_secret_prompt.take() {
                                        let wfs =
                                            std::mem::take(&mut self.pending_secret_workflows);
                                        let skip_fetch = self.pending_secret_skip_async_fetch;
                                        self.pending_secret_skip_async_fetch = false;
                                        self.pending_secret_hits.clear();
                                        self.input.clear();
                                        if self.app_mode == AppMode::GeminiWeb {
                                            self.dispatch_to_gemini_web(&wfs, prompt, false);
                                        } else if wfs.is_empty() {
                                            self.dispatch_prompt(prompt, false);
                                        } else if skip_fetch {
                                            self.dispatch_composed_workflows(&wfs, prompt);
                                        } else {
                                            self.dispatch_with_workflows(wfs, prompt);
                                        }
                                    }
                                }
                                if theme::ghost_button(ui, s.secret_cancel, &p).clicked() {
                                    self.pending_secret_hits.clear();
                                    self.pending_secret_prompt = None;
                                    self.pending_secret_workflows.clear();
                                    self.pending_secret_skip_async_fetch = false;
                                }
                            });
                        });
                    });
            });
            ui.add_space(6.0);
        }

        let mut send_triggered = false;
        let mut select_popup_via_enter = false;
        let can_submit_key = self.composer_focused_last_frame
            && !self.ime_composing
            && !self.ime_committed_this_frame
            && self.overlay == OverlayKind::None;
        if can_submit_key {
            let send_mods = if self.enter_to_send {
                Modifiers::NONE
            } else {
                Modifiers::COMMAND
            };
            if !popup_items.is_empty() && !popup_applied {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                    select_popup_via_enter = true;
                }
            } else if ctx.input_mut(|i| i.consume_key(send_mods, Key::Enter)) {
                send_triggered = true;
            }
        }
        if select_popup_via_enter {
            if let Some(sel) = popup_items.get(self.popup_selected).cloned() {
                self.apply_popup_selection(&sel);
                popup_applied = true;
            }
        }

        let mut composer_rect = Rect::NOTHING;
        let composer_stroke = if self.composer_focused_last_frame {
            Stroke::new(1.0_f32, p.border_focus)
        } else {
            Stroke::NONE
        };

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if side_pad > 0.0 {
                ui.add_space(side_pad);
            }
            let inner_w = (content_w - 28.0).max(180.0);
            let frame_resp = Frame::none()
                .fill(p.bg_surface)
                .stroke(composer_stroke)
                .rounding(Rounding::same(RADIUS_COMPOSER))
                .inner_margin(Margin::symmetric(14.0, 10.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(inner_w);

                        if !self.chips.is_empty() {
                            let mut remove_idx: Option<usize> = None;
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                for (idx, chip) in self.chips.iter().enumerate() {
                                    Frame::none()
                                        .fill(p.bg_surface_elevated)
                                        .rounding(Rounding::same(RADIUS_BTN))
                                        .inner_margin(Margin::symmetric(8.0, 4.0))
                                        .show(ui, |ui| {
                                            ui.horizontal_centered(|ui| {
                                                ui.spacing_mut().item_spacing.x = 5.0;
                                                if let Some(ref tex) = chip.texture {
                                                    ui.image((tex.id(), Vec2::new(22.0, 18.0)));
                                                }
                                                ui.label(
                                                    RichText::new(&chip.label)
                                                        .size(FONT_META)
                                                        .color(p.text_primary),
                                                );
                                                if icons::ghost_icon_button(
                                                    ui,
                                                    Icon::Close,
                                                    16.0,
                                                    false,
                                                    false,
                                                    "",
                                                )
                                                .clicked()
                                                {
                                                    remove_idx = Some(idx);
                                                }
                                            });
                                        });
                                }
                            });
                            if let Some(i) = remove_idx {
                                let removed = self.chips.remove(i);
                                if removed.is_temp_clipboard {
                                    if let Some(path) = removed.path {
                                        let _ = std::fs::remove_file(&path);
                                        self.temp_clipboard_files.retain(|tp| tp != &path);
                                    }
                                }
                            }
                            ui.add_space(6.0);
                        }

                        let placeholder = if self.show_embedded_web_stage() {
                            s.input_placeholder_web_embedded
                        } else if self.app_mode == AppMode::GeminiWeb {
                            s.input_placeholder_web
                        } else {
                            s.input_placeholder
                        };
                        let resp = ui.add(
                            egui::TextEdit::multiline(&mut self.input)
                                .id(Id::new("composer_input"))
                                .hint_text(RichText::new(placeholder).color(p.text_muted))
                                .font(FontId::proportional(FONT_CHAT))
                                .desired_rows(2)
                                .desired_width(inner_w)
                                .frame(false),
                        );
                        if self.composer_needs_focus {
                            resp.request_focus();
                            self.composer_needs_focus = false;
                        }
                        self.composer_focused_last_frame = resp.has_focus();

                        ui.add_space(SPACE_CONTROL_GAP);

                        centered_row(ui, 30.0, |ui| {
                            ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;

                            if icons::ghost_icon_button(
                                ui,
                                Icon::Attach,
                                30.0,
                                false,
                                false,
                                s.attach_file_btn,
                            )
                            .clicked()
                            {
                                self.trigger_file_picker();
                            }

                            if icons::ghost_icon_button(
                                ui,
                                Icon::Bolt,
                                30.0,
                                false,
                                false,
                                &format_shortcut_text(s.error_snap_btn),
                            )
                            .clicked()
                            {
                                self.trigger_error_1s_snap();
                            }

                            // Compact 2-segment mode pill: Gemini Web | Direct
                            let (web_lbl, direct_lbl) = if content_w < 480.0 {
                                (s.mode_web_short, s.mode_direct_short)
                            } else {
                                (s.mode_gemini_web, s.mode_direct)
                            };
                            if let Some(next_mode) =
                                mode_switch_pill(ui, web_lbl, direct_lbl, self.app_mode, p)
                            {
                                self.set_app_mode(next_mode);
                            }

                            if self.app_mode == AppMode::Direct {
                                let current_label =
                                    model_display_label(&self.model_id, s.local_ai_label);
                                let dot_col = self.backend_dot_color(p);
                                if let Some(act) = model_picker_pill(
                                    ui,
                                    current_label,
                                    &self.model_id,
                                    dot_col,
                                    s.local_ai_label,
                                    s.configure_backends_btn,
                                    p,
                                ) {
                                    match act {
                                        ModelPickerAction::SelectModel(m) => self.set_model(m),
                                        ModelPickerAction::OpenBackendSettings => {
                                            self.overlay =
                                                OverlayKind::Settings(SettingsTab::Account);
                                        }
                                    }
                                }

                                // Opt-in Read / Auto-Edit toggle (30px matched height)
                                let edit_lbl = if self.auto_edit {
                                    s.edit_mode_auto
                                } else {
                                    s.edit_mode_read
                                };
                                if auto_edit_toggle_btn(ui, edit_lbl, self.auto_edit, p)
                                    .on_hover_text(s.edit_mode_tooltip)
                                    .clicked()
                                {
                                    self.auto_edit = !self.auto_edit;
                                    self.persist_settings();
                                    self.set_toast(if self.auto_edit {
                                        s.toast_auto_edit_on
                                    } else {
                                        s.toast_auto_edit_off
                                    });
                                }
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let is_running = self.app_mode == AppMode::Direct
                                    && self.swarm.active_worker().status == WorkerStatus::Running;
                                let tip = if self.show_embedded_web_stage() {
                                    s.web_send_embedded_tooltip
                                } else if self.app_mode == AppMode::GeminiWeb {
                                    s.web_send_tooltip
                                } else if is_running {
                                    s.steer_send
                                } else {
                                    s.send
                                };
                                let has_auto_wf = self
                                    .active_workflows
                                    .iter()
                                    .any(|w| matches!(w, WorkflowKind::Review | WorkflowKind::Fix));
                                let can_send = !self.input.trim().is_empty()
                                    || !self.chips.is_empty()
                                    || has_auto_wf;
                                if send_btn(ui, can_send || is_running, tip, p).clicked() {
                                    send_triggered = true;
                                }
                                if is_running
                                    && icons::ghost_icon_button(
                                        ui,
                                        Icon::Stop,
                                        30.0,
                                        false,
                                        true,
                                        s.stop,
                                    )
                                    .clicked()
                                {
                                    self.swarm.stop_active();
                                    self.set_toast(s.toast_stopped);
                                }
                            });
                        });
                    });
                });
            composer_rect = frame_resp.response.rect;
        });

        if send_triggered {
            self.try_send_input(ctx, None);
        }

        // Borderless floating `@` / `/` Autocomplete Popup anchored cleanly ABOVE composer
        if !popup_items.is_empty() && !popup_applied && composer_rect != Rect::NOTHING {
            let popup_w = composer_rect.width().min(500.0);
            let max_h = (composer_rect.top() - 62.0).clamp(120.0, 304.0);
            let anchor_y = (composer_rect.top() - 8.0).max(160.0);
            let anchor_pos = Pos2::new(composer_rect.left(), anchor_y);

            let mut clicked_item: Option<PopupItem> = None;
            egui::Area::new(Id::new("autocomplete_floating_area"))
                .order(Order::Foreground)
                .pivot(Align2::LEFT_BOTTOM)
                .fixed_pos(anchor_pos)
                .show(ctx, |ui| {
                    Frame::none()
                        .fill(p.bg_surface)
                        .rounding(Rounding::same(RADIUS_CARD))
                        .inner_margin(Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.set_width((popup_w - 20.0).max(200.0));
                            ui.label(
                                RichText::new(if trigger == '@' {
                                    s.popup_at_header
                                } else {
                                    s.popup_slash_header
                                })
                                .size(FONT_META)
                                .strong()
                                .color(p.text_muted),
                            );
                            ui.add_space(6.0);
                            ScrollArea::vertical()
                                .id_salt("autocomplete_scroll")
                                .max_height(max_h - 40.0)
                                .show(ui, |ui| {
                                    Frame::none()
                                        .inner_margin(Margin {
                                            right: 10.0,
                                            ..Margin::ZERO
                                        })
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 3.0;
                                            for (idx, item) in popup_items.iter().enumerate() {
                                                let selected = idx == self.popup_selected;
                                                let resp = draw_popup_row(ui, item, selected, p);
                                                if selected {
                                                    resp.scroll_to_me(Some(Align::Center));
                                                }
                                                if resp.clicked() {
                                                    clicked_item = Some(item.clone());
                                                }
                                            }
                                        });
                                });
                        });
                });

            if let Some(item) = clicked_item {
                self.apply_popup_selection(&item);
            }
        }
    }

    // -----------------------------------------------------------------------
    // 8. Active Context Bar, Soft-Shadow Overlays & 2-Column Settings Dialog
    // -----------------------------------------------------------------------

    fn draw_active_context_bar(
        &mut self,
        ui: &mut egui::Ui,
        side_pad: f32,
        content_w: f32,
        p: Palette,
    ) {
        let s = tr(self.lang);
        let pinned_skills: Vec<(String, String, String, usize, String)> = self
            .skills
            .skills()
            .iter()
            .filter(|sk| self.is_skill_pinned(sk))
            .map(|sk| {
                (
                    skill_pin_key(sk),
                    sk.name.clone(),
                    sk.source_origin().to_string(),
                    sk.body.len(),
                    sk.source_path.display().to_string(),
                )
            })
            .collect();
        let enabled_rules: Vec<(PathBuf, String, String, usize)> = self
            .agent_rules
            .iter()
            .filter(|r| self.enabled_rule_paths.contains(&r.path))
            .map(|r| {
                (
                    r.path.clone(),
                    r.filename.clone(),
                    r.source.clone(),
                    r.content.len(),
                )
            })
            .collect();

        if self.active_workflows.is_empty() && pinned_skills.is_empty() && enabled_rules.is_empty()
        {
            return;
        }

        let mut remove_wf: Option<WorkflowKind> = None;
        let mut remove_skill: Option<String> = None;
        let mut remove_rule: Option<PathBuf> = None;
        let mut open_skills_modal = false;
        let mut copy_gem = false;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if side_pad + 2.0 > 0.0 {
                ui.add_space(side_pad + 2.0);
            }
            ui.allocate_ui(Vec2::new((content_w - 4.0).max(160.0), 0.0), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);

                    for &wf in &self.active_workflows {
                        let (_, closed) =
                            removable_context_chip(ui, wf.cmd(), wf.desc(s), true, true, p);
                        if closed {
                            remove_wf = Some(wf);
                        }
                    }

                    for (key, name, origin, bytes, path) in &pinned_skills {
                        let tip = format!("{origin} · {bytes} B · {path}");
                        let (clicked, closed) =
                            removable_context_chip(ui, name, &tip, false, true, p);
                        if closed {
                            remove_skill = Some(key.clone());
                        } else if clicked {
                            open_skills_modal = true;
                        }
                    }

                    for (path, filename, source, bytes) in &enabled_rules {
                        let tip = format!("{source} · {bytes} B · {}", path.display());
                        let (clicked, closed) =
                            removable_context_chip(ui, filename, &tip, false, false, p);
                        if closed {
                            remove_rule = Some(path.clone());
                        } else if clicked {
                            open_skills_modal = true;
                        }
                    }

                    if (!pinned_skills.is_empty() || !enabled_rules.is_empty())
                        && footer_action_btn(ui, Icon::Copy, s.copy_gem_instructions_btn, false, p)
                            .on_hover_text(s.copy_gem_instructions_tooltip)
                            .clicked()
                    {
                        copy_gem = true;
                    }
                });
            });
        });
        ui.add_space(3.0);

        if let Some(wf) = remove_wf {
            self.active_workflows.retain(|w| *w != wf);
        }
        if let Some(key) = remove_skill {
            self.pinned_skills.retain(|k| k != &key);
        }
        if let Some(path) = remove_rule {
            self.enabled_rule_paths.remove(&path);
        }
        if copy_gem {
            self.copy_gem_instructions();
        }
        if open_skills_modal {
            self.toggle_overlay(OverlayKind::SkillsMcp);
        }
    }

    fn draw_overlays(&mut self, ctx: &egui::Context, p: Palette) {
        if self.overlay == OverlayKind::None {
            self.last_overlay_sheet_rect = Rect::NOTHING;
            return;
        }
        let screen = ctx.screen_rect();
        let max_h = (screen.height() - 72.0).clamp(260.0, OVERLAY_MODAL_MAX_H);

        egui::Area::new(Id::new("overlay_backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, Rounding::ZERO, p.backdrop_scrim);
                if resp.clicked() {
                    self.clear_skills_modal_transient_state();
                    self.overlay = OverlayKind::None;
                }
            });

        if let OverlayKind::Settings(tab) = self.overlay {
            let dialog_w = (screen.width() - 32.0).clamp(340.0, SETTINGS_MODAL_W);
            let dialog_h = max_h;
            let detail_bg = if self.theme_mode.is_dark() {
                p.bg_canvas
            } else {
                p.bg_surface
            };

            egui::Area::new(Id::new("overlay_sheet"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    let frame_resp = Frame::none()
                        .fill(detail_bg)
                        .rounding(Rounding::same(RADIUS_MODAL))
                        .shadow(theme::modal_shadow(&p))
                        .stroke(Stroke::new(1.0_f32, p.border_subtle))
                        .inner_margin(Margin::ZERO)
                        .show(ui, |ui| {
                            ui.set_width(dialog_w);
                            ui.set_height(dialog_h);
                            self.draw_settings_dialog(ui, ctx, tab, dialog_w, dialog_h, p);
                        });
                    self.last_overlay_sheet_rect = frame_resp.response.rect;
                });
            return;
        }

        let max_w = match self.overlay {
            OverlayKind::Search => 580.0,
            OverlayKind::SkillsMcp => 640.0,
            _ => 540.0,
        };
        let sheet_w = (screen.width() - 32.0).clamp(300.0, max_w);
        let inner_max_h = (max_h - SPACE_CARD_PAD * 2.0).max(200.0);
        let (anchor, offset) = if self.overlay == OverlayKind::Search {
            (Align2::CENTER_TOP, Vec2::new(0.0, 48.0))
        } else {
            (Align2::CENTER_CENTER, Vec2::ZERO)
        };

        egui::Area::new(Id::new("overlay_sheet"))
            .order(Order::Foreground)
            .anchor(anchor, offset)
            .show(ctx, |ui| {
                let frame_resp = Frame::none()
                    .fill(p.bg_surface)
                    .rounding(Rounding::same(RADIUS_MODAL))
                    .shadow(theme::modal_shadow(&p))
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(Margin::same(SPACE_CARD_PAD))
                    .show(ui, |ui| {
                        ui.set_width((sheet_w - SPACE_CARD_PAD * 2.0).max(240.0));
                        ui.set_max_height(inner_max_h);

                        match self.overlay {
                            OverlayKind::Search => self.draw_search_sheet(ui, max_h, p),
                            OverlayKind::SkillsMcp => self.draw_skills_sheet(ui, max_h, p),
                            OverlayKind::Settings(_) | OverlayKind::None => {}
                        }
                    });
                self.last_overlay_sheet_rect = frame_resp.response.rect;
            });
    }

    fn draw_search_sheet(&mut self, ui: &mut egui::Ui, max_h: f32, p: Palette) {
        let s = tr(self.lang);
        let ws_name = self
            .workspace_root
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .unwrap_or("workspace");

        centered_row(ui, CONTROL_HEIGHT, |ui| {
            ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
            paint_inline_icon(ui, Icon::Search, 16.0, p.accent);
            ui.label(
                RichText::new(format_shortcut_text(s.search_title))
                    .size(FONT_SECTION)
                    .strong()
                    .color(p.text_primary),
            );
            origin_tag(ui, ws_name, p);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icons::ghost_icon_button(ui, Icon::Close, 28.0, false, false, s.close_btn)
                    .clicked()
                {
                    self.overlay = OverlayKind::None;
                }
            });
        });
        ui.add_space(SPACE_CARD_GAP);

        let placeholder = match self.search_tab {
            SearchTab::Conversations => s.search_placeholder_chats,
            SearchTab::FileNames => s.search_placeholder_filenames,
            SearchTab::FileContents => s.search_placeholder_contents,
        };
        let resp = tonal_text_edit(
            ui,
            "search_palette_input",
            &mut self.search_query,
            placeholder,
            f32::INFINITY,
            false,
            p,
        );
        if self.search_needs_focus {
            resp.request_focus();
            self.search_needs_focus = false;
        }
        if resp.changed() {
            self.trigger_async_search();
        }

        ui.add_space(SPACE_CONTROL_GAP);
        let tab_opts = [
            s.search_tab_conversations,
            s.search_tab_filenames,
            s.search_tab_contents,
        ];
        let cur_tab = match self.search_tab {
            SearchTab::Conversations => 0,
            SearchTab::FileNames => 1,
            SearchTab::FileContents => 2,
        };
        if let Some(next_tab) = theme::segmented_control(ui, &p, &tab_opts, cur_tab) {
            self.search_tab = match next_tab {
                1 => SearchTab::FileNames,
                2 => SearchTab::FileContents,
                _ => SearchTab::Conversations,
            };
            self.search_selected = 0;
        }

        let query_trimmed = self.search_query.trim().to_string();

        let total_hits = match self.search_tab {
            SearchTab::Conversations => {
                if query_trimmed.is_empty() {
                    self.saved_sessions.len().min(20)
                } else {
                    self.search_history_hits.len()
                }
            }
            SearchTab::FileNames => self.search_filename_hits.len(),
            SearchTab::FileContents => self.search_file_hits.len(),
        };

        if total_hits > 0 {
            if self.search_selected >= total_hits {
                self.search_selected = total_hits - 1;
            }
            if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                self.search_selected = (self.search_selected + 1) % total_hits;
            }
            if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                self.search_selected = (self.search_selected + total_hits - 1) % total_hits;
            }
        }
        let enter_open = total_hits > 0 && ui.input(|i| i.key_pressed(Key::Enter));

        ui.add_space(10.0);
        let mut selected_session: Option<i64> = None;
        let mut selected_file: Option<String> = None;

        let scroll_h = (max_h - 190.0).max(120.0);
        ScrollArea::vertical()
            .id_salt("search_results_scroll")
            .max_height(scroll_h)
            .show(ui, |ui| {
                Frame::none()
                    .inner_margin(Margin {
                        right: MODAL_SCROLL_RIGHT_PAD,
                        ..Margin::ZERO
                    })
                    .show(ui, |ui| match self.search_tab {
                        SearchTab::Conversations => {
                            if query_trimmed.is_empty() {
                                if self.saved_sessions.is_empty() {
                                    ui.label(
                                        RichText::new(s.search_no_conversations)
                                            .size(FONT_CONTROL)
                                            .color(p.text_muted),
                                    );
                                } else {
                                    for (idx, rec) in
                                        self.saved_sessions.iter().take(20).enumerate()
                                    {
                                        let is_sel = idx == self.search_selected;
                                        let ws = rec.workspace_name();
                                        let sub = if ws.is_empty() {
                                            rec.updated_at.clone()
                                        } else {
                                            format!("{ws} · {}", rec.updated_at)
                                        };
                                        let row =
                                            search_result_row(ui, &rec.title, &sub, is_sel, p);
                                        if row.clicked() || (enter_open && is_sel) {
                                            selected_session = Some(rec.id);
                                        }
                                        ui.add_space(4.0);
                                    }
                                }
                            } else if self.search_in_flight {
                                ui.label(
                                    RichText::new(s.search_searching)
                                        .size(FONT_CONTROL)
                                        .color(p.accent_soft),
                                );
                            } else if self.search_history_hits.is_empty() {
                                ui.label(
                                    RichText::new(s.search_no_conversations_match)
                                        .size(FONT_CONTROL)
                                        .color(p.text_muted),
                                );
                            } else {
                                for (idx, h) in self.search_history_hits.iter().enumerate() {
                                    let is_sel = idx == self.search_selected;
                                    let row = search_result_row(
                                        ui,
                                        &h.session_title,
                                        &h.snippet,
                                        is_sel,
                                        p,
                                    );
                                    if row.clicked() || (enter_open && is_sel) {
                                        selected_session = Some(h.session_id);
                                    }
                                    ui.add_space(4.0);
                                }
                            }
                        }
                        SearchTab::FileNames => {
                            if query_trimmed.is_empty() {
                                ui.label(
                                    RichText::new(s.search_filenames_empty)
                                        .size(FONT_CONTROL)
                                        .color(p.text_muted),
                                );
                            } else if self.search_in_flight {
                                ui.label(
                                    RichText::new(s.search_searching)
                                        .size(FONT_CONTROL)
                                        .color(p.accent_soft),
                                );
                            } else if self.search_filename_hits.is_empty() {
                                ui.label(
                                    RichText::new(s.search_no_files_match)
                                        .size(FONT_CONTROL)
                                        .color(p.text_muted),
                                );
                            } else {
                                for (idx, entry) in self.search_filename_hits.iter().enumerate() {
                                    let is_sel = idx == self.search_selected;
                                    let fname = Path::new(&entry.rel_path)
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or(&entry.rel_path);
                                    let row =
                                        search_result_row(ui, fname, &entry.rel_path, is_sel, p);
                                    if row.clicked() || (enter_open && is_sel) {
                                        selected_file = Some(entry.rel_path.clone());
                                    }
                                    ui.add_space(4.0);
                                }
                            }
                        }
                        SearchTab::FileContents => {
                            if query_trimmed.is_empty() {
                                ui.label(
                                    RichText::new(s.search_files_empty)
                                        .size(FONT_CONTROL)
                                        .color(p.text_muted),
                                );
                            } else if self.search_in_flight {
                                ui.label(
                                    RichText::new(s.search_searching)
                                        .size(FONT_CONTROL)
                                        .color(p.accent_soft),
                                );
                            } else if self.search_file_hits.is_empty() {
                                ui.label(
                                    RichText::new(s.search_no_files_match)
                                        .size(FONT_CONTROL)
                                        .color(p.text_muted),
                                );
                            } else {
                                for (idx, f) in self.search_file_hits.iter().enumerate() {
                                    let is_sel = idx == self.search_selected;
                                    let title = format!("{}:{}", f.rel_path, f.line_no);
                                    let row = search_result_row(ui, &title, &f.preview, is_sel, p);
                                    if row.clicked() || (enter_open && is_sel) {
                                        selected_file = Some(f.rel_path.clone());
                                    }
                                    ui.add_space(4.0);
                                }
                            }
                        }
                    });
            });

        ui.add_space(SPACE_CONTROL_GAP);
        ui.label(
            RichText::new(s.search_hint)
                .size(FONT_META)
                .color(p.text_muted),
        );

        if let Some(sid) = selected_session {
            self.open_saved_session(sid);
        } else if let Some(rel) = selected_file {
            let rel_native: PathBuf = rel.split('/').collect();
            let joined = self.workspace_root.join(rel_native);
            let safe_path = self
                .security_guard
                .validate_user_attached_path(&joined)
                .unwrap_or(joined);
            self.chips.push(AttachmentChip {
                label: format!("@{rel}"),
                path: Some(safe_path),
                inline_text: None,
                texture: None,
                is_temp_clipboard: false,
            });
            self.overlay = OverlayKind::None;
        }
    }

    fn open_dedicated_skills_folder(&mut self) {
        if let Some(dir) = user_dock_skills_dir() {
            let _ = std::fs::create_dir_all(&dir);
            self.open_path_in_file_manager(&dir);
        }
    }

    fn open_dedicated_rules_folder(&mut self) {
        if let Some(dir) = user_dock_rules_dir() {
            let _ = std::fs::create_dir_all(&dir);
            self.open_path_in_file_manager(&dir);
        }
    }

    fn create_and_open_starter_skill(&mut self, raw_name: &str) {
        let s = tr(self.lang);
        let Some(dir) = user_dock_skills_dir() else {
            return;
        };
        let _ = std::fs::create_dir_all(&dir);
        let trimmed = raw_name.trim();
        let name = if trimmed.is_empty() {
            let mut auto = "my-skill".to_string();
            let mut idx = 2u32;
            while dir.join(&auto).exists() && idx < 100 {
                auto = format!("my-skill-{idx}");
                idx += 1;
            }
            auto
        } else {
            trimmed.to_string()
        };
        match create_starter_skill(&dir, &name) {
            Ok(created) => {
                self.creating_skill_inline = false;
                self.new_skill_name_input.clear();
                self.refresh_rules_and_skills();
                self.set_toast(s.toast_skill_created);
                self.open_path_in_file_manager(&created);
            }
            Err(e) => {
                self.set_toast(e.to_string());
            }
        }
    }

    fn create_and_open_starter_rule(&mut self, raw_name: &str) {
        let s = tr(self.lang);
        let Some(dir) = user_dock_rules_dir() else {
            return;
        };
        let _ = std::fs::create_dir_all(&dir);
        let target_name = if raw_name.trim().is_empty() {
            "AGENTS.md"
        } else {
            raw_name.trim()
        };
        match create_named_rule(&dir, target_name) {
            Ok(created) => {
                self.creating_rule_inline = false;
                self.new_rule_name_input.clear();
                self.refresh_rules_and_skills();
                self.set_toast(s.toast_rule_created);
                self.open_path_in_file_manager(&created);
            }
            Err(e) => {
                self.set_toast(e.to_string());
            }
        }
    }

    fn open_path_in_file_manager(&mut self, path: &Path) {
        if let Err(err) = open_in_file_manager(path) {
            self.set_toast(err.to_string());
        }
    }

    fn draw_skills_sheet(&mut self, ui: &mut egui::Ui, max_h: f32, p: Palette) {
        let s = tr(self.lang);
        centered_row(ui, CONTROL_HEIGHT, |ui| {
            ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
            paint_inline_icon(ui, Icon::FileText, 16.0, p.accent);
            ui.label(
                RichText::new(s.rail_skills_rules)
                    .size(FONT_SECTION)
                    .strong()
                    .color(p.text_primary),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icons::ghost_icon_button(ui, Icon::Close, 28.0, false, false, s.close_btn)
                    .clicked()
                {
                    self.clear_skills_modal_transient_state();
                    self.overlay = OverlayKind::None;
                }
            });
        });
        ui.add_space(SPACE_CONTROL_GAP);

        // 3 clean tabs: Skills / Rules · AGENTS / Workflows
        let tab_opts = [
            s.skills_tab_skills,
            s.skills_tab_rules,
            s.skills_tab_workflows,
        ];
        let cur_tab = match self.skills_tab {
            SkillsTab::Skills => 0,
            SkillsTab::Rules => 1,
            SkillsTab::Workflows => 2,
        };
        if let Some(next_tab) = theme::segmented_control(ui, &p, &tab_opts, cur_tab) {
            let next = match next_tab {
                1 => SkillsTab::Rules,
                2 => SkillsTab::Workflows,
                _ => SkillsTab::Skills,
            };
            if next != self.skills_tab {
                self.skills_tab = next;
                self.clear_skills_modal_transient_state();
            }
        }
        ui.add_space(SPACE_CONTROL_GAP);

        // Tab-specific prominent action bar + inline create form with Create / Cancel
        match self.skills_tab {
            SkillsTab::Skills => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(SPACE_CONTROL_GAP, 6.0);
                    if theme::primary_button(ui, s.skills_open_dir_btn, &p).clicked() {
                        self.open_dedicated_skills_folder();
                    }
                    if theme::secondary_button(ui, s.skills_create_btn, &p).clicked() {
                        self.creating_skill_inline = true;
                        self.new_skill_name_input.clear();
                        self.creating_skill_needs_focus = true;
                        self.pending_delete_skill_path = None;
                    }
                    if theme::secondary_button(ui, s.copy_gem_instructions_btn, &p)
                        .on_hover_text(s.copy_gem_instructions_tooltip)
                        .clicked()
                    {
                        self.copy_gem_instructions();
                    }
                    if theme::ghost_button(ui, s.rescan_btn, &p).clicked() {
                        self.refresh_rules_and_skills();
                    }
                });
                if self.creating_skill_inline {
                    ui.add_space(6.0);
                    let mut submit_skill = false;
                    let mut cancel_skill = false;
                    Frame::none()
                        .fill(p.bg_surface_elevated)
                        .rounding(Rounding::same(RADIUS_CARD))
                        .inner_margin(Margin::symmetric(10.0, 8.0))
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), CONTROL_HEIGHT),
                                Layout::right_to_left(Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                                    if theme::ghost_button(ui, s.cancel_btn, &p).clicked() {
                                        cancel_skill = true;
                                    }
                                    if theme::primary_button(ui, s.create_confirm_btn, &p).clicked()
                                    {
                                        submit_skill = true;
                                    }
                                    let resp = tonal_text_edit(
                                        ui,
                                        "inline_new_skill_name_input",
                                        &mut self.new_skill_name_input,
                                        s.skill_name_placeholder,
                                        f32::INFINITY,
                                        false,
                                        p,
                                    );
                                    if self.creating_skill_needs_focus {
                                        resp.request_focus();
                                        self.creating_skill_needs_focus = false;
                                    }
                                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                                    {
                                        submit_skill = true;
                                    }
                                },
                            );
                        });
                    if cancel_skill {
                        self.creating_skill_inline = false;
                        self.new_skill_name_input.clear();
                    } else if submit_skill {
                        let name = self.new_skill_name_input.clone();
                        self.create_and_open_starter_skill(&name);
                    }
                }
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(s.skills_pin_hint)
                            .size(FONT_META)
                            .color(p.text_muted),
                    )
                    .wrap(),
                );
            }
            SkillsTab::Rules => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(SPACE_CONTROL_GAP, 6.0);
                    if theme::primary_button(ui, s.rules_open_dir_btn, &p).clicked() {
                        self.open_dedicated_rules_folder();
                    }
                    if theme::secondary_button(ui, s.rules_create_btn, &p).clicked() {
                        self.creating_rule_inline = true;
                        self.new_rule_name_input.clear();
                        self.creating_rule_needs_focus = true;
                        self.pending_delete_rule_path = None;
                    }
                    if theme::secondary_button(ui, s.copy_gem_instructions_btn, &p)
                        .on_hover_text(s.copy_gem_instructions_tooltip)
                        .clicked()
                    {
                        self.copy_gem_instructions();
                    }
                    if theme::ghost_button(ui, s.rescan_btn, &p).clicked() {
                        self.refresh_rules_and_skills();
                    }
                });
                if self.creating_rule_inline {
                    ui.add_space(6.0);
                    let mut submit_rule = false;
                    let mut cancel_rule = false;
                    Frame::none()
                        .fill(p.bg_surface_elevated)
                        .rounding(Rounding::same(RADIUS_CARD))
                        .inner_margin(Margin::symmetric(10.0, 8.0))
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), CONTROL_HEIGHT),
                                Layout::right_to_left(Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                                    if theme::ghost_button(ui, s.cancel_btn, &p).clicked() {
                                        cancel_rule = true;
                                    }
                                    if theme::primary_button(ui, s.create_confirm_btn, &p).clicked()
                                    {
                                        submit_rule = true;
                                    }
                                    let resp = tonal_text_edit(
                                        ui,
                                        "inline_new_rule_name_input",
                                        &mut self.new_rule_name_input,
                                        s.rule_name_placeholder,
                                        f32::INFINITY,
                                        false,
                                        p,
                                    );
                                    if self.creating_rule_needs_focus {
                                        resp.request_focus();
                                        self.creating_rule_needs_focus = false;
                                    }
                                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                                    {
                                        submit_rule = true;
                                    }
                                },
                            );
                        });
                    if cancel_rule {
                        self.creating_rule_inline = false;
                        self.new_rule_name_input.clear();
                    } else if submit_rule {
                        let name = self.new_rule_name_input.clone();
                        self.create_and_open_starter_rule(&name);
                    }
                }
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(s.skills_pin_hint)
                            .size(FONT_META)
                            .color(p.text_muted),
                    )
                    .wrap(),
                );
            }
            SkillsTab::Workflows => {}
        }
        ui.add_space(SPACE_CARD_GAP);

        let extra_form_h = if (self.skills_tab == SkillsTab::Skills && self.creating_skill_inline)
            || (self.skills_tab == SkillsTab::Rules && self.creating_rule_inline)
        {
            56.0
        } else {
            0.0
        };
        let scroll_h = (max_h - 196.0 - extra_form_h).max(120.0);
        ScrollArea::vertical()
            .id_salt(("skills_modal_scroll", self.skills_tab as u8))
            .max_height(scroll_h)
            .show(ui, |ui| {
                Frame::none()
                    .inner_margin(Margin {
                        right: MODAL_SCROLL_RIGHT_PAD,
                        ..Margin::ZERO
                    })
                    .show(ui, |ui| match self.skills_tab {
                        SkillsTab::Skills => {
                            let pinned_count = self.pinned_skill_count();
                            if pinned_count > 0 {
                                centered_row(ui, 26.0, |ui| {
                                    ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                                    let count_lbl =
                                        format!("{pinned_count}{}", s.skills_selected_suffix);
                                    active_tag(ui, &count_lbl, p);
                                    if theme::ghost_button(ui, s.deselect_all_btn, &p).clicked() {
                                        self.pinned_skills.clear();
                                    }
                                });
                                ui.add_space(6.0);
                            }
                            if self.skills.skills().is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(s.no_skills)
                                            .size(FONT_META)
                                            .color(p.text_muted),
                                    )
                                    .wrap(),
                                );
                            } else {
                                let entries: Vec<(String, String, String, String, PathBuf, bool)> =
                                    self.skills
                                        .skills()
                                        .iter()
                                        .map(|sk| {
                                            let is_ws =
                                                sk.source_path.starts_with(&self.workspace_root);
                                            let scope_lbl = if is_ws {
                                                s.source_workspace.to_string()
                                            } else {
                                                s.source_global.to_string()
                                            };
                                            let deletable =
                                                is_user_dock_skill_path(&sk.source_path);
                                            (
                                                skill_pin_key(sk),
                                                sk.name.clone(),
                                                sk.description.clone(),
                                                scope_lbl,
                                                sk.source_path.clone(),
                                                deletable,
                                            )
                                        })
                                        .collect();
                                let mut del_skill_event: Option<(
                                    InlineDeleteAction,
                                    String,
                                    PathBuf,
                                )> = None;
                                for (key, name, desc, scope_lbl, source_path, deletable) in entries
                                {
                                    let mut pinned = self.pinned_skills.iter().any(|k| k == &key);
                                    let confirming = self.pending_delete_skill_path.as_ref()
                                        == Some(&source_path);
                                    ui.push_id(&key, |ui| {
                                        Frame::none()
                                            .fill(p.bg_surface_elevated)
                                            .rounding(Rounding::same(RADIUS_CARD))
                                            .inner_margin(Margin::symmetric(12.0, 10.0))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                centered_row(ui, 24.0, |ui| {
                                                    ui.spacing_mut().item_spacing.x = 8.0;
                                                    if theme::checkbox(ui, &mut pinned, "", &p)
                                                        .changed()
                                                    {
                                                        self.toggle_pinned_skill(&key);
                                                    }
                                                    if ui
                                                        .link(
                                                            RichText::new(format!("/{name}"))
                                                                .monospace()
                                                                .strong()
                                                                .size(FONT_CODE)
                                                                .color(p.accent_soft),
                                                        )
                                                        .clicked()
                                                    {
                                                        self.input.push_str(&format!("/{name} "));
                                                        self.composer_needs_focus = true;
                                                        self.clear_skills_modal_transient_state();
                                                        self.overlay = OverlayKind::None;
                                                    }
                                                    origin_tag(ui, &scope_lbl, p);
                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            ui.spacing_mut().item_spacing.x = 6.0;
                                                            if icons::ghost_icon_button(
                                                                ui,
                                                                Icon::Folder,
                                                                24.0,
                                                                false,
                                                                false,
                                                                s.open_folder_btn,
                                                            )
                                                            .clicked()
                                                            {
                                                                self.open_path_in_file_manager(
                                                                    &source_path,
                                                                );
                                                            }
                                                            if deletable {
                                                                let act =
                                                                    draw_inline_delete_controls(
                                                                        ui, confirming, s, p,
                                                                    );
                                                                if act != InlineDeleteAction::None {
                                                                    del_skill_event = Some((
                                                                        act,
                                                                        key.clone(),
                                                                        source_path.clone(),
                                                                    ));
                                                                }
                                                            }
                                                        },
                                                    );
                                                });
                                                if !desc.is_empty() {
                                                    ui.add_space(2.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&desc)
                                                                .size(FONT_META)
                                                                .color(p.text_secondary),
                                                        )
                                                        .wrap(),
                                                    );
                                                }
                                            });
                                    });
                                    ui.add_space(6.0);
                                }
                                if let Some((act, del_key, del_path)) = del_skill_event {
                                    match act {
                                        InlineDeleteAction::Request => {
                                            self.pending_delete_skill_path = Some(del_path);
                                        }
                                        InlineDeleteAction::Cancel => {
                                            self.pending_delete_skill_path = None;
                                        }
                                        InlineDeleteAction::Confirm => {
                                            self.pending_delete_skill_path = None;
                                            match delete_user_dock_skill(&del_path) {
                                                Ok(()) => {
                                                    self.pinned_skills.retain(|k| k != &del_key);
                                                    self.refresh_rules_and_skills();
                                                    self.set_toast(s.toast_skill_deleted);
                                                }
                                                Err(e) => {
                                                    self.set_toast(e.to_string());
                                                }
                                            }
                                        }
                                        InlineDeleteAction::None => {}
                                    }
                                }
                            }

                            // Read-only MCP status pills (only shown when detected; no fake checkboxes)
                            if !self.mcp.servers.is_empty() {
                                ui.add_space(SPACE_CARD_GAP);
                                ui.label(
                                    RichText::new(s.mcp_hdr)
                                        .strong()
                                        .size(FONT_META)
                                        .color(p.text_muted),
                                );
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                    for srv in &self.mcp.servers {
                                        let pill = format!("{} ({})", srv.name, srv.transport);
                                        origin_tag(ui, &pill, p);
                                    }
                                });
                            }
                        }
                        SkillsTab::Rules => {
                            let enabled_count = self
                                .agent_rules
                                .iter()
                                .filter(|r| self.enabled_rule_paths.contains(&r.path))
                                .count();
                            if enabled_count > 0 {
                                centered_row(ui, 26.0, |ui| {
                                    ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                                    let count_lbl =
                                        format!("{enabled_count}{}", s.skills_selected_suffix);
                                    active_tag(ui, &count_lbl, p);
                                    if theme::ghost_button(ui, s.deselect_all_btn, &p).clicked() {
                                        self.enabled_rule_paths.clear();
                                    }
                                });
                                ui.add_space(6.0);
                            }
                            if self.agent_rules.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(s.no_rules)
                                            .size(FONT_META)
                                            .color(p.text_muted),
                                    )
                                    .wrap(),
                                );
                            } else {
                                let rules = self.agent_rules.clone();
                                let mut del_rule_event: Option<(InlineDeleteAction, PathBuf)> =
                                    None;
                                for rule in rules {
                                    let mut enabled = self.enabled_rule_paths.contains(&rule.path);
                                    let scope_lbl = if rule.path.starts_with(&self.workspace_root) {
                                        s.source_workspace
                                    } else {
                                        s.source_global
                                    };
                                    let deletable = is_user_dock_rule_path(&rule.path);
                                    let confirming =
                                        self.pending_delete_rule_path.as_ref() == Some(&rule.path);
                                    ui.push_id(&rule.path, |ui| {
                                        Frame::none()
                                            .fill(p.bg_surface_elevated)
                                            .rounding(Rounding::same(RADIUS_CARD))
                                            .inner_margin(Margin::symmetric(12.0, 10.0))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                centered_row(ui, 24.0, |ui| {
                                                    ui.spacing_mut().item_spacing.x = 8.0;
                                                    if theme::checkbox(ui, &mut enabled, "", &p)
                                                        .changed()
                                                    {
                                                        if enabled {
                                                            self.enabled_rule_paths
                                                                .insert(rule.path.clone());
                                                        } else {
                                                            self.enabled_rule_paths
                                                                .remove(&rule.path);
                                                        }
                                                    }
                                                    ui.label(
                                                        RichText::new(&rule.filename)
                                                            .monospace()
                                                            .strong()
                                                            .size(FONT_CODE)
                                                            .color(p.text_primary),
                                                    );
                                                    origin_tag(ui, scope_lbl, p);
                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            ui.spacing_mut().item_spacing.x = 6.0;
                                                            if icons::ghost_icon_button(
                                                                ui,
                                                                Icon::Folder,
                                                                24.0,
                                                                false,
                                                                false,
                                                                s.open_folder_btn,
                                                            )
                                                            .clicked()
                                                            {
                                                                self.open_path_in_file_manager(
                                                                    &rule.path,
                                                                );
                                                            }
                                                            if deletable {
                                                                let act =
                                                                    draw_inline_delete_controls(
                                                                        ui, confirming, s, p,
                                                                    );
                                                                if act != InlineDeleteAction::None {
                                                                    del_rule_event = Some((
                                                                        act,
                                                                        rule.path.clone(),
                                                                    ));
                                                                }
                                                            }
                                                        },
                                                    );
                                                });
                                                let snippet: String = rule
                                                    .content
                                                    .lines()
                                                    .find(|l| !l.trim().is_empty())
                                                    .unwrap_or("")
                                                    .chars()
                                                    .take(96)
                                                    .collect();
                                                if !snippet.is_empty() {
                                                    ui.add_space(3.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(snippet)
                                                                .size(FONT_META)
                                                                .color(p.text_secondary),
                                                        )
                                                        .wrap(),
                                                    );
                                                }
                                            });
                                    });
                                    ui.add_space(6.0);
                                }
                                if let Some((act, del_path)) = del_rule_event {
                                    match act {
                                        InlineDeleteAction::Request => {
                                            self.pending_delete_rule_path = Some(del_path);
                                        }
                                        InlineDeleteAction::Cancel => {
                                            self.pending_delete_rule_path = None;
                                        }
                                        InlineDeleteAction::Confirm => {
                                            self.pending_delete_rule_path = None;
                                            match delete_user_dock_rule(&del_path) {
                                                Ok(()) => {
                                                    self.enabled_rule_paths.remove(&del_path);
                                                    self.refresh_rules_and_skills();
                                                    self.set_toast(s.toast_rule_deleted);
                                                }
                                                Err(e) => {
                                                    self.set_toast(e.to_string());
                                                }
                                            }
                                        }
                                        InlineDeleteAction::None => {}
                                    }
                                }
                            }
                        }
                        SkillsTab::Workflows => {
                            let mut insert_wf: Option<WorkflowKind> = None;
                            let mut toggle_wf: Option<WorkflowKind> = None;
                            for wf in WorkflowKind::ALL {
                                let active = self.active_workflows.contains(&wf);
                                Frame::none()
                                    .fill(if active {
                                        p.accent_tint
                                    } else {
                                        p.bg_surface_elevated
                                    })
                                    .rounding(Rounding::same(RADIUS_CARD))
                                    .inner_margin(Margin::symmetric(12.0, 10.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        centered_row(ui, 26.0, |ui| {
                                            ui.spacing_mut().item_spacing.x = 8.0;
                                            let mut checked = active;
                                            if theme::checkbox(ui, &mut checked, "", &p).changed() {
                                                toggle_wf = Some(wf);
                                            }
                                            ui.label(
                                                RichText::new(wf.cmd())
                                                    .monospace()
                                                    .strong()
                                                    .size(FONT_CODE)
                                                    .color(p.accent_soft),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if theme::secondary_button(
                                                        ui,
                                                        s.workflow_insert_btn,
                                                        &p,
                                                    )
                                                    .clicked()
                                                    {
                                                        insert_wf = Some(wf);
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(3.0);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(wf.desc(s))
                                                    .size(FONT_META)
                                                    .color(p.text_secondary),
                                            )
                                            .wrap(),
                                        );
                                    });
                                ui.add_space(6.0);
                            }
                            if let Some(wf) = toggle_wf {
                                self.toggle_workflow(wf);
                            } else if let Some(wf) = insert_wf {
                                let token = format!("{} ", wf.cmd());
                                if !self.input.contains(wf.cmd()) {
                                    if !self.input.is_empty() && !self.input.ends_with(' ') {
                                        self.input.push(' ');
                                    }
                                    self.input.push_str(&token);
                                }
                                self.overlay = OverlayKind::None;
                                self.composer_needs_focus = true;
                            }
                        }
                    });
            });
    }

    fn draw_settings_dialog(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        active_tab: SettingsTab,
        dialog_w: f32,
        dialog_h: f32,
        p: Palette,
    ) {
        let s = tr(self.lang);
        let compact_settings = dialog_w < 620.0;
        let conn_dot = self.backend_dot_color(p);
        let theme_nav_icon = if self.theme_mode.is_dark() {
            Icon::Moon
        } else {
            Icon::Sun
        };
        let nav_items: [(SettingsTab, Icon, &str, Option<Color32>); 5] = [
            (
                SettingsTab::General,
                Icon::Settings,
                s.settings_tab_general,
                None,
            ),
            (
                SettingsTab::Appearance,
                theme_nav_icon,
                s.settings_tab_appearance,
                None,
            ),
            (
                SettingsTab::Account,
                Icon::Key,
                s.settings_tab_account,
                Some(conn_dot),
            ),
            (
                SettingsTab::Shortcuts,
                Icon::Shield,
                s.settings_tab_shortcuts,
                None,
            ),
            (SettingsTab::About, Icon::Spark, s.settings_tab_about, None),
        ];

        let outer = ui.max_rect();
        let detail_rect = if compact_settings {
            outer
        } else {
            let rail_w = SETTINGS_RAIL_W;
            let rail_rect = Rect::from_min_size(outer.min, Vec2::new(rail_w, dialog_h));
            ui.painter().rect_filled(
                rail_rect,
                Rounding {
                    nw: RADIUS_MODAL,
                    sw: RADIUS_MODAL,
                    ne: 0.0,
                    se: 0.0,
                },
                p.bg_rail,
            );
            ui.painter().line_segment(
                [
                    Pos2::new(rail_rect.right(), outer.top()),
                    Pos2::new(rail_rect.right(), outer.bottom()),
                ],
                Stroke::new(1.0_f32, p.border_subtle),
            );

            let rail_inner = rail_rect.shrink2(Vec2::new(10.0, 14.0));
            let mut rail_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rail_inner)
                    .layout(Layout::top_down(Align::Min)),
            );
            rail_ui.spacing_mut().item_spacing.y = 4.0;
            rail_ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.label(
                    RichText::new(s.settings_title)
                        .size(FONT_SECTION)
                        .strong()
                        .color(p.text_primary),
                );
            });
            rail_ui.add_space(10.0);

            for (tab, icon, label, dot) in nav_items {
                if settings_nav_item(&mut rail_ui, icon, label, active_tab == tab, dot, p).clicked()
                {
                    self.overlay = OverlayKind::Settings(tab);
                }
            }

            rail_ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    ui.label(RichText::new("v0.1.0").size(FONT_META).color(p.text_muted));
                });
                if settings_nav_item(ui, Icon::Bolt, s.setup_reopen_btn, false, None, p).clicked() {
                    self.overlay = OverlayKind::None;
                    self.show_onboarding = true;
                }
            });

            Rect::from_min_size(
                Pos2::new(rail_rect.right() + 1.0, outer.top()),
                Vec2::new((dialog_w - rail_w - 1.0).max(200.0), dialog_h),
            )
        };

        let detail_w = detail_rect.width();
        let mut detail_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(detail_rect)
                .layout(Layout::top_down(Align::Min)),
        );

        let (sec_title, sec_sub) = match active_tab {
            SettingsTab::General => (s.settings_tab_general, s.settings_general_sub),
            SettingsTab::Appearance => (s.settings_tab_appearance, s.settings_appearance_sub),
            SettingsTab::Account => (s.settings_tab_account, s.settings_account_sub),
            SettingsTab::Shortcuts => (s.settings_tab_shortcuts, s.settings_shortcuts_sub),
            SettingsTab::About => (s.settings_tab_about, s.settings_about_sub),
        };

        let h_pad = if compact_settings { 16.0 } else { 24.0 };
        Frame::none()
            .inner_margin(Margin {
                left: h_pad,
                right: 16.0,
                top: 18.0,
                bottom: 10.0,
            })
            .show(&mut detail_ui, |ui| {
                ui.set_width((detail_w - h_pad - 16.0).max(160.0));
                centered_row(ui, 28.0, |ui| {
                    ui.label(
                        RichText::new(sec_title)
                            .size(18.0)
                            .strong()
                            .color(p.text_primary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::ghost_icon_button(
                            ui,
                            Icon::Close,
                            28.0,
                            false,
                            false,
                            s.close_btn,
                        )
                        .clicked()
                        {
                            self.overlay = OverlayKind::None;
                        }
                    });
                });
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(sec_sub)
                            .size(FONT_META)
                            .color(p.text_secondary),
                    )
                    .wrap(),
                );
                if compact_settings {
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        for (tab, _, label, _) in nav_items {
                            if tab_btn(ui, label, active_tab == tab, p).clicked() {
                                self.overlay = OverlayKind::Settings(tab);
                            }
                        }
                    });
                }
            });

        // Pinned privacy banner ABOVE ScrollArea on Account & Backends (ZERO top clipping!)
        if active_tab == SettingsTab::Account {
            Frame::none()
                .inner_margin(Margin {
                    left: h_pad,
                    right: 16.0,
                    top: 0.0,
                    bottom: 10.0,
                })
                .show(&mut detail_ui, |ui| {
                    ui.set_width((detail_w - h_pad - 16.0).max(160.0));
                    self.draw_privacy_callout(ui, p);
                });
        }

        // Flush ScrollArea to right edge of detail pane, with generous inner right gutter
        let scroll_h = detail_ui.available_height().max(120.0);
        ScrollArea::vertical()
            .id_salt(("settings_detail_scroll", active_tab as u8))
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(&mut detail_ui, |ui| {
                Frame::none()
                    .inner_margin(Margin {
                        left: h_pad,
                        right: MODAL_SCROLL_RIGHT_PAD + 4.0,
                        top: 4.0,
                        bottom: 24.0,
                    })
                    .show(ui, |ui| {
                        ui.set_width((detail_w - h_pad - MODAL_SCROLL_RIGHT_PAD - 4.0).max(160.0));
                        match active_tab {
                            SettingsTab::General => self.draw_settings_general(ui, ctx, p),
                            SettingsTab::Appearance => self.draw_settings_appearance(ui, ctx, p),
                            SettingsTab::Account => self.draw_account_backends_body(ui, ctx, p),
                            SettingsTab::Shortcuts => self.draw_settings_shortcuts(ui, p),
                            SettingsTab::About => self.draw_settings_about(ui, p),
                        }
                    });
            });
    }

    fn draw_settings_general(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: Palette) {
        let s = tr(self.lang);
        let avail_w = ui.available_width();
        let inner_w = (avail_w - 32.0).max(160.0);
        let nested_fill = if p.is_dark() {
            p.bg_surface_elevated
        } else {
            p.bg_surface
        };

        // Group 1: Language + Workspace Folder
        theme::settings_group_frame(&p).show(ui, |ui| {
            ui.set_width(inner_w);

            // Row 1: Language (stacked cleanly so all 5 languages fit with zero overflow)
            ui.add_space(8.0);
            ui.label(
                RichText::new(s.settings_lang)
                    .size(FONT_CONTROL)
                    .strong()
                    .color(p.text_primary),
            );
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    RichText::new(s.settings_lang_desc)
                        .size(FONT_META)
                        .color(p.text_muted),
                )
                .wrap(),
            );
            ui.add_space(8.0);
            let lang_opts = ["한국어", "EN", "日本語", "中文", "ES"];
            let cur_idx = Lang::ALL.iter().position(|l| *l == self.lang).unwrap_or(0);
            if let Some(next_idx) = theme::segmented_control(ui, &p, &lang_opts, cur_idx) {
                if let Some(&new_lang) = Lang::ALL.get(next_idx) {
                    self.set_lang(ctx, new_lang);
                }
            }
            ui.add_space(10.0);

            settings_row_divider(ui, p);

            // Row 2: Workspace Folder + 1-click Native Browse
            ui.add_space(10.0);
            settings_split_row(
                ui,
                s.settings_workspace,
                s.settings_workspace_desc,
                p,
                |ui| {
                    if theme::secondary_button(ui, s.browse_folder_btn, &p).clicked() {
                        self.trigger_folder_picker(FolderPickTarget::Workspace);
                    }
                },
            );
            ui.add_space(8.0);
            ui.allocate_ui_with_layout(
                Vec2::new(inner_w, CONTROL_HEIGHT),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                    if theme::secondary_button(ui, s.workspace_apply_btn, &p).clicked() {
                        let cand = expand_tilde(self.workspace_input.trim());
                        if cand.is_dir() {
                            self.reload_workspace(cand);
                            self.set_toast(s.toast_workspace_updated);
                        } else {
                            self.set_toast(s.toast_workspace_invalid);
                        }
                    }
                    tonal_text_edit(
                        ui,
                        "settings_workspace_input",
                        &mut self.workspace_input,
                        "~/projects/...",
                        f32::INFINITY,
                        false,
                        p,
                    );
                },
            );
            ui.add_space(10.0);
        });

        ui.add_space(SPACE_CARD_GAP);

        // Group 2: Additional Allowed Folders (Multi-Drive C:/D:/E:) + External Attachments Toggle
        theme::settings_group_frame(&p).show(ui, |ui| {
            ui.set_width(inner_w);

            ui.add_space(8.0);
            let (allowed_title, allowed_desc) = if cfg!(target_os = "windows") {
                (s.settings_allowed_folders, s.settings_allowed_folders_desc)
            } else {
                (
                    s.settings_allowed_folders_unix,
                    s.settings_allowed_folders_desc_unix,
                )
            };
            settings_split_row(ui, allowed_title, allowed_desc, p, |ui| {
                if theme::secondary_button(ui, s.add_folder_btn, &p).clicked() {
                    self.trigger_folder_picker(FolderPickTarget::AllowedRoot);
                }
            });
            ui.add_space(8.0);

            if self.allowed_roots.is_empty() {
                ui.label(
                    RichText::new(s.settings_no_extra_folders)
                        .size(FONT_META)
                        .color(p.text_muted),
                );
            } else {
                let mut remove_idx: Option<usize> = None;
                for (idx, root) in self.allowed_roots.iter().enumerate() {
                    Frame::none()
                        .fill(nested_fill)
                        .rounding(Rounding::same(RADIUS_BTN))
                        .inner_margin(Margin::symmetric(10.0, 5.0))
                        .show(ui, |ui| {
                            centered_row(ui, 26.0, |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                paint_inline_icon(ui, Icon::Folder, 14.0, p.accent);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(root.display().to_string())
                                            .monospace()
                                            .size(FONT_META)
                                            .color(p.text_primary),
                                    )
                                    .truncate(),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if icons::ghost_icon_button(
                                        ui,
                                        Icon::Close,
                                        22.0,
                                        false,
                                        true,
                                        s.close_btn,
                                    )
                                    .clicked()
                                    {
                                        remove_idx = Some(idx);
                                    }
                                });
                            });
                        });
                    ui.add_space(4.0);
                }
                if let Some(i) = remove_idx {
                    self.allowed_roots.remove(i);
                    self.sync_security_guard();
                    self.persist_settings();
                }
            }

            ui.add_space(8.0);
            settings_row_divider(ui, p);
            ui.add_space(8.0);

            let mut allow_ext = self.allow_explicit_external_files;
            let allow_ext_lbl = if cfg!(target_os = "windows") {
                s.settings_allow_external_files
            } else {
                s.settings_allow_external_files_unix
            };
            settings_toggle_row(ui, allow_ext_lbl, None, &mut allow_ext, p);
            if allow_ext != self.allow_explicit_external_files {
                self.allow_explicit_external_files = allow_ext;
                self.sync_security_guard();
                self.persist_settings();
            }
            ui.add_space(8.0);
        });
    }

    fn draw_settings_appearance(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: Palette) {
        let s = tr(self.lang);
        let avail_w = ui.available_width();
        let inner_w = (avail_w - 32.0).max(160.0);

        theme::settings_group_frame(&p).show(ui, |ui| {
            ui.set_width(inner_w);

            ui.add_space(8.0);
            let mut next_theme: Option<ThemeMode> = None;
            settings_split_row(ui, s.theme_label, s.settings_theme_desc, p, |ui| {
                let opts = [s.theme_dark, s.theme_light];
                let sel = if self.theme_mode.is_dark() { 0 } else { 1 };
                if let Some(next) = theme::segmented_control(ui, &p, &opts, sel) {
                    next_theme = Some(if next == 0 {
                        ThemeMode::Dark
                    } else {
                        ThemeMode::Light
                    });
                }
            });
            if let Some(mode) = next_theme {
                self.set_theme(ctx, mode);
            }
            ui.add_space(10.0);

            settings_row_divider(ui, p);
            ui.add_space(12.0);

            // Live Dark / Light visual preview cards
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SPACE_CARD_GAP;
                let card_w = ((ui.available_width() - SPACE_CARD_GAP) * 0.5).clamp(120.0, 280.0);
                if theme_mode_card(
                    ui,
                    card_w,
                    84.0,
                    ThemeMode::Dark,
                    s.theme_dark,
                    self.theme_mode == ThemeMode::Dark,
                    p,
                )
                .clicked()
                {
                    self.set_theme(ctx, ThemeMode::Dark);
                }
                if theme_mode_card(
                    ui,
                    card_w,
                    84.0,
                    ThemeMode::Light,
                    s.theme_light,
                    self.theme_mode == ThemeMode::Light,
                    p,
                )
                .clicked()
                {
                    self.set_theme(ctx, ThemeMode::Light);
                }
            });
            ui.add_space(10.0);
        });
    }

    fn draw_settings_shortcuts(&mut self, ui: &mut egui::Ui, p: Palette) {
        let s = tr(self.lang);
        let avail_w = ui.available_width();
        let inner_w = (avail_w - 32.0).max(160.0);

        // Group 1: Global Hotkey, Enter to Send, Auto-Edit
        theme::settings_group_frame(&p).show(ui, |ui| {
            ui.set_width(inner_w);

            ui.add_space(8.0);
            let prev_hk_enabled = self.hotkey_enabled;
            settings_toggle_row(
                ui,
                s.settings_hotkey_enable,
                Some(s.settings_hotkey_desc),
                &mut self.hotkey_enabled,
                p,
            );
            if self.hotkey_enabled != prev_hk_enabled {
                if self.hotkey_enabled {
                    if self.hotkey_spec.trim().is_empty()
                        || self.hotkey_spec.trim().eq_ignore_ascii_case("none")
                    {
                        self.hotkey_spec = DEFAULT_HOTKEY_SPEC.to_string();
                    }
                    self.rebind_global_hotkey();
                } else {
                    self.disable_global_hotkey();
                }
            }
            if self.hotkey_enabled {
                ui.add_space(8.0);
                let mut save_hotkey = false;
                settings_split_row(ui, s.settings_hotkey, "", p, |ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                    if theme::primary_button(ui, s.save_btn, &p).clicked() {
                        save_hotkey = true;
                    }
                    tonal_text_edit(
                        ui,
                        "settings_hotkey_input",
                        &mut self.hotkey_spec,
                        DEFAULT_HOTKEY_SPEC,
                        148.0,
                        false,
                        p,
                    );
                });
                if save_hotkey {
                    self.rebind_global_hotkey();
                }
                if is_wayland_session() {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(s.settings_hotkey_wayland_note)
                                .size(FONT_META)
                                .color(p.text_muted),
                        )
                        .wrap(),
                    );
                } else if let Some(ref err) = self.hotkey_error {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{} ({err})", s.settings_hotkey_failed))
                                .size(FONT_META)
                                .color(p.amber),
                        )
                        .wrap(),
                    );
                }
            }
            ui.add_space(10.0);

            settings_row_divider(ui, p);
            ui.add_space(8.0);

            let prev_enter = self.enter_to_send;
            let enter_lbl = format_shortcut_text(s.settings_enter_send);
            settings_toggle_row(ui, &enter_lbl, None, &mut self.enter_to_send, p);
            if self.enter_to_send != prev_enter {
                self.persist_settings();
            }
            ui.add_space(8.0);

            settings_row_divider(ui, p);
            ui.add_space(8.0);

            let prev_auto = self.auto_edit;
            settings_toggle_row(
                ui,
                s.settings_auto_edit_title,
                Some(s.edit_mode_tooltip),
                &mut self.auto_edit,
                p,
            );
            if self.auto_edit != prev_auto {
                self.persist_settings();
                self.set_toast(if self.auto_edit {
                    s.toast_auto_edit_on
                } else {
                    s.toast_auto_edit_off
                });
            }
            ui.add_space(8.0);
        });

        ui.add_space(SPACE_CARD_GAP);

        // Group 2: Pre-send Secret Guard & Fullscreen Auto-Yield toggles
        theme::settings_group_frame(&p).show(ui, |ui| {
            ui.set_width(inner_w);

            ui.add_space(8.0);
            let prev_guard = self.secret_guard_enabled;
            settings_toggle_row(
                ui,
                s.settings_secret_guard_title,
                Some(s.privacy_secret_guard_desc),
                &mut self.secret_guard_enabled,
                p,
            );
            if self.secret_guard_enabled != prev_guard {
                self.persist_settings();
            }
            ui.add_space(8.0);

            settings_row_divider(ui, p);
            ui.add_space(8.0);

            let prev_fs = self.fullscreen_auto_yield;
            settings_toggle_row(
                ui,
                s.settings_fullscreen_title,
                Some(s.privacy_fullscreen_desc),
                &mut self.fullscreen_auto_yield,
                p,
            );
            if self.fullscreen_auto_yield != prev_fs {
                self.persist_settings();
            }
            ui.add_space(8.0);
        });
    }

    fn draw_settings_about(&self, ui: &mut egui::Ui, p: Palette) {
        let s = tr(self.lang);
        let avail_w = ui.available_width();

        theme::settings_group_frame(&p).show(ui, |ui| {
            ui.set_width((avail_w - 32.0).max(160.0));
            ui.add_space(8.0);
            centered_row(ui, 40.0, |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                icons::brand_mark_widget(ui, 36.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(
                        RichText::new("gemini-dock v0.1.0")
                            .size(FONT_SECTION)
                            .strong()
                            .color(p.text_primary),
                    );
                    ui.label(
                        RichText::new("Pure Rust · egui/eframe · SQLite FTS5 · GPL-3.0")
                            .size(FONT_META)
                            .color(p.text_muted),
                    );
                });
            });
            ui.add_space(8.0);
        });

        ui.add_space(SPACE_CARD_GAP);

        theme::settings_group_frame(&p).show(ui, |ui| {
            ui.set_width((avail_w - 32.0).max(160.0));
            ui.add_space(8.0);
            ui.label(
                RichText::new(s.settings_about_hdr)
                    .size(FONT_CONTROL)
                    .strong()
                    .color(p.text_primary),
            );
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new(s.trademark_disclaimer)
                        .size(FONT_META)
                        .color(p.text_secondary),
                )
                .wrap(),
            );
            ui.add_space(8.0);
        });
    }

    fn draw_privacy_callout(&self, ui: &mut egui::Ui, p: Palette) {
        let s = tr(self.lang);
        Frame::none()
            .fill(p.accent_tint)
            .rounding(Rounding::same(RADIUS_CARD))
            .inner_margin(Margin::symmetric(12.0, 9.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                    ui.vertical(|ui| {
                        ui.add_space(2.0);
                        paint_inline_icon(ui, Icon::Shield, 15.0, p.accent);
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(s.login_tos_note)
                                .size(FONT_META)
                                .color(p.text_secondary),
                        )
                        .wrap(),
                    );
                });
            });
    }

    fn draw_account_backends_body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: Palette) {
        let s = tr(self.lang);
        let avail_w = ui.available_width();
        let inner_w = (avail_w - 32.0).max(160.0);

        // Top Hero Card: Gemini Web Mode (Built-in WebView2 on Windows, paired --app on Linux)
        let web_active = self.app_mode == AppMode::GeminiWeb;
        let embedded_supported = EmbeddedGeminiWeb::is_supported();
        let browser_badge = self
            .detected_browser_name
            .as_deref()
            .map(|b| format!("{b} {}", s.web_browser_detected_suffix))
            .unwrap_or_else(|| s.web_browser_fallback_badge.to_string());
        let (card_title, card_desc, status_badge, status_dot_col) = if embedded_supported {
            let dot = if self.embedded_web_error.is_none() {
                p.green
            } else {
                p.amber
            };
            let badge = if self.embedded_web_error.is_none() {
                s.web_embedded_badge.to_string()
            } else {
                browser_badge
            };
            (
                s.web_embedded_settings_title,
                s.web_embedded_hero_desc,
                badge,
                dot,
            )
        } else {
            (
                s.web_settings_hero_title,
                s.web_hero_desc,
                browser_badge,
                p.green,
            )
        };
        settings_backend_frame(&p, web_active).show(ui, |ui| {
            ui.set_width(inner_w);
            ui.add_space(6.0);
            centered_row(ui, CONTROL_HEIGHT, |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_CONTROL_GAP;
                paint_status_dot(ui, status_dot_col);
                ui.label(
                    RichText::new(card_title)
                        .strong()
                        .size(FONT_CONTROL)
                        .color(p.text_primary),
                );
                origin_tag(ui, &status_badge, p);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if web_active {
                        active_tag(ui, s.login_active_badge, p);
                    } else if theme::ghost_button(ui, s.web_switch_btn, &p).clicked() {
                        self.set_app_mode(AppMode::GeminiWeb);
                    }
                });
            });
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(card_desc)
                        .size(FONT_META)
                        .color(p.text_secondary),
                )
                .wrap(),
            );
            if let Some(ref err_msg) = self.embedded_web_error {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(RichText::new(err_msg).size(FONT_META).color(p.amber)).wrap(),
                );
            }
            if embedded_supported {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(s.web_login_notice)
                            .size(FONT_META)
                            .color(p.amber),
                    )
                    .wrap(),
                );
                let profile_dir = EmbeddedGeminiWeb::profile_dir();
                ui.add_space(8.0);
                ui.label(
                    RichText::new(s.web_profile_dir_label)
                        .size(FONT_META)
                        .color(p.text_muted),
                );
                ui.add_space(3.0);
                Frame::none()
                    .fill(p.bg_code_body)
                    .rounding(Rounding::same(RADIUS_BTN))
                    .inner_margin(Margin::symmetric(10.0, 6.0))
                    .show(ui, |ui| {
                        ui.set_width((inner_w - 20.0).max(120.0));
                        ui.add(
                            egui::Label::new(
                                RichText::new(profile_dir.display().to_string())
                                    .monospace()
                                    .size(FONT_META)
                                    .color(p.text_secondary),
                            )
                            .wrap(),
                        );
                    });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(SPACE_CONTROL_GAP, 6.0);
                    if theme::secondary_button(ui, s.web_open_profile_btn, &p).clicked() {
                        let _ = std::fs::create_dir_all(&profile_dir);
                        let _ = open_in_file_manager(&profile_dir);
                    }
                    if theme::ghost_button(ui, s.web_open_external_app_btn, &p).clicked() {
                        self.set_app_mode(AppMode::GeminiWeb);
                        self.overlay = OverlayKind::None;
                        self.launch_and_snap_gemini_web(ctx, false);
                    }
                });
            } else {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(SPACE_CONTROL_GAP, 6.0);
                    if theme::primary_button(ui, s.web_settings_open_btn, &p).clicked() {
                        self.set_app_mode(AppMode::GeminiWeb);
                        self.launch_and_snap_gemini_web(ctx, false);
                    }
                });
            }
            if !embedded_supported || self.embedded_web_error.is_some() {
                ui.add_space(8.0);
                settings_row_divider(ui, p);
                ui.add_space(6.0);
                let prev_focus = self.web_auto_focus;
                settings_toggle_row(
                    ui,
                    s.web_auto_focus_toggle,
                    Some(s.web_auto_focus_desc),
                    &mut self.web_auto_focus,
                    p,
                );
                if self.web_auto_focus != prev_focus {
                    self.persist_settings();
                }
            }
            ui.add_space(6.0);
        });
        ui.add_space(SPACE_CARD_GAP);

        // Method 1 (Direct): Direct Official Gemini API Key (Zero Terminal / Node)
        self.draw_direct_api_key_card(ui, avail_w, p);
        ui.add_space(SPACE_CARD_GAP);

        // Secondary Collapsible: CLI & Local AI (Antigravity · Gemini CLI · Ollama)
        self.draw_other_backends_collapsible(ui, ctx, avail_w, p);
        ui.add_space(SPACE_CARD_GAP);

        // Quota Auto-Fallback Group (with crisp Unicode arrows →)
        theme::settings_group_frame(&p).show(ui, |ui| {
            ui.set_width(inner_w);
            ui.add_space(6.0);
            let prev_fb = self.fallback_chain.enabled;
            settings_toggle_row(
                ui,
                s.settings_fallback,
                None,
                &mut self.fallback_chain.enabled,
                p,
            );
            if self.fallback_chain.enabled != prev_fb {
                self.persist_settings();
            }
            ui.add_space(6.0);
        });
    }

    fn disable_global_hotkey(&mut self) {
        if let Some(ref listener) = self.hotkey_listener {
            listener.stop();
        }
        self.hotkey_listener = None;
        self.hotkey_handle = None;
        self.hotkey_enabled = false;
        self.hotkey_error = None;
        self.persist_settings();
        self.set_toast(tr(self.lang).toast_settings_saved);
    }

    fn format_shortcut_hint_bar(&self) -> String {
        let s = tr(self.lang);
        let rest = format_shortcut_text(s.shortcut_hint_rest);
        if self.hotkey_enabled
            && !self.hotkey_spec.trim().is_empty()
            && !self.hotkey_spec.trim().eq_ignore_ascii_case("none")
        {
            format!(
                "{} {}  ·  {rest}",
                self.hotkey_spec.trim(),
                s.shortcut_hint_toggle_word
            )
        } else {
            rest
        }
    }

    fn rebind_global_hotkey(&mut self) {
        let s = tr(self.lang);
        let new_spec = self.hotkey_spec.trim().to_string();
        if new_spec.is_empty() || new_spec.eq_ignore_ascii_case("none") {
            self.disable_global_hotkey();
            return;
        }
        if let Some(ref mut handle) = self.hotkey_handle {
            match handle.rebind(&new_spec) {
                Ok(new_id) => {
                    if let Some(ref listener) = self.hotkey_listener {
                        listener.set_hotkey_id(new_id);
                    }
                    self.hotkey_enabled = true;
                    self.hotkey_error = None;
                    self.persist_settings();
                    self.set_toast(format!("{}: {new_spec}", s.toast_hotkey_prefix));
                }
                Err(e) => {
                    self.hotkey_error = Some(e.to_string());
                    self.set_toast(e.to_string());
                }
            }
        } else {
            match GlobalHotkeyHandle::register(&new_spec) {
                Ok(handle) => {
                    let id = handle.hotkey_id();
                    if let Some(ref listener) = self.hotkey_listener {
                        listener.set_hotkey_id(id);
                    } else {
                        let ctx_cb = self.egui_ctx.clone();
                        let min_flag = Arc::clone(&self.window_minimized);
                        let focus_flag = Arc::clone(&self.window_focused);
                        self.hotkey_listener = Some(spawn_hotkey_listener(id, move || {
                            let is_min = min_flag.load(Ordering::SeqCst);
                            let is_foc = focus_flag.load(Ordering::SeqCst);
                            if is_min || !is_foc {
                                ctx_cb.send_viewport_cmd(ViewportCommand::Visible(true));
                                ctx_cb.send_viewport_cmd(ViewportCommand::Minimized(false));
                                ctx_cb.send_viewport_cmd(ViewportCommand::Focus);
                                min_flag.store(false, Ordering::SeqCst);
                                focus_flag.store(true, Ordering::SeqCst);
                            } else {
                                ctx_cb.send_viewport_cmd(ViewportCommand::Minimized(true));
                                min_flag.store(true, Ordering::SeqCst);
                                focus_flag.store(false, Ordering::SeqCst);
                            }
                            ctx_cb.request_repaint();
                        }));
                    }
                    self.hotkey_handle = Some(handle);
                    self.hotkey_enabled = true;
                    self.hotkey_error = None;
                    self.persist_settings();
                    self.set_toast(format!("{}: {new_spec}", s.toast_hotkey_prefix));
                }
                Err(e) => {
                    self.hotkey_error = Some(e.to_string());
                    self.set_toast(e.to_string());
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // 9. Borderless Toast + 8-Way Frameless Resize + 1px Outer Edge
    // -----------------------------------------------------------------------

    fn draw_toast(&mut self, ctx: &egui::Context, p: Palette) {
        let Some((ref msg, ts)) = self.toast else {
            return;
        };
        let elapsed = ts.elapsed().as_secs_f32();
        if elapsed >= TOAST_DURATION_SECS {
            self.toast = None;
            return;
        }
        let remaining = (TOAST_DURATION_SECS - elapsed).max(0.05);
        ctx.request_repaint_after(Duration::from_secs_f32(remaining));

        let toast_y = if self.use_embedded_web() && !self.is_webview_blocked(ctx) {
            5.0
        } else {
            48.0
        };
        egui::Area::new(Id::new("floating_toast"))
            .order(Order::Tooltip)
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, toast_y))
            .interactable(false)
            .show(ctx, |ui| {
                Frame::none()
                    .fill(p.bg_surface_elevated)
                    .rounding(Rounding::same(RADIUS_BTN))
                    .shadow(theme::modal_shadow(&p))
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(Margin::symmetric(14.0, 8.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new(msg).size(FONT_CONTROL).color(p.text_primary));
                    });
            });
    }

    fn handle_frameless_resize_and_border(&mut self, ctx: &egui::Context, p: Palette) {
        let rect = ctx.screen_rect();

        // On Windows 11 when DWM actually accepted both rounded corners and border color,
        // DWM draws the native anti-aliased border; on Windows 10 (where DWM border color is
        // unavailable) or non-Windows platforms, keep the crisp 1px egui outer border.
        let native_win11_border = cfg!(target_os = "windows") && self.win11_native_border;
        if !self.is_maximized && !native_win11_border {
            ctx.layer_painter(LayerId::new(
                Order::Foreground,
                Id::new("outer_window_border"),
            ))
            .rect_stroke(
                rect.shrink(0.5),
                Rounding::ZERO,
                Stroke::new(1.0_f32, p.border_default),
            );
        }

        // On Windows, native Win32 WS_THICKFRAME + WM_NCHITTEST handles 8-way resize smoothly
        // once chrome is applied (both Win10 & Win11); keep egui BeginResize fallback elsewhere.
        if (cfg!(target_os = "windows") && self.win_chrome_applied)
            || self.is_maximized
            || ctx.is_using_pointer()
        {
            return;
        }
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };

        let left = pos.x - rect.left() <= RESIZE_BORDER_PX;
        let right = rect.right() - pos.x <= RESIZE_BORDER_PX;
        let top = pos.y - rect.top() <= RESIZE_BORDER_PX;
        let bottom = rect.bottom() - pos.y <= RESIZE_BORDER_PX;

        let dir_and_cursor = match (left, right, top, bottom) {
            (true, false, true, false) => {
                Some((ResizeDirection::NorthWest, CursorIcon::ResizeNwSe))
            }
            (false, true, true, false) => {
                Some((ResizeDirection::NorthEast, CursorIcon::ResizeNeSw))
            }
            (true, false, false, true) => {
                Some((ResizeDirection::SouthWest, CursorIcon::ResizeNeSw))
            }
            (false, true, false, true) => {
                Some((ResizeDirection::SouthEast, CursorIcon::ResizeNwSe))
            }
            (true, false, false, false) => {
                Some((ResizeDirection::West, CursorIcon::ResizeHorizontal))
            }
            (false, true, false, false) => {
                Some((ResizeDirection::East, CursorIcon::ResizeHorizontal))
            }
            (false, false, true, false) => {
                Some((ResizeDirection::North, CursorIcon::ResizeVertical))
            }
            (false, false, false, true) => {
                Some((ResizeDirection::South, CursorIcon::ResizeVertical))
            }
            _ => None,
        };

        if let Some((dir, icon)) = dir_and_cursor {
            ctx.set_cursor_icon(icon);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
            }
        }
    }

    fn handle_screenshot_capture(&mut self, ctx: &egui::Context) {
        let Some(out_path) = self.screenshot_out.clone() else {
            return;
        };

        let captured = ctx.input(|i| {
            i.raw.events.iter().find_map(|ev| match ev {
                Event::Screenshot { image, .. } => Some(Arc::clone(image)),
                _ => None,
            })
        });

        if let Some(img) = captured {
            if let Some(parent) = out_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let mut rgba = Vec::with_capacity(img.pixels.len() * 4);
            for px in &img.pixels {
                rgba.extend_from_slice(&px.to_array());
            }
            let _ = image::save_buffer(
                &out_path,
                &rgba,
                img.size[0] as u32,
                img.size[1] as u32,
                image::ColorType::Rgba8,
            );
            self.screenshot_out = None;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        self.screenshot_frames += 1;
        if self.screenshot_frames >= 5 && !self.screenshot_requested {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot);
        }
        ctx.request_repaint();
    }
}

impl eframe::App for GeminiDockApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let [r, g, b, _] = theme::palette(self.theme_mode).bg_canvas.to_array();
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_worker_events();
        self.drain_bg_results();
        self.handle_fullscreen_auto_yield(ctx);
        self.ime_committed_this_frame = false;

        // Auto-poll Gemini CLI auth status every 2s while Connect/Onboarding modal is open
        // after launching official Google sign-in, so it flips to green automatically.
        let in_connect_ui =
            self.show_onboarding || self.overlay == OverlayKind::Settings(SettingsTab::Account);
        if self.gemini_signin_polling && in_connect_ui {
            if self.last_auth_poll.elapsed() >= Duration::from_secs(2) {
                self.last_auth_poll = Instant::now();
                self.trigger_auth_poll();
            }
            ctx.request_repaint_after(Duration::from_millis(500));
        }

        ctx.input(|i| {
            let vp = i.viewport();
            if let Some(m) = vp.maximized {
                self.is_maximized = m;
            }
            if let Some(min) = vp.minimized {
                self.window_minimized.store(min, Ordering::SeqCst);
            }
            if let Some(foc) = vp.focused {
                self.window_focused.store(foc, Ordering::SeqCst);
            }
            if !self.is_maximized && !self.docked_right {
                if let Some(outer) = vp.outer_rect {
                    self.last_known_outer_pos = Some(outer.min);
                }
                if let Some(inner) = vp.inner_rect {
                    if inner.width() >= 400.0 && inner.height() >= 420.0 {
                        self.last_known_inner_size = Some(inner.size());
                    }
                }
            }
            for ev in &i.raw.events {
                if let Event::Ime(ime) = ev {
                    match ime {
                        ImeEvent::Preedit(s) => self.ime_composing = !s.is_empty(),
                        ImeEvent::Commit(_) => {
                            self.ime_composing = false;
                            self.ime_committed_this_frame = true;
                        }
                        ImeEvent::Disabled => self.ime_composing = false,
                        ImeEvent::Enabled => {}
                    }
                }
            }
        });

        // Debounced window geometry persistence (skip docked/screenshot/onboarding states)
        if !self.show_onboarding && self.screenshot_out.is_none() && !self.docked_right {
            let cur_w = self.last_known_inner_size.map(|sz| sz.x.round());
            let cur_h = self.last_known_inner_size.map(|sz| sz.y.round());
            let size_changed = cur_w != self.window_width_saved
                || cur_h != self.window_height_saved
                || self.is_maximized != self.window_maximized_saved;
            if size_changed {
                if let Some(w) = cur_w {
                    self.window_width_saved = Some(w);
                }
                if let Some(h) = cur_h {
                    self.window_height_saved = Some(h);
                }
                self.window_maximized_saved = self.is_maximized;
                self.window_resize_dirty_since = Some(Instant::now());
            }
            if let Some(ts) = self.window_resize_dirty_since {
                if ts.elapsed() >= Duration::from_millis(800) {
                    self.window_resize_dirty_since = None;
                    self.persist_settings();
                }
            }
        }

        if self.native_hwnd.is_some()
            && (!self.win_chrome_applied || self.is_maximized != self.last_chrome_maximized)
        {
            self.apply_win_chrome();
        }

        let p = theme::palette(self.theme_mode);
        let screen_w = ctx.screen_rect().width();
        let is_compact = screen_w < COMPACT_BREAKPOINT;

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.overlay == OverlayKind::SkillsMcp
                && (self.creating_skill_inline
                    || self.creating_rule_inline
                    || self.pending_delete_skill_path.is_some()
                    || self.pending_delete_rule_path.is_some())
            {
                self.clear_skills_modal_transient_state();
            } else if self.overlay != OverlayKind::None {
                self.clear_skills_modal_transient_state();
                self.overlay = OverlayKind::None;
            } else if !self.pending_secret_hits.is_empty() {
                self.pending_secret_hits.clear();
                self.pending_secret_prompt = None;
            } else if self.swarm.active_worker().status == WorkerStatus::Running {
                self.swarm.stop_active();
                self.set_toast(tr(self.lang).toast_stopped);
            }
        }
        if !self.show_onboarding && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            self.toggle_overlay(OverlayKind::Search);
        }
        if !self.show_onboarding
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::E))
        {
            self.trigger_error_1s_snap();
        }
        if !self.show_onboarding
            && self.composer_focused_last_frame
            && self.overlay == OverlayKind::None
            && ctx.input(|i| i.modifiers.command && i.key_pressed(Key::V))
        {
            self.handle_clipboard_image_paste(ctx);
        }

        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            if let Some(raw_path) = f.path {
                self.attach_user_file(raw_path);
            }
        }

        // Hide native WebView2 child HWND before panels/modals paint when blocked or not in Web mode
        if self.app_mode != AppMode::GeminiWeb || self.is_webview_blocked(ctx) {
            if let Some(w) = self.embedded_web.as_mut() {
                w.set_visible(false);
            }
        }

        // 1. Minimal 40px Titlebar
        self.draw_titlebar(ctx, p, screen_w);

        // 2. Navigation (hidden during First-Run Guided Setup)
        if !self.show_onboarding {
            if is_compact {
                self.draw_compact_nav(ctx, p);
            } else {
                self.draw_left_sidebar(ctx, p);
            }
        }

        // 3. Collapsible Right Diff/Terminal Inspector
        self.draw_right_inspector(ctx, p, is_compact);

        // 4. Auto-sized Bottom Composer Panel (never clips or drops below viewport!)
        let pad_x = if is_compact { 14.0 } else { 28.0 };
        if !self.show_onboarding {
            let m = Margin {
                left: pad_x,
                right: pad_x,
                top: 2.0,
                bottom: 10.0,
            };
            egui::TopBottomPanel::bottom("composer_panel")
                .resizable(false)
                .frame(Frame::none().fill(p.bg_canvas).inner_margin(m))
                .show(ctx, |ui| {
                    self.draw_composer(ui, ctx, p, is_compact);
                });
        }

        // 5. Main Canvas (First-Run Guided Setup, Embedded Gemini Web, OR Chat Canvas)
        let embedded_stage = !self.show_onboarding && self.show_embedded_web_stage();
        let canvas_m = if embedded_stage {
            Margin {
                left: 8.0,
                right: 8.0,
                top: 4.0,
                bottom: 4.0,
            }
        } else {
            Margin {
                left: pad_x,
                right: pad_x,
                top: 10.0,
                bottom: 4.0,
            }
        };
        egui::CentralPanel::default()
            .frame(Frame::none().fill(p.bg_canvas).inner_margin(canvas_m))
            .show(ctx, |ui| {
                if self.show_onboarding {
                    self.draw_onboarding(ui, ctx, p);
                    return;
                }

                if embedded_stage {
                    self.draw_embedded_web_stage(ui, ctx, p, is_compact);
                } else if self.swarm.active_worker().messages.is_empty() {
                    self.draw_welcome(ui, ctx, p, is_compact);
                } else {
                    self.draw_chat_stream(ui, ctx, p, is_compact);
                }

                if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                    let s = tr(self.lang);
                    let r = ctx.screen_rect().shrink(14.0);
                    ui.painter()
                        .rect_filled(r, Rounding::same(RADIUS_CARD), p.backdrop_scrim);
                    ui.painter().rect_stroke(
                        r,
                        Rounding::same(RADIUS_CARD),
                        Stroke::new(2.0_f32, p.accent),
                    );
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        s.drop_overlay,
                        FontId::proportional(FONT_SECTION),
                        p.text_primary,
                    );
                }
            });

        // 5. Borderless Overlay Sheets
        self.draw_overlays(ctx, p);

        if self.app_mode != AppMode::GeminiWeb || self.is_webview_blocked(ctx) {
            if let Some(w) = self.embedded_web.as_mut() {
                w.set_visible(false);
            }
        }

        // 6. Floating Top-Center Toast
        self.draw_toast(ctx, p);

        // 7. 8-Direction Frameless Resize & Crisp 1px Outer Border
        self.handle_frameless_resize_and_border(ctx, p);

        // 8. Headless-Safe Self-Screenshot Capture
        self.handle_screenshot_capture(ctx);
    }
}

// ---------------------------------------------------------------------------
// Helper Functions & Unified Borderless Component Widgets
// ---------------------------------------------------------------------------

fn rect_to_physical_px(rect: Rect, pixels_per_point: f32) -> (i32, i32, u32, u32) {
    let ppp = pixels_per_point.max(1.0_f32);
    let x = (rect.left() * ppp).round() as i32;
    let y = (rect.top() * ppp).round() as i32;
    let w = (rect.width() * ppp).round().max(1.0_f32) as u32;
    let h = (rect.height() * ppp).round().max(1.0_f32) as u32;
    (x, y, w, h)
}

/// Returns whether the embedded-web stage has room for the login-guidance banner
/// (small embedded demo screenshots stay clean without the extra row).
fn rect_available_banner(avail_w: f32) -> bool {
    avail_w >= 420.0
}

fn embedded_wf_chip(ui: &mut egui::Ui, label: &str, active: bool, p: Palette) -> egui::Response {
    let font = FontId::proportional(FONT_META);
    let fg = if active { p.accent_text } else { p.text_muted };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), fg);
    let w = galley.size().x + 14.0_f32;
    let h = 22.0_f32;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let bg = if active {
        p.accent_tint
    } else if resp.hovered() {
        p.bg_surface_elevated
    } else {
        p.bg_canvas
    };
    let fg_draw = if active {
        p.accent_text
    } else if resp.hovered() {
        p.text_primary
    } else {
        p.text_muted
    };
    ui.painter()
        .rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, fg_draw);
    ui.painter().galley(
        Pos2::new(
            rect.center().x - g.size().x * 0.5_f32,
            rect.center().y - g.size().y * 0.5_f32,
        ),
        g,
        fg_draw,
    );
    resp
}

fn backend_for_model(model_id: &str) -> BackendKind {
    let low = model_id.to_ascii_lowercase();
    if low.starts_with("agy") {
        BackendKind::AntigravityCli
    } else if low == "local" || low.starts_with("local-") {
        BackendKind::LocalOpenAi
    } else {
        BackendKind::GeminiCli
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecordReplyOutcome {
    Saved,
    Empty,
    SameAsPrompt,
}

fn resolve_initial_app_mode(saved: &AppSettings) -> AppMode {
    if let Some(m) = saved.app_mode {
        return m;
    }
    let has_api_key = saved
        .gemini_api_key
        .as_deref()
        .is_some_and(|k| !k.trim().is_empty());
    let has_direct_backend = matches!(
        saved.backend_kind,
        Some(BackendKind::LocalOpenAi | BackendKind::AntigravityCli)
    );
    if has_api_key || has_direct_backend {
        AppMode::Direct
    } else {
        AppMode::GeminiWeb
    }
}

fn fence_lang_for_path(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "rs" => "rust",
        "ts" | "tsx" => "ts",
        "js" | "jsx" | "mjs" | "cjs" => "js",
        "py" => "python",
        "go" => "go",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" | "hh" => "cpp",
        "cs" => "csharp",
        "rb" => "ruby",
        "php" => "php",
        "swift" => "swift",
        "sh" | "bash" | "zsh" => "bash",
        "ps1" => "powershell",
        "json" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "xml" | "html" | "htm" => "html",
        "css" | "scss" => "css",
        "sql" => "sql",
        "md" | "markdown" => "markdown",
        _ => {
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("Dockerfile"))
            {
                "dockerfile"
            } else {
                ""
            }
        }
    }
}

fn model_display_label<'a>(model_id: &str, local_label: &'a str) -> &'a str {
    MODEL_PRESETS
        .iter()
        .find(|(_, id, _)| *id == model_id)
        .map(|(l, id, _)| if *id == "local" { local_label } else { *l })
        .unwrap_or("Gemini 2.5 Pro")
}

fn is_image_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg"
    )
}

fn format_gem_instructions(active_ctx: &str) -> String {
    let body = active_ctx.trim();
    if body.is_empty() {
        return String::new();
    }
    format!(
        "# Custom Gem Instructions (from gemini-dock)\n\n\
         Follow all project rules and active skills below for every response in this Gem.\n\n\
         {body}\n"
    )
}

fn gemini_web_workflow_directive(wf: WorkflowKind) -> &'static str {
    match wf {
        WorkflowKind::Swarm => concat!(
            "Break this task into focused specialist perspectives ",
            "(Architecture, Implementation, Edge Cases & Verification). ",
            "Analyze each angle distinctly, then synthesize one cohesive final solution."
        ),
        other => other.directive(),
    }
}

fn assemble_gemini_web_prompt(
    active_ctx: &str,
    workflows: &[WorkflowKind],
    chips: &[AttachmentChip],
    workspace_root: &Path,
    guard: &SecurityGuard,
    secret_guard_enabled: bool,
    user_task: &str,
) -> (String, bool) {
    const MAX_PER_FILE_BYTES: usize = 48 * 1024;
    const MAX_TOTAL_FILE_BYTES: usize = 120 * 1024;

    let mut sections: Vec<String> = Vec::new();
    let mut had_images = false;

    // 1. [RULES & SKILLS]
    let ctx_trim = active_ctx.trim();
    if !ctx_trim.is_empty() {
        sections.push(format!("[RULES & SKILLS]\n{ctx_trim}"));
    }

    // 2. [WORKFLOW]
    if !workflows.is_empty() {
        let names: Vec<&str> = workflows.iter().map(|w| w.cmd()).collect();
        let mut wf_buf = format!("[WORKFLOW]\nActive: {}\n", names.join(" + "));
        for &wf in workflows {
            let dir = gemini_web_workflow_directive(wf);
            wf_buf.push_str(&format!("- {}: {dir}\n", wf.cmd()));
        }
        sections.push(wf_buf.trim_end().to_string());
    }

    // 3. [WORKSPACE FILES]
    let mut files_buf = String::new();
    let mut total_bytes = 0usize;
    for chip in chips {
        if chip.texture.is_some() || chip.path.as_deref().is_some_and(is_image_path) {
            had_images = true;
            files_buf.push_str(&format!(
                "- [Image attached locally: `{}` — drag into Gemini Web if needed]\n",
                chip.label
            ));
            continue;
        }
        if let Some(ref inline) = chip.inline_text {
            let trimmed = inline.trim();
            if !trimmed.is_empty() && total_bytes < MAX_TOTAL_FILE_BYTES {
                let rem = MAX_TOTAL_FILE_BYTES - total_bytes;
                let take_budget = rem.min(MAX_PER_FILE_BYTES);
                let (slice, truncated) = truncate_utf8_bytes(trimmed, take_budget);
                total_bytes += slice.len();
                files_buf.push_str(&format!("### {}\n{}", chip.label, slice));
                if truncated {
                    files_buf.push_str("\n...[truncated]");
                }
                files_buf.push_str("\n\n");
            }
            continue;
        }
        if let Some(ref raw_path) = chip.path {
            let Ok(validated) = guard.validate_user_attached_path(raw_path) else {
                continue;
            };
            if total_bytes >= MAX_TOTAL_FILE_BYTES {
                break;
            }
            let Ok(bytes) = std::fs::read(&validated) else {
                continue;
            };
            if bytes.iter().take(1024).any(|&b| b == 0) {
                continue;
            }
            let raw_text = String::from_utf8_lossy(&bytes);
            let rem = MAX_TOTAL_FILE_BYTES - total_bytes;
            let take_budget = rem.min(MAX_PER_FILE_BYTES);
            let (slice, truncated) = truncate_utf8_bytes(&raw_text, take_budget);
            total_bytes += slice.len();
            let rel_header = validated
                .strip_prefix(workspace_root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| chip.label.trim_start_matches('@').to_string());
            let lang = fence_lang_for_path(&validated);
            let fence = if slice.contains("```") { "````" } else { "```" };
            files_buf.push_str(&format!("### File: `{rel_header}`\n{fence}{lang}\n{slice}"));
            if !slice.ends_with('\n') {
                files_buf.push('\n');
            }
            if truncated {
                files_buf.push_str("...[truncated]\n");
            }
            files_buf.push_str(&format!("{fence}\n\n"));
        }
    }
    if !files_buf.trim().is_empty() {
        sections.push(format!("[WORKSPACE FILES]\n{}", files_buf.trim_end()));
    }

    // 4. [REQUEST]
    let task_trim = user_task.trim();
    if !task_trim.is_empty() {
        sections.push(format!("[REQUEST]\n{task_trim}"));
    }

    let mut assembled = sections.join("\n\n");
    if secret_guard_enabled && !assembled.is_empty() {
        assembled = SecurityGuard::mask_secrets(&assembled);
    }
    (assembled, had_images)
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> (&str, bool) {
    if s.len() <= max_bytes {
        return (s, false);
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    (&s[..end], true)
}

fn titlebar_web_open_btn(
    ui: &mut egui::Ui,
    label: &str,
    tooltip: &str,
    icon_only: bool,
    p: Palette,
) -> egui::Response {
    let h = 26.0;
    let font = FontId::proportional(FONT_META);
    let w = if icon_only {
        28.0
    } else {
        let painter = ui.painter();
        let g = painter.layout_no_wrap(label.to_string(), font.clone(), p.accent_text);
        8.0 + 13.0 + 5.0 + g.size().x + 9.0
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let bg = if resp.is_pointer_button_down_on() {
        p.bg_surface_active
    } else if resp.hovered() {
        p.bg_surface_elevated
    } else {
        p.accent_tint
    };
    let fg = if resp.hovered() {
        p.text_primary
    } else {
        p.accent_text
    };
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    if icon_only {
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(13.0));
        icons::paint_icon(painter, icon_rect, Icon::Handoff, fg);
    } else {
        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 8.0, rect.center().y - 6.5),
            Vec2::splat(13.0),
        );
        icons::paint_icon(painter, icon_rect, Icon::Handoff, fg);
        let g = painter.layout_no_wrap(label.to_string(), font, fg);
        painter.galley(
            Pos2::new(icon_rect.right() + 5.0, rect.center().y - g.size().y * 0.5),
            g,
            fg,
        );
    }
    resp.on_hover_text(tooltip)
}

fn mode_switch_pill(
    ui: &mut egui::Ui,
    web_lbl: &str,
    direct_lbl: &str,
    current: AppMode,
    p: Palette,
) -> Option<AppMode> {
    let mut picked = None;
    let font = FontId::proportional(FONT_META);
    Frame::none()
        .fill(p.bg_surface_elevated)
        .rounding(Rounding::same(RADIUS_BTN))
        .inner_margin(Margin::same(2.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (mode, lbl, dot) in [
                    (AppMode::GeminiWeb, web_lbl, Some(p.green)),
                    (AppMode::Direct, direct_lbl, None),
                ] {
                    let active = current == mode;
                    let fg = if active {
                        p.accent_text
                    } else {
                        p.text_secondary
                    };
                    let g = ui
                        .painter()
                        .layout_no_wrap(lbl.to_string(), font.clone(), fg);
                    let dot_w = if dot.is_some() && active { 10.0 } else { 0.0 };
                    let w = 8.0 + dot_w + g.size().x + 8.0;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let bg = if active {
                        p.accent_tint
                    } else if resp.hovered() {
                        p.bg_surface_active
                    } else {
                        Color32::TRANSPARENT
                    };
                    let painter = ui.painter();
                    if bg != Color32::TRANSPARENT {
                        painter.rect_filled(rect, Rounding::same(RADIUS_BTN - 1.0), bg);
                    }
                    let mut text_x = rect.left() + 8.0;
                    if let (Some(col), true) = (dot, active) {
                        painter.circle_filled(
                            Pos2::new(rect.left() + 10.0, rect.center().y),
                            3.0,
                            col,
                        );
                        text_x += 10.0;
                    }
                    let draw_fg = if active {
                        p.accent_text
                    } else if resp.hovered() {
                        p.text_primary
                    } else {
                        p.text_secondary
                    };
                    let g2 = painter.layout_no_wrap(lbl.to_string(), font.clone(), draw_fg);
                    painter.galley(
                        Pos2::new(text_x, rect.center().y - g2.size().y * 0.5),
                        g2,
                        draw_fg,
                    );
                    if resp.clicked() && !active {
                        picked = Some(mode);
                    }
                }
            });
        });
    picked
}

fn resolve_initial_backend_and_model(
    saved: &AppSettings,
    gemini_cli_ok: bool,
    agy_cli_ok: bool,
    has_gemini_api_key: bool,
) -> (BackendKind, String) {
    let gemini_usable = gemini_cli_ok || has_gemini_api_key;
    if let Some(bk) = saved.backend_kind {
        let effective = match bk {
            BackendKind::AntigravityCli if !agy_cli_ok && gemini_usable => BackendKind::GeminiCli,
            BackendKind::GeminiCli if !gemini_usable && agy_cli_ok => BackendKind::AntigravityCli,
            other => other,
        };
        let model = match effective {
            BackendKind::GeminiCli => {
                if saved.model_id.starts_with("gemini-") {
                    saved.model_id.clone()
                } else {
                    "gemini-2.5-pro".to_string()
                }
            }
            BackendKind::AntigravityCli => "agy-default".to_string(),
            BackendKind::LocalOpenAi => "local".to_string(),
        };
        return (effective, model);
    }
    if gemini_usable {
        (BackendKind::GeminiCli, "gemini-2.5-pro".to_string())
    } else if agy_cli_ok {
        (BackendKind::AntigravityCli, "agy-default".to_string())
    } else {
        (BackendKind::GeminiCli, "gemini-2.5-pro".to_string())
    }
}

fn format_shortcut_text(raw: &str) -> String {
    if cfg!(target_os = "macos") {
        raw.replace("Ctrl+", "Cmd+")
    } else {
        raw.to_string()
    }
}

fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return user_home_dir().unwrap_or_else(|| PathBuf::from(trimmed));
    }
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Some(home) = user_home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

fn is_unsafe_workspace_dir(path: &Path) -> bool {
    // Reject filesystem root or drive root (e.g. `/` or `C:\`)
    if path.parent().is_none() {
        return true;
    }
    if let Some(home) = user_home_dir() {
        if same_path_entry(path, &home) {
            return true;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            if same_path_entry(path, exe_dir) {
                return true;
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        let norm = path
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase();
        for env_key in ["WINDIR", "SystemRoot", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(val) = std::env::var_os(env_key) {
                let env_norm = PathBuf::from(val)
                    .to_string_lossy()
                    .replace('/', "\\")
                    .trim_end_matches('\\')
                    .to_ascii_lowercase();
                if !env_norm.is_empty()
                    && (norm == env_norm || norm.starts_with(&format!("{env_norm}\\")))
                {
                    return true;
                }
            }
        }
        if norm.ends_with("\\system32") || norm.ends_with("\\syswow64") {
            return true;
        }
    }
    false
}

fn is_custom_local_url(url: &str) -> bool {
    let clean = url.trim().trim_end_matches('/');
    !clean.is_empty()
        && !clean.eq_ignore_ascii_case(OpenAiCompatConfig::default().base_url.trim_end_matches('/'))
}

fn ensure_cli_auth_dir() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
    let dir = base.join("gemini-dock").join("cli-auth");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn node_install_command() -> &'static str {
    if cfg!(target_os = "windows") {
        "winget install OpenJS.NodeJS.LTS"
    } else if cfg!(target_os = "macos") {
        "brew install node"
    } else {
        "sudo apt install nodejs npm"
    }
}

fn redact_secret_chips(chips: &mut [AttachmentChip]) {
    for chip in chips {
        if let Some(ref mut inline) = chip.inline_text {
            *inline = SecurityGuard::mask_secrets(inline);
        } else if let Some(ref path) = chip.path {
            if !chip.is_temp_clipboard
                && std::fs::metadata(path).is_ok_and(|m| m.len() <= 128 * 1024)
            {
                if let Ok(bytes) = std::fs::read(path) {
                    if !bytes.iter().take(1024).any(|&b| b == 0) {
                        if let Ok(txt) = std::str::from_utf8(&bytes) {
                            if !SecurityGuard::scan_secrets(txt).is_empty() {
                                let masked = SecurityGuard::mask_secrets(txt);
                                chip.inline_text =
                                    Some(format!("[Attached (masked): {}]\n{masked}", chip.label));
                                chip.path = None;
                            }
                        }
                    }
                }
            }
        }
    }
}

fn collect_git_diff(root: &Path, max_chars: usize) -> String {
    let mut cmd = Command::new("git");
    cmd.args(["diff"]).current_dir(root);
    apply_no_window_std(&mut cmd);
    cmd.output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .chars()
                .take(max_chars)
                .collect::<String>()
        })
        .unwrap_or_default()
}

fn build_error_snap_bundle(root: &Path, clip_text: Option<&str>) -> String {
    let mut bundle = String::new();
    if let Some(txt) = clip_text {
        bundle.push_str("### Clipboard Error Log\n");
        bundle.push_str(&txt.chars().take(2500).collect::<String>());
        bundle.push_str("\n\n");
    }
    let mut git_cmd = Command::new("git");
    git_cmd.args(["diff", "--stat"]).current_dir(root);
    apply_no_window_std(&mut git_cmd);
    if let Ok(out) = git_cmd.output() {
        let diff_txt = String::from_utf8_lossy(&out.stdout);
        if !diff_txt.trim().is_empty() {
            bundle.push_str("### git diff --stat\n");
            bundle.push_str(&diff_txt);
        }
    }
    bundle
}

fn format_handoff_block(
    workspace_name: &str,
    user_prompt: &str,
    assistant_reply: &str,
    last_diff: Option<&DiffPreview>,
) -> String {
    let mut out = String::new();
    out.push_str("## Context from gemini-dock\n");
    out.push_str(&format!("- **Workspace**: `{workspace_name}`\n\n"));
    if !user_prompt.trim().is_empty() {
        out.push_str("### Request\n");
        out.push_str(user_prompt.trim());
        out.push_str("\n\n");
    }
    out.push_str("### Analysis / Output\n");
    out.push_str(assistant_reply.trim());
    out.push('\n');
    if let Some(diff) = last_diff {
        out.push_str(&format!(
            "\n### Diff (`{}` — {})\n```diff\n{}\n```\n",
            diff.path,
            diff.reason,
            diff.unified_diff.trim()
        ));
    }
    out
}

fn worker_status_label(status: WorkerStatus, s: &Strings) -> &'static str {
    match status {
        WorkerStatus::Idle => s.worker_status_idle,
        WorkerStatus::Running => s.worker_status_running,
        WorkerStatus::WaitingApproval => s.worker_status_waiting,
        WorkerStatus::Done => s.worker_status_done,
        WorkerStatus::Cancelled => s.worker_status_cancelled,
        WorkerStatus::Error => s.worker_status_error,
    }
}

fn probe_cli_version(bin: &Path) -> (bool, String) {
    let mut cmd = Command::new(bin);
    cmd.arg("--version").env("GEMINI_CLI_NO_RELAUNCH", "true");
    let node_dir = find_node_bin_dir();
    prepend_path_dirs(&mut cmd, bin.parent(), node_dir.as_deref());
    apply_no_window_std(&mut cmd);
    match cmd.output() {
        Ok(out) if out.status.success() => {
            let txt = String::from_utf8_lossy(&out.stdout);
            let first = txt.lines().next().unwrap_or("OK").trim();
            let detail = if first.is_empty() { "OK" } else { first };
            (true, detail.chars().take(40).collect())
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr);
            let first = err.lines().next().unwrap_or("non-zero exit").trim();
            (false, first.chars().take(48).collect())
        }
        Err(e) => (false, e.to_string()),
    }
}

fn parse_host_port_for_probe(base_url: &str) -> Result<(String, String, bool), String> {
    let trimmed = base_url.trim();
    if trimmed.is_empty() || trimmed.contains(['\r', '\n']) {
        return Err(trimmed.to_string());
    }
    let is_https = trimmed.starts_with("https://");
    let without_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .unwrap_or(trimmed);
    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim();
    if authority.is_empty() {
        return Err(trimmed.to_string());
    }
    let default_port = if is_https { 443 } else { 80 };
    let addr = if let Some(rest) = authority.strip_prefix('[') {
        // IPv6 literal: `[::1]` or `[::1]:11434`
        let Some((host, after_bracket)) = rest.split_once(']') else {
            return Err(authority.to_string());
        };
        if let Some(port_str) = after_bracket.strip_prefix(':') {
            if port_str.is_empty() || !port_str.chars().all(|c| c.is_ascii_digit()) {
                return Err(authority.to_string());
            }
            format!("[{host}]:{port_str}")
        } else if after_bracket.is_empty() {
            format!("[{host}]:{default_port}")
        } else {
            return Err(authority.to_string());
        }
    } else if authority.contains(':') {
        authority.to_string()
    } else {
        format!("{authority}:{default_port}")
    };
    Ok((authority.to_string(), addr, is_https))
}

/// Resolves the `/models` probe URL for an OpenAI-compatible base URL using the same boundary
/// rules as [`dock_backend::resolve_chat_completions_endpoint`].
fn resolve_models_endpoint(base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    if let Some(stripped) = base.strip_suffix("/chat/completions") {
        format!("{stripped}/models")
    } else if base.ends_with("/v1") || base.ends_with("/openai") {
        format!("{base}/models")
    } else {
        format!("{base}/v1/models")
    }
}

/// Extracts the request path (`/v1/models`) from a resolved HTTP(S) endpoint URL.
fn endpoint_path(url: &str) -> &str {
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    without_scheme
        .find('/')
        .map(|idx| &without_scheme[idx..])
        .filter(|p| !p.is_empty())
        .unwrap_or("/")
}

fn probe_local_openai(base_url: &str, api_key: Option<&str>, s: &Strings) -> (bool, String) {
    let Ok((host_header, addr, is_https)) = parse_host_port_for_probe(base_url) else {
        return (
            false,
            format!("{}: {}", s.local_probe_invalid_host, base_url.trim()),
        );
    };
    let probe_path = endpoint_path(&resolve_models_endpoint(base_url)).to_string();
    let Ok(mut addrs) = std::net::ToSocketAddrs::to_socket_addrs(addr.as_str()) else {
        return (
            false,
            format!("{}: {host_header}", s.local_probe_invalid_host),
        );
    };
    let Some(sock) = addrs.next() else {
        return (
            false,
            format!("{}: {host_header}", s.local_probe_no_resolve),
        );
    };
    match std::net::TcpStream::connect_timeout(&sock, Duration::from_secs(2)) {
        Ok(mut stream) => {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
            if is_https {
                return (true, format!("{} ({host_header})", s.local_probe_reachable));
            }
            let auth_hdr = api_key
                .map(str::trim)
                .filter(|k| !k.is_empty() && !k.contains(['\r', '\n']))
                .map(|k| format!("Authorization: Bearer {k}\r\n"))
                .unwrap_or_default();
            let req = format!(
                "GET {probe_path} HTTP/1.1\r\nHost: {host_header}\r\n{auth_hdr}Connection: close\r\n\r\n"
            );
            if stream.write_all(req.as_bytes()).is_err() {
                return (false, format!("{host_header}: write failed"));
            }
            let mut resp_buf = [0u8; 512];
            match stream.read(&mut resp_buf) {
                Ok(n) if n > 0 => {
                    let head = String::from_utf8_lossy(&resp_buf[..n]);
                    let status_line = head.lines().next().unwrap_or("").trim();
                    let status_code = status_line
                        .split_whitespace()
                        .nth(1)
                        .and_then(|c| c.parse::<u16>().ok());
                    match status_code {
                        Some(code) if (200..300).contains(&code) => {
                            (true, format!("{} ({host_header})", s.local_probe_reachable))
                        }
                        // Some OpenAI-compatible servers do not implement GET /models even
                        // though POST /chat/completions works: the server itself is reachable.
                        Some(404) | Some(405) => {
                            (true, format!("{} ({host_header})", s.local_probe_reachable))
                        }
                        Some(401) | Some(403) => (
                            false,
                            format!("{} ({host_header})", s.local_probe_auth_required),
                        ),
                        Some(code) => (false, format!("{host_header}: HTTP {code}")),
                        None => (false, format!("{host_header}: non-HTTP response")),
                    }
                }
                _ => (false, format!("{host_header}: no HTTP response")),
            }
        }
        Err(e) => (false, format!("{host_header}: {e}")),
    }
}

fn make_demo_thumbnail(ctx: &egui::Context) -> TextureHandle {
    let w = 44usize;
    let h = 34usize;
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let col = if y < 6 {
                Color32::from_rgb(24, 30, 42)
            } else if x > 28 && y > 8 && y < 28 {
                Color32::from_rgb(76, 130, 247)
            } else if (x > 6 && x < 24) && (y == 13 || y == 19 || y == 24) {
                Color32::from_rgb(130, 146, 174)
            } else {
                Color32::from_rgb(16, 19, 27)
            };
            pixels.push(col);
        }
    }
    let img = ColorImage {
        size: [w, h],
        pixels,
    };
    ctx.load_texture("demo_thumb", img, egui::TextureOptions::LINEAR)
}

fn same_path_entry(a: &Path, b: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        let norm = |p: &Path| {
            let s = p.to_string_lossy().replace('/', "\\");
            let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
            s.trim_end_matches('\\').to_ascii_lowercase()
        };
        norm(a) == norm(b)
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let (Ok(ca), Ok(cb)) = (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
            return ca == cb;
        }
        let norm = |p: &Path| {
            let s = p.to_string_lossy();
            let trimmed = s.trim_end_matches('/');
            if trimmed.is_empty() && !s.is_empty() {
                "/".to_string()
            } else {
                trimmed.to_string()
            }
        };
        norm(a) == norm(b)
    }
}

fn write_private_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(data)
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, data)
    }
}

fn prepend_path_dirs(cmd: &mut Command, dir1: Option<&Path>, dir2: Option<&Path>) {
    let mut paths: Vec<PathBuf> = Vec::new();
    for d in [dir1, dir2].into_iter().flatten() {
        if !paths.iter().any(|p| same_path_entry(p, d)) {
            paths.push(d.to_path_buf());
        }
    }
    if paths.is_empty() {
        return;
    }
    if let Some(existing) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        cmd.env("PATH", joined);
    }
}

#[cfg(not(target_os = "windows"))]
fn parse_semver_tuple(name: &str) -> (u32, u32, u32) {
    let s = name.trim().trim_start_matches(['v', 'V']);
    let mut parts = s.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

#[cfg(not(target_os = "windows"))]
fn find_unix_npm_binary() -> Option<PathBuf> {
    if let Ok(found) = which::which("npm") {
        if found.is_file() {
            return Some(found);
        }
    }
    let home = user_home_dir();
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(nvm_bin) = std::env::var_os("NVM_BIN") {
        candidates.push(PathBuf::from(nvm_bin).join("npm"));
    }
    if let Some(ref h) = home {
        let nvm_versions = std::env::var_os("NVM_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| h.join(".nvm"))
            .join("versions")
            .join("node");
        if let Ok(entries) = std::fs::read_dir(&nvm_versions) {
            let mut dirs: Vec<(String, PathBuf)> = entries
                .filter_map(Result::ok)
                .filter_map(|e| {
                    let fname = e.file_name().to_string_lossy().into_owned();
                    let npm = e.path().join("bin").join("npm");
                    npm.is_file().then_some((fname, npm))
                })
                .collect();
            dirs.sort_by_key(|(name, _)| parse_semver_tuple(name));
            if let Some((_, newest)) = dirs.pop() {
                candidates.push(newest);
            }
        }
        candidates.push(
            h.join(".local")
                .join("share")
                .join("fnm")
                .join("aliases")
                .join("default")
                .join("bin")
                .join("npm"),
        );
        candidates.push(h.join(".volta").join("bin").join("npm"));
        candidates.push(h.join(".asdf").join("shims").join("npm"));
        candidates.push(
            h.join(".local")
                .join("share")
                .join("mise")
                .join("shims")
                .join("npm"),
        );
        candidates.push(h.join(".local").join("bin").join("npm"));
    }
    candidates.push(PathBuf::from("/opt/homebrew/bin/npm"));
    candidates.push(PathBuf::from("/home/linuxbrew/.linuxbrew/bin/npm"));
    candidates.push(PathBuf::from("/usr/local/bin/npm"));
    candidates.push(PathBuf::from("/usr/bin/npm"));
    candidates.into_iter().find(|p| p.is_file())
}

fn hidden_npm_command(args: &[&str]) -> Command {
    #[cfg(target_os = "windows")]
    {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(found) = which::which("npm") {
            if found.is_file() {
                candidates.push(found);
            }
        }
        if let Some(node_dir) = find_node_bin_dir() {
            candidates.push(node_dir.join("npm.cmd"));
            candidates.push(node_dir.join("npm.exe"));
        }
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            candidates.push(PathBuf::from(pf).join("nodejs").join("npm.cmd"));
        }
        if let Some(nvm) = std::env::var_os("NVM_SYMLINK") {
            candidates.push(PathBuf::from(nvm).join("npm.cmd"));
        }
        if let Some(volta) = std::env::var_os("VOLTA_HOME") {
            let volta_bin = PathBuf::from(volta).join("bin");
            candidates.push(volta_bin.join("npm.exe"));
            candidates.push(volta_bin.join("npm.cmd"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let l = PathBuf::from(local);
            candidates.push(l.join("Volta").join("bin").join("npm.exe"));
            candidates.push(l.join("Programs").join("nodejs").join("npm.cmd"));
        }
        if let Some(home) = user_home_dir() {
            candidates.push(home.join("scoop").join("shims").join("npm.cmd"));
            candidates.push(home.join(".volta").join("bin").join("npm.exe"));
        }
        let node_dir = find_node_bin_dir();
        let mut cmd = if let Some(found) = candidates.into_iter().find(|p| p.is_file()) {
            let mut c = Command::new(&found);
            prepend_path_dirs(&mut c, found.parent(), node_dir.as_deref());
            c
        } else {
            let mut fallback = Command::new("cmd");
            fallback.arg("/C").arg("npm");
            prepend_path_dirs(&mut fallback, node_dir.as_deref(), None);
            fallback
        };
        cmd.args(args);
        apply_no_window_std(&mut cmd);
        cmd
    }
    #[cfg(not(target_os = "windows"))]
    {
        let node_dir = find_node_bin_dir();
        let mut cmd = if let Some(found) = find_unix_npm_binary() {
            let mut c = Command::new(&found);
            prepend_path_dirs(&mut c, found.parent(), node_dir.as_deref());
            c
        } else {
            let mut c = Command::new("npm");
            prepend_path_dirs(&mut c, node_dir.as_deref(), None);
            c
        };
        cmd.args(args);
        apply_no_window_std(&mut cmd);
        cmd
    }
}

fn build_gemini_install_command() -> Command {
    #[cfg(not(target_os = "windows"))]
    {
        let mut prefix_cmd = hidden_npm_command(&["prefix", "-g"]);
        let global_writable = prefix_cmd
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                let p = PathBuf::from(String::from_utf8_lossy(&o.stdout).trim());
                let probe = p.join(".gemini_dock_write_probe");
                std::fs::write(&probe, b"").ok().map(|_| {
                    let _ = std::fs::remove_file(&probe);
                    true
                })
            })
            .unwrap_or(false);
        if !global_writable {
            if let Some(home) = user_home_dir() {
                let local_prefix = home.join(".local");
                let _ = std::fs::create_dir_all(local_prefix.join("bin"));
                let prefix_str = local_prefix.to_string_lossy().into_owned();
                return hidden_npm_command(&[
                    "install",
                    "-g",
                    "--prefix",
                    &prefix_str,
                    "@google/gemini-cli",
                ]);
            }
        }
    }
    hidden_npm_command(&["install", "-g", "@google/gemini-cli"])
}

#[cfg(all(unix, not(target_os = "macos")))]
fn linux_terminal_exec_flags(term_prog: &str) -> Vec<&'static str> {
    let base = Path::new(term_prog)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(term_prog);
    match base {
        "ptyxis" | "kgx" | "gnome-terminal" | "kitty" | "foot" => vec!["--"],
        "wezterm" => vec!["start", "--"],
        "xfce4-terminal" => vec!["-x"],
        _ => vec!["-e"],
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn launch_unix_terminal_for_binary(
    bin_path: &Path,
    auth_dir: &Path,
    node_dir: Option<&Path>,
    header_line: &str,
) -> bool {
    let bin_str = bin_path.display().to_string();
    let mut extra_paths = Vec::new();
    if let Some(p) = bin_path.parent() {
        extra_paths.push(p.display().to_string());
    }
    if let Some(nd) = node_dir {
        extra_paths.push(nd.display().to_string());
    }
    let path_export = extra_paths.join(":");
    let script = concat!(
        "export PATH=\"$2:$PATH\"; ",
        "export GEMINI_CLI_TRUST_WORKSPACE=true GEMINI_CLI_NO_RELAUNCH=true; ",
        "printf '\\n%s\\n\\n' \"$3\"; ",
        "\"$1\"; ",
        "printf '\\nPress Enter to close...'; read -r _"
    );
    let mut terms: Vec<(String, Vec<&str>)> = Vec::new();
    if let Ok(t) = std::env::var("TERMINAL") {
        let trimmed = t.trim();
        if !trimmed.is_empty() {
            if let Some(prog) = trimmed.split_whitespace().next() {
                let flags = linux_terminal_exec_flags(prog);
                terms.push((prog.to_string(), flags));
            }
        }
    }
    for (prog, flags) in [
        ("x-terminal-emulator", vec!["-e"]),
        ("ptyxis", vec!["--"]),
        ("kgx", vec!["--"]),
        ("gnome-terminal", vec!["--"]),
        ("konsole", vec!["-e"]),
        ("xfce4-terminal", vec!["-x"]),
        ("kitty", vec!["--"]),
        ("alacritty", vec!["-e"]),
        ("wezterm", vec!["start", "--"]),
        ("foot", vec!["--"]),
        ("ghostty", vec!["-e"]),
        ("xterm", vec!["-e"]),
    ] {
        terms.push((prog.to_string(), flags));
    }
    for (prog, flags) in terms {
        let mut cmd = Command::new(&prog);
        cmd.current_dir(auth_dir)
            .env("GEMINI_CLI_TRUST_WORKSPACE", "true")
            .env("GEMINI_CLI_NO_RELAUNCH", "true");
        prepend_path_dirs(&mut cmd, bin_path.parent(), node_dir);
        cmd.args(&flags).args([
            "sh",
            "-c",
            script,
            "gemini-dock",
            &bin_str,
            &path_export,
            header_line,
        ]);
        if let Ok(mut child) = cmd.spawn() {
            // Brief check so immediate flag errors (e.g. broken $TERMINAL) fall through cleanly.
            std::thread::sleep(Duration::from_millis(80));
            match child.try_wait() {
                Ok(Some(st)) if !st.success() => continue,
                _ => return true,
            }
        }
    }
    false
}

fn centered_row<R>(
    ui: &mut egui::Ui,
    min_h: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), min_h),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_height(min_h);
            add_contents(ui)
        },
    )
    .inner
}

fn settings_split_row(
    ui: &mut egui::Ui,
    title: &str,
    desc: &str,
    p: Palette,
    right_widget: impl FnOnce(&mut egui::Ui),
) {
    let avail = ui.available_width();
    if avail < 360.0 {
        ui.add(
            egui::Label::new(
                RichText::new(title)
                    .size(FONT_CONTROL)
                    .strong()
                    .color(p.text_primary),
            )
            .wrap(),
        );
        if !desc.is_empty() {
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(RichText::new(desc).size(FONT_META).color(p.text_muted)).wrap(),
            );
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| right_widget(ui));
        return;
    }

    // Dynamic height left-to-right split row with explicit left column & right-aligned control.
    let right_min_w = 228.0_f32.min(avail * 0.48);
    let left_w = (avail - right_min_w - SPACE_CARD_GAP).max(140.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_CARD_GAP;
        ui.allocate_ui_with_layout(Vec2::new(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(left_w);
            ui.spacing_mut().item_spacing.y = 2.0;
            let title_rt = RichText::new(title)
                .size(FONT_CONTROL)
                .strong()
                .color(p.text_primary);
            ui.add(egui::Label::new(title_rt).wrap());
            if !desc.is_empty() {
                let desc_rt = RichText::new(desc).size(FONT_META).color(p.text_muted);
                ui.add(egui::Label::new(desc_rt).wrap());
            }
        });
        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
            right_widget(ui);
        });
    });
}

fn settings_toggle_row(
    ui: &mut egui::Ui,
    title: &str,
    desc: Option<&str>,
    value: &mut bool,
    p: Palette,
) {
    const TOGGLE_W: f32 = 36.0;
    let avail = ui.available_width();
    let left_w = (avail - TOGGLE_W - SPACE_CARD_GAP).max(120.0);
    // Dynamic height toggle row so wrapped labels in ES/EN/JA/ZH/KO never collide with dividers.
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_CARD_GAP;
        ui.allocate_ui_with_layout(Vec2::new(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(left_w);
            ui.spacing_mut().item_spacing.y = 2.0;
            let title_rt = RichText::new(title)
                .size(FONT_CONTROL)
                .strong()
                .color(p.text_primary);
            ui.add(egui::Label::new(title_rt).wrap());
            if let Some(sub) = desc {
                let sub_rt = RichText::new(sub).size(FONT_META).color(p.text_secondary);
                ui.add(egui::Label::new(sub_rt).wrap());
            }
        });
        ui.allocate_ui_with_layout(
            Vec2::new(TOGGLE_W, 24.0),
            Layout::top_down(Align::Max),
            |ui| {
                ui.add_space(2.0);
                theme::toggle_switch(ui, value, &p);
            },
        );
    });
}

fn settings_row_divider(ui: &mut egui::Ui, p: Palette) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.center().y),
            Pos2::new(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0_f32, p.border_subtle),
    );
}

fn settings_backend_frame(p: &Palette, active: bool) -> Frame {
    let frame = theme::settings_group_frame(p);
    if active {
        frame.stroke(Stroke::new(1.0_f32, p.accent))
    } else {
        frame
    }
}

fn settings_nav_item(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    active: bool,
    dot: Option<Color32>,
    p: Palette,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, CONTROL_HEIGHT), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let bg = if active {
        p.accent_tint
    } else if resp.is_pointer_button_down_on() {
        p.bg_surface_active
    } else if resp.hovered() {
        p.bg_surface_elevated
    } else {
        Color32::TRANSPARENT
    };
    let fg = if active {
        p.accent_text
    } else if resp.hovered() {
        p.text_primary
    } else {
        p.text_secondary
    };
    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    }
    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.center().y - 7.5),
        Vec2::splat(15.0),
    );
    icons::paint_icon(ui.painter(), icon_rect, icon, fg);
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), FontId::proportional(FONT_CONTROL), fg);
    let right_pad = if dot.is_some() { 22.0 } else { 8.0 };
    let text_x = icon_rect.right() + 9.0;
    let text_clip = Rect::from_min_max(
        Pos2::new(text_x, rect.top()),
        Pos2::new((rect.right() - right_pad).max(text_x), rect.bottom()),
    );
    ui.painter().with_clip_rect(text_clip).galley(
        Pos2::new(text_x, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if let Some(dot_col) = dot {
        ui.painter().circle_filled(
            Pos2::new(rect.right() - 10.0, rect.center().y),
            3.0,
            dot_col,
        );
    }
    resp
}

fn skill_pin_key(sk: &SkillEntry) -> String {
    if !sk.source_path.as_os_str().is_empty() {
        sk.source_path.to_string_lossy().into_owned()
    } else {
        sk.name.clone()
    }
}

fn extract_leading_workflows(input: &str) -> (Vec<WorkflowKind>, &str) {
    let mut found = Vec::new();
    let mut rest = input.trim_start();
    loop {
        let token = rest.split_whitespace().next().unwrap_or("");
        let Some(wf) = WorkflowKind::from_cmd(token) else {
            break;
        };
        if !found.contains(&wf) {
            found.push(wf);
        }
        rest = rest[token.len()..].trim_start();
    }
    (found, rest.trim())
}

fn merge_workflows(active: &[WorkflowKind], inline: &[WorkflowKind]) -> Vec<WorkflowKind> {
    let mut out = Vec::with_capacity(active.len() + inline.len());
    for &wf in active.iter().chain(inline.iter()) {
        if !out.contains(&wf) {
            out.push(wf);
        }
    }
    out
}

fn compose_workflow_prompt(workflows: &[WorkflowKind], user_task: &str) -> String {
    let directives: Vec<WorkflowKind> = workflows
        .iter()
        .copied()
        .filter(|w| *w != WorkflowKind::Swarm)
        .collect();
    if directives.is_empty() {
        return user_task.to_string();
    }
    let names: Vec<&str> = directives.iter().map(|w| w.cmd()).collect();
    let mut out = format!("[Active Workflows: {}]\n", names.join(" + "));
    for wf in directives {
        out.push_str(&format!("- {}: {}\n", wf.cmd(), wf.directive()));
    }
    let task = user_task.trim();
    if !task.is_empty() {
        out.push_str("\nTask:\n");
        out.push_str(task);
    }
    out
}

fn group_sessions_by_workspace(
    sessions: &[SessionRecord],
    current_workspace: &Path,
    fallback_group: &str,
) -> Vec<(String, Vec<SessionRecord>)> {
    let current_name = current_workspace
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty());

    let mut groups: Vec<(String, bool, Vec<SessionRecord>)> = Vec::new();
    for rec in sessions {
        let raw_ws = rec.workspace_name();
        let label = if raw_ws.is_empty() {
            fallback_group.to_string()
        } else {
            raw_ws.to_string()
        };
        let rec_is_current = (!rec.workspace_root.is_empty()
            && same_path_entry(Path::new(&rec.workspace_root), current_workspace))
            || current_name.is_some_and(|cn| cn.eq_ignore_ascii_case(&label));

        if let Some(existing) = groups
            .iter_mut()
            .find(|(g, _, _)| g.eq_ignore_ascii_case(&label))
        {
            if rec_is_current {
                existing.1 = true;
            }
            existing.2.push(rec.clone());
        } else {
            groups.push((label, rec_is_current, vec![rec.clone()]));
        }
    }

    if let Some(pos) = groups.iter().position(|(_, is_cur, _)| *is_cur) {
        if pos > 0 {
            let cur = groups.remove(pos);
            groups.insert(0, cur);
        }
    }

    groups.into_iter().map(|(g, _, list)| (g, list)).collect()
}

fn draw_install_status_inline(
    ui: &mut egui::Ui,
    state: &InstallState,
    s: &Strings,
    p: Palette,
    copy_node_cmd: &mut bool,
) {
    match state {
        InstallState::Idle => (),
        InstallState::Installing => {
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new(s.login_installing)
                        .size(FONT_META)
                        .color(p.accent_soft),
                )
                .wrap(),
            );
        }
        InstallState::Installed => {
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new(s.login_installed_ok)
                        .size(FONT_META)
                        .color(p.green),
                )
                .wrap(),
            );
        }
        InstallState::NodeRequired => {
            ui.add_space(6.0);
            Frame::none()
                .fill(p.amber_tint)
                .rounding(Rounding::same(RADIUS_BTN))
                .inner_margin(Margin::symmetric(10.0, 8.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            RichText::new(s.login_node_required)
                                .size(FONT_META)
                                .strong()
                                .color(p.amber),
                        )
                        .wrap(),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                        ui.hyperlink_to(
                            RichText::new(s.node_download_link)
                                .size(FONT_META)
                                .color(p.accent_text),
                            "https://nodejs.org",
                        );
                        let cmd = node_install_command();
                        ui.label(
                            RichText::new(cmd)
                                .monospace()
                                .size(FONT_META)
                                .color(p.text_primary),
                        );
                        if theme::ghost_button(ui, s.copy_btn, &p).clicked() {
                            *copy_node_cmd = true;
                        }
                    });
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(s.node_install_hint_api)
                                .size(FONT_META)
                                .color(p.text_secondary),
                        )
                        .wrap(),
                    );
                });
        }
        InstallState::Failed(err) => {
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new(format!("{} · {err}", s.login_failed))
                        .size(FONT_META)
                        .color(p.red),
                )
                .wrap(),
            );
        }
    }
}

fn paint_inline_icon(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    icons::paint_icon(ui.painter(), rect, icon, color);
}

fn paint_status_dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.0, color);
}

fn collapsible_toggle_btn(
    ui: &mut egui::Ui,
    label: &str,
    expanded: bool,
    p: Palette,
) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(FONT_CONTROL),
        p.text_secondary,
    );
    let w = (42.0 + galley.size().x).min(ui.available_width().max(120.0));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, CONTROL_HEIGHT), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let bg = if resp.is_pointer_button_down_on() {
        p.bg_surface_active
    } else if resp.hovered() {
        p.bg_surface_elevated
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    }
    let fg = if resp.hovered() {
        p.text_primary
    } else {
        p.text_secondary
    };
    let cx = rect.left() + 14.0;
    let cy = rect.center().y;
    let stroke = Stroke::new(1.5_f32, fg);
    let pts = if expanded {
        vec![
            Pos2::new(cx - 3.5, cy - 1.5),
            Pos2::new(cx, cy + 2.0),
            Pos2::new(cx + 3.5, cy - 1.5),
        ]
    } else {
        vec![
            Pos2::new(cx - 1.5, cy - 3.5),
            Pos2::new(cx + 2.0, cy),
            Pos2::new(cx - 1.5, cy + 3.5),
        ]
    };
    ui.painter().add(egui::Shape::line(pts, stroke));
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), FontId::proportional(FONT_CONTROL), fg);
    ui.painter()
        .galley(Pos2::new(rect.left() + 26.0, cy - g.size().y * 0.5), g, fg);
    resp
}

/// Recessed tonal text input matching exact `CONTROL_HEIGHT` (32px) with crisp resting hairline.
fn tonal_text_edit(
    ui: &mut egui::Ui,
    id_salt: &str,
    text: &mut String,
    hint: &str,
    width: f32,
    password: bool,
    p: Palette,
) -> egui::Response {
    let id = ui.make_persistent_id(id_salt);
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    let stroke = if focused {
        Stroke::new(1.0_f32, p.border_focus)
    } else {
        Stroke::new(1.0_f32, p.border_default)
    };
    let fill = if p.is_dark() {
        p.bg_canvas
    } else {
        Color32::from_rgb(0xF4, 0xF6, 0xFA)
    };
    let outer_w = if width.is_finite() {
        width.max(80.0)
    } else {
        ui.available_width().max(80.0)
    };
    Frame::none()
        .fill(fill)
        .stroke(stroke)
        .rounding(Rounding::same(RADIUS_BTN))
        .inner_margin(Margin::symmetric(10.0, 0.0))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new((outer_w - 20.0).max(60.0), CONTROL_HEIGHT - 2.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(text)
                            .id(id)
                            .hint_text(RichText::new(hint).color(p.text_muted))
                            .font(FontId::proportional(FONT_CONTROL))
                            .frame(false)
                            .password(password)
                            .desired_width(f32::INFINITY),
                    )
                },
            )
            .inner
        })
        .inner
}

struct NavMeta<'a> {
    badge: Option<&'a str>,
    dot: Option<Color32>,
}

fn sidebar_nav_item(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    active: bool,
    collapsed: bool,
    p: Palette,
) -> egui::Response {
    sidebar_nav_item_meta(
        ui,
        icon,
        label,
        active,
        collapsed,
        NavMeta {
            badge: None,
            dot: None,
        },
        p,
    )
}

fn sidebar_nav_item_meta(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    active: bool,
    collapsed: bool,
    meta: NavMeta<'_>,
    p: Palette,
) -> egui::Response {
    if collapsed {
        let resp = icons::ghost_icon_button(ui, icon, 36.0, active, false, label);
        if let Some(dot) = meta.dot {
            let pos = Pos2::new(resp.rect.right() - 6.0, resp.rect.top() + 6.0);
            ui.painter().circle_filled(pos, 3.0, dot);
        }
        return resp;
    }

    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, CONTROL_HEIGHT), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let bg = if active {
        p.accent_tint
    } else if resp.is_pointer_button_down_on() {
        p.bg_surface_active
    } else if resp.hovered() {
        p.bg_surface_elevated
    } else {
        Color32::TRANSPARENT
    };
    let fg = if active {
        p.accent_text
    } else if resp.hovered() {
        p.text_primary
    } else {
        p.text_secondary
    };

    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    }

    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.center().y - 8.0),
        Vec2::splat(16.0),
    );
    icons::paint_icon(ui.painter(), icon_rect, icon, fg);

    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), FontId::proportional(FONT_CONTROL), fg);
    let right_pad = if meta.badge.is_some() {
        36.0
    } else if meta.dot.is_some() {
        22.0
    } else {
        8.0
    };
    let text_x = icon_rect.right() + 10.0;
    let text_clip = Rect::from_min_max(
        Pos2::new(text_x, rect.top()),
        Pos2::new((rect.right() - right_pad).max(text_x), rect.bottom()),
    );
    ui.painter().with_clip_rect(text_clip).galley(
        Pos2::new(text_x, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );

    if let Some(dot) = meta.dot {
        ui.painter()
            .circle_filled(Pos2::new(rect.right() - 12.0, rect.center().y), 3.0, dot);
    } else if let Some(badge) = meta.badge {
        let bg_gal = ui.painter().layout_no_wrap(
            badge.to_string(),
            FontId::proportional(FONT_META),
            p.text_muted,
        );
        let bw = (bg_gal.size().x + 10.0).max(20.0);
        let bh = 18.0;
        let br = Rect::from_min_size(
            Pos2::new(rect.right() - bw - 6.0, rect.center().y - bh * 0.5),
            Vec2::new(bw, bh),
        );
        ui.painter()
            .rect_filled(br, Rounding::same(RADIUS_BTN), p.bg_surface);
        ui.painter().galley(
            Pos2::new(
                br.center().x - bg_gal.size().x * 0.5,
                br.center().y - bg_gal.size().y * 0.5,
            ),
            bg_gal,
            p.text_muted,
        );
    }
    resp
}

fn render_user_message_content(ui: &mut egui::Ui, content: &str, p: Palette) {
    if let Some(rest) = content.strip_prefix('@') {
        if let Some((token, tail)) = rest.split_once(' ') {
            if !token.is_empty() && token.len() <= 96 {
                Frame::none()
                    .fill(p.bg_surface)
                    .rounding(Rounding::same(RADIUS_BTN))
                    .inner_margin(Margin::symmetric(7.0, 2.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("@{token}"))
                                .monospace()
                                .size(FONT_META)
                                .color(p.accent_soft),
                        );
                    });
                ui.add_space(5.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(tail.trim_start())
                            .size(FONT_CHAT)
                            .color(p.text_primary),
                    )
                    .selectable(true)
                    .wrap(),
                );
                return;
            }
        }
    }
    ui.add(
        egui::Label::new(RichText::new(content).size(FONT_CHAT).color(p.text_primary))
            .selectable(true)
            .wrap(),
    );
}

fn sidebar_session_row(
    ui: &mut egui::Ui,
    session_id: i64,
    title: &str,
    active: bool,
    delete_tooltip: &str,
    p: Palette,
) -> (bool, bool) {
    let w = ui.available_width();
    let h = 28.0_f32;
    let (base_id, rect) = ui.allocate_space(Vec2::new(w, h));
    let row_id = base_id.with(("session_row", session_id));
    let del_w = 22.0_f32;
    let del_rect = Rect::from_min_max(
        Pos2::new((rect.right() - del_w - 2.0).max(rect.left()), rect.top()),
        Pos2::new(rect.right() - 2.0, rect.bottom()),
    );
    let body_rect = Rect::from_min_max(rect.min, Pos2::new(del_rect.left(), rect.bottom()));

    let body_resp = ui.interact(body_rect, row_id.with("open"), Sense::click());
    let del_resp = ui.interact(del_rect, row_id.with("del"), Sense::click());
    let row_hovered = body_resp.hovered() || del_resp.hovered();

    if row_hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let bg = if active {
        p.accent_tint
    } else if body_resp.is_pointer_button_down_on() {
        p.bg_surface_active
    } else if row_hovered {
        p.bg_surface_elevated
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    }

    let fg = if active {
        p.accent_text
    } else if row_hovered {
        p.text_primary
    } else {
        p.text_secondary
    };
    let text_x = rect.left() + 10.0;
    let text_right = if row_hovered {
        del_rect.left() - 2.0
    } else {
        rect.right() - 8.0
    };
    let galley =
        ui.painter()
            .layout_no_wrap(title.to_string(), FontId::proportional(FONT_META), fg);
    let text_clip = Rect::from_min_max(
        Pos2::new(text_x, rect.top()),
        Pos2::new(text_right.max(text_x), rect.bottom()),
    );
    ui.painter().with_clip_rect(text_clip).galley(
        Pos2::new(text_x, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );

    if row_hovered {
        let icon_box = Rect::from_center_size(del_rect.center(), Vec2::splat(18.0));
        if del_resp.hovered() {
            ui.painter()
                .rect_filled(icon_box, Rounding::same(4.0), p.bg_surface_active);
        }
        let x_col = if del_resp.hovered() {
            p.red
        } else {
            p.text_muted
        };
        let x_rect = Rect::from_center_size(del_rect.center(), Vec2::splat(10.0));
        icons::paint_icon(ui.painter(), x_rect, Icon::Close, x_col);
    }

    let clicked_del = del_resp.on_hover_text(delete_tooltip).clicked();
    let clicked_open = body_resp.clicked() && !clicked_del;
    (clicked_open, clicked_del)
}

fn removable_context_chip(
    ui: &mut egui::Ui,
    label: &str,
    tooltip: &str,
    accented: bool,
    monospace: bool,
    p: Palette,
) -> (bool, bool) {
    let fg = if accented {
        p.accent_text
    } else {
        p.text_primary
    };
    let font_id = if monospace {
        FontId::monospace(FONT_META)
    } else {
        FontId::proportional(FONT_META)
    };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_id, fg);
    let close_w = 18.0_f32;
    let w = 8.0 + galley.size().x + 4.0 + close_w + 2.0;
    let h = 22.0_f32;
    let (base_id, rect) = ui.allocate_space(Vec2::new(w, h));
    let close_rect = Rect::from_min_max(
        Pos2::new((rect.right() - close_w).max(rect.left()), rect.top()),
        rect.max,
    );
    let body_rect = Rect::from_min_max(rect.min, Pos2::new(close_rect.left(), rect.bottom()));

    let body_resp = ui.interact(body_rect, base_id.with("body"), Sense::click());
    let close_resp = ui.interact(close_rect, base_id.with("x"), Sense::click());
    if body_resp.hovered() || close_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let bg = if accented {
        p.accent_tint
    } else if body_resp.hovered() || close_resp.hovered() {
        p.bg_surface_elevated
    } else {
        p.bg_surface
    };
    ui.painter()
        .rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    if accented {
        ui.painter().rect_stroke(
            rect,
            Rounding::same(RADIUS_BTN),
            Stroke::new(1.0_f32, p.accent),
        );
    }

    ui.painter().galley(
        Pos2::new(rect.left() + 8.0, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    let x_col = if close_resp.hovered() {
        if accented {
            p.accent_text
        } else {
            p.text_primary
        }
    } else {
        p.text_muted
    };
    let x_rect = Rect::from_center_size(close_rect.center(), Vec2::splat(9.0));
    icons::paint_icon(ui.painter(), x_rect, Icon::Close, x_col);

    let clicked_body = body_resp.on_hover_text(tooltip).clicked();
    let clicked_close = close_resp.clicked();
    (clicked_body && !clicked_close, clicked_close)
}

fn model_picker_pill(
    ui: &mut egui::Ui,
    current_label: &str,
    current_id: &str,
    dot_color: Color32,
    local_ai_label: &str,
    configure_label: &str,
    p: Palette,
) -> Option<ModelPickerAction> {
    let popup_id = ui.make_persistent_id("composer_model_popup");
    let galley = ui.painter().layout_no_wrap(
        current_label.to_string(),
        FontId::proportional(FONT_CONTROL),
        p.text_primary,
    );
    let w = 10.0 + 6.0 + 6.0 + galley.size().x + 6.0 + 12.0 + 8.0;
    let h = 30.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let is_open = ui.memory(|m| m.is_popup_open(popup_id));
    let bg = if is_open || resp.is_pointer_button_down_on() {
        p.bg_surface_active
    } else if resp.hovered() {
        p.bg_surface_elevated
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    }
    ui.painter().circle_filled(
        Pos2::new(rect.left() + 12.0, rect.center().y),
        3.0,
        dot_color,
    );
    let fg = if is_open || resp.hovered() {
        p.text_primary
    } else {
        p.text_secondary
    };
    let g = ui.painter().layout_no_wrap(
        current_label.to_string(),
        FontId::proportional(FONT_CONTROL),
        fg,
    );
    ui.painter().galley(
        Pos2::new(rect.left() + 22.0, rect.center().y - g.size().y * 0.5),
        g,
        fg,
    );
    let chev_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 20.0, rect.center().y - 6.0),
        Vec2::splat(12.0),
    );
    icons::paint_icon(ui.painter(), chev_rect, Icon::ChevronDown, fg);

    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }

    let mut picked: Option<ModelPickerAction> = None;
    egui::popup_above_or_below_widget(
        ui,
        popup_id,
        &resp,
        egui::AboveOrBelow::Above,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width(196.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            for (lbl, id, _) in MODEL_PRESETS {
                let display_lbl = if id == "local" { local_ai_label } else { lbl };
                let selected = current_id == id;
                let (item_r, item_resp) =
                    ui.allocate_exact_size(Vec2::new(196.0, 28.0), Sense::click());
                if item_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let ibg = if selected {
                    p.accent_tint
                } else if item_resp.hovered() {
                    p.bg_surface_elevated
                } else {
                    Color32::TRANSPARENT
                };
                if ibg != Color32::TRANSPARENT {
                    ui.painter()
                        .rect_filled(item_r, Rounding::same(RADIUS_BTN), ibg);
                }
                let ifg = if selected {
                    p.accent_text
                } else {
                    p.text_primary
                };
                let ig = ui.painter().layout_no_wrap(
                    display_lbl.to_string(),
                    FontId::proportional(FONT_CONTROL),
                    ifg,
                );
                ui.painter().galley(
                    Pos2::new(item_r.left() + 10.0, item_r.center().y - ig.size().y * 0.5),
                    ig,
                    ifg,
                );
                if item_resp.clicked() {
                    picked = Some(ModelPickerAction::SelectModel(id));
                }
            }

            ui.add_space(3.0);
            settings_row_divider(ui, p);
            ui.add_space(3.0);

            let (cfg_r, cfg_resp) = ui.allocate_exact_size(Vec2::new(196.0, 28.0), Sense::click());
            if cfg_resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                ui.painter()
                    .rect_filled(cfg_r, Rounding::same(RADIUS_BTN), p.bg_surface_elevated);
            }
            let cfg_fg = if cfg_resp.hovered() {
                p.text_primary
            } else {
                p.text_secondary
            };
            let icon_r = Rect::from_min_size(
                Pos2::new(cfg_r.left() + 10.0, cfg_r.center().y - 6.5),
                Vec2::splat(13.0),
            );
            icons::paint_icon(ui.painter(), icon_r, Icon::Settings, cfg_fg);
            let cfg_g = ui.painter().layout_no_wrap(
                configure_label.to_string(),
                FontId::proportional(FONT_META),
                cfg_fg,
            );
            ui.painter().galley(
                Pos2::new(
                    icon_r.right() + 7.0,
                    cfg_r.center().y - cfg_g.size().y * 0.5,
                ),
                cfg_g,
                cfg_fg,
            );
            if cfg_resp.clicked() {
                picked = Some(ModelPickerAction::OpenBackendSettings);
            }
        },
    );
    picked
}

fn workflow_chip(
    ui: &mut egui::Ui,
    cmd: &str,
    desc: &str,
    active: bool,
    p: Palette,
) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        cmd.to_string(),
        FontId::monospace(FONT_META),
        p.text_primary,
    );
    let w = galley.size().x + 20.0;
    let h = 28.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let bg = if active {
        p.accent_tint
    } else if resp.hovered() {
        p.bg_surface_elevated
    } else {
        p.bg_surface
    };
    ui.painter()
        .rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    if active {
        ui.painter().rect_stroke(
            rect,
            Rounding::same(RADIUS_BTN),
            Stroke::new(1.0_f32, p.accent),
        );
    }
    let fg = if active || resp.hovered() {
        p.accent_text
    } else {
        p.text_primary
    };
    let g = ui
        .painter()
        .layout_no_wrap(cmd.to_string(), FontId::monospace(FONT_META), fg);
    ui.painter().galley(
        Pos2::new(
            rect.center().x - g.size().x * 0.5,
            rect.center().y - g.size().y * 0.5,
        ),
        g,
        fg,
    );
    resp.on_hover_text(desc)
}

fn subtask_chip(
    ui: &mut egui::Ui,
    label: &str,
    dot_col: Color32,
    selected: bool,
    p: Palette,
) -> egui::Response {
    let fg = if selected {
        p.accent_text
    } else {
        p.text_secondary
    };
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), FontId::proportional(FONT_META), fg);
    let w = 8.0 + 6.0 + 6.0 + galley.size().x + 10.0;
    let h = 24.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let bg = if selected {
        p.accent_tint
    } else if resp.hovered() {
        p.bg_surface_elevated
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    }
    ui.painter()
        .circle_filled(Pos2::new(rect.left() + 11.0, rect.center().y), 3.0, dot_col);
    ui.painter().galley(
        Pos2::new(rect.left() + 20.0, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    resp
}

fn auto_edit_toggle_btn(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    p: Palette,
) -> egui::Response {
    let fg = if active {
        p.accent_text
    } else {
        p.text_secondary
    };
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), FontId::proportional(FONT_META), fg);
    let w = 10.0 + 6.0 + 6.0 + galley.size().x + 10.0;
    let h = 30.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let bg = if active {
        p.accent_tint
    } else if resp.hovered() {
        p.bg_surface_elevated
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    }
    let dot_col = if active { p.accent } else { p.text_muted };
    ui.painter()
        .circle_filled(Pos2::new(rect.left() + 12.0, rect.center().y), 3.0, dot_col);
    ui.painter().galley(
        Pos2::new(rect.left() + 22.0, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    resp
}

fn quick_card(
    ui: &mut egui::Ui,
    width: f32,
    min_height: f32,
    icon: Icon,
    title: &str,
    desc: &str,
    p: Palette,
) -> egui::Response {
    let id = ui.make_persistent_id(("quick_card", title));
    let was_hovered = ui
        .ctx()
        .memory(|m| m.data.get_temp::<bool>(id))
        .unwrap_or(false);
    let fill = if was_hovered {
        p.bg_surface_elevated
    } else {
        p.bg_surface
    };
    let inner_w = (width - 28.0).max(110.0);
    let resp = Frame::none()
        .fill(fill)
        .rounding(Rounding::same(RADIUS_CARD))
        .inner_margin(Margin::symmetric(14.0, 12.0))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(inner_w);
                ui.set_min_height((min_height - 24.0).max(40.0));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    paint_inline_icon(ui, icon, 15.0, p.accent);
                    ui.add(
                        egui::Label::new(
                            RichText::new(title)
                                .size(FONT_CONTROL)
                                .strong()
                                .color(p.text_primary),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(5.0);
                ui.add(
                    egui::Label::new(RichText::new(desc).size(FONT_META).color(p.text_secondary))
                        .wrap(),
                );
            });
        })
        .response
        .interact(Sense::click());
    let hovered = resp.hovered();
    ui.ctx().memory_mut(|m| m.data.insert_temp(id, hovered));
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

fn footer_action_btn(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    highlighted: bool,
    p: Palette,
) -> egui::Response {
    let fg_rest = if highlighted { p.green } else { p.text_muted };
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), FontId::proportional(FONT_META), fg_rest);
    let w = 6.0 + 12.0 + 5.0 + galley.size().x + 8.0;
    let h = 24.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let bg = if highlighted {
        p.green_tint
    } else if resp.hovered() {
        p.bg_surface_elevated
    } else {
        Color32::TRANSPARENT
    };
    let fg = if highlighted {
        p.green
    } else if resp.hovered() {
        p.text_primary
    } else {
        p.text_muted
    };
    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    }
    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 6.0, rect.center().y - 6.0),
        Vec2::splat(12.0),
    );
    icons::paint_icon(ui.painter(), icon_rect, icon, fg);
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), FontId::proportional(FONT_META), fg);
    ui.painter().galley(
        Pos2::new(icon_rect.right() + 5.0, rect.center().y - g.size().y * 0.5),
        g,
        fg,
    );
    resp
}

fn send_btn(ui: &mut egui::Ui, enabled: bool, tooltip: &str, p: Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let bg = if !enabled {
        p.bg_surface_elevated
    } else if resp.hovered() {
        p.accent_hover
    } else {
        p.accent
    };
    let fg = if enabled { p.on_accent } else { p.text_muted };
    ui.painter()
        .rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(14.0));
    icons::paint_icon(ui.painter(), icon_rect, Icon::Send, fg);
    resp.on_hover_text(tooltip)
}

fn tab_btn(ui: &mut egui::Ui, label: &str, active: bool, p: Palette) -> egui::Response {
    if !active {
        return theme::ghost_button(ui, label, &p);
    }
    let resp = ui.add(
        egui::Button::new(RichText::new(label).size(FONT_CONTROL).color(p.accent_text))
            .fill(p.accent_tint)
            .stroke(Stroke::NONE)
            .rounding(Rounding::same(RADIUS_BTN))
            .min_size(Vec2::new(0.0, CONTROL_HEIGHT)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Mathematically horizontally centers a `max_w`-capped column inside `ui.available_width()`
/// without introducing extra `item_spacing.x` drift after the left spacer.
fn centered_column(ui: &mut egui::Ui, max_w: f32, add_contents: impl FnOnce(&mut egui::Ui, f32)) {
    let avail_w = ui.available_width();
    let content_w = avail_w.min(max_w).max(200.0);
    let side_pad = ((avail_w - content_w) * 0.5).max(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if side_pad > 0.0 {
            ui.add_space(side_pad);
        }
        ui.allocate_ui_with_layout(
            Vec2::new(content_w, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(content_w);
                add_contents(ui, content_w);
            },
        );
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InlineDeleteAction {
    None,
    Request,
    Confirm,
    Cancel,
}

fn draw_inline_delete_controls(
    ui: &mut egui::Ui,
    confirming: bool,
    s: &Strings,
    p: Palette,
) -> InlineDeleteAction {
    if confirming {
        if compact_inline_btn(ui, s.cancel_btn, false, p).clicked() {
            return InlineDeleteAction::Cancel;
        }
        if compact_inline_btn(ui, s.confirm_delete_btn, true, p).clicked() {
            return InlineDeleteAction::Confirm;
        }
    } else if compact_inline_btn(ui, s.delete_btn, false, p).clicked() {
        return InlineDeleteAction::Request;
    }
    InlineDeleteAction::None
}

/// Compact 24px inline action button for Skills/Rules row actions (Delete / Confirm / Cancel).
fn compact_inline_btn(ui: &mut egui::Ui, label: &str, danger: bool, p: Palette) -> egui::Response {
    let fg = if danger { p.red } else { p.text_muted };
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), FontId::proportional(FONT_META), fg);
    let w = galley.size().x + 14.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let bg = if danger {
        if resp.hovered() {
            Color32::from_rgba_unmultiplied(p.red.r(), p.red.g(), p.red.b(), 36)
        } else {
            Color32::from_rgba_unmultiplied(p.red.r(), p.red.g(), p.red.b(), 20)
        }
    } else if resp.hovered() {
        p.bg_surface_active
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, Rounding::same(RADIUS_BTN), bg);
    }
    let draw_fg = if danger {
        p.red
    } else if resp.hovered() {
        p.text_primary
    } else {
        p.text_muted
    };
    let g =
        ui.painter()
            .layout_no_wrap(label.to_string(), FontId::proportional(FONT_META), draw_fg);
    ui.painter().galley(
        Pos2::new(
            rect.center().x - g.size().x * 0.5,
            rect.center().y - g.size().y * 0.5,
        ),
        g,
        draw_fg,
    );
    resp
}

fn origin_tag(ui: &mut egui::Ui, origin: &str, p: Palette) {
    Frame::none()
        .fill(p.bg_surface)
        .rounding(Rounding::same(RADIUS_BTN))
        .inner_margin(Margin::symmetric(6.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(origin).size(10.5).color(p.text_muted));
        });
}

fn active_tag(ui: &mut egui::Ui, label: &str, p: Palette) {
    Frame::none()
        .fill(p.accent_tint)
        .rounding(Rounding::same(RADIUS_BTN))
        .inner_margin(Margin::symmetric(8.0, 2.0))
        .show(ui, |ui| {
            ui.label(
                RichText::new(label)
                    .size(FONT_META)
                    .strong()
                    .color(p.accent_text),
            );
        });
}

fn draw_conn_test_state_block(ui: &mut egui::Ui, state: &ConnTestState, s: &Strings, p: Palette) {
    let (msg, col) = match state {
        ConnTestState::Idle => return,
        ConnTestState::Testing => (s.login_testing.to_string(), p.accent_soft),
        ConnTestState::Ok(detail) => (format!("{} · {detail}", s.login_ok), p.green),
        ConnTestState::Failed(detail) => (format!("{} · {detail}", s.login_failed), p.red),
    };
    ui.add_space(6.0);
    ui.add(egui::Label::new(RichText::new(msg).size(FONT_META).color(col)).wrap());
}

fn draw_popup_row(
    ui: &mut egui::Ui,
    item: &PopupItem,
    selected: bool,
    p: Palette,
) -> egui::Response {
    let bg = if selected {
        p.accent_tint
    } else {
        Color32::TRANSPARENT
    };
    let resp = Frame::none()
        .fill(bg)
        .rounding(Rounding::same(RADIUS_BTN))
        .inner_margin(Margin::symmetric(8.0, 5.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            centered_row(ui, 22.0, |ui| match item {
                PopupItem::File(path) => {
                    paint_inline_icon(ui, Icon::Folder, 14.0, p.text_muted);
                    ui.label(
                        RichText::new(path)
                            .monospace()
                            .size(FONT_META)
                            .color(p.text_primary),
                    );
                }
                PopupItem::Skill {
                    name,
                    desc,
                    origin,
                    slash_trigger,
                } => {
                    let prefix = if *slash_trigger { "/" } else { "@" };
                    ui.label(
                        RichText::new(format!("{prefix}{name}"))
                            .monospace()
                            .strong()
                            .size(FONT_META)
                            .color(p.accent_soft),
                    );
                    origin_tag(ui, origin, p);
                    if !desc.is_empty() {
                        ui.label(RichText::new(desc).size(FONT_META).color(p.text_secondary));
                    }
                }
                PopupItem::Special(tag, desc) | PopupItem::Slash(tag, desc) => {
                    ui.label(
                        RichText::new(*tag)
                            .monospace()
                            .strong()
                            .size(FONT_META)
                            .color(p.accent_soft),
                    );
                    ui.label(RichText::new(*desc).size(FONT_META).color(p.text_secondary));
                }
            });
        })
        .response
        .interact(Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

fn search_result_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    selected: bool,
    p: Palette,
) -> egui::Response {
    let resp = Frame::none()
        .fill(if selected {
            p.accent_tint
        } else {
            p.bg_surface_elevated
        })
        .rounding(Rounding::same(RADIUS_BTN))
        .inner_margin(Margin::symmetric(12.0, 8.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(title)
                    .size(FONT_CONTROL)
                    .strong()
                    .color(p.text_primary),
            );
            if !subtitle.is_empty() {
                ui.label(
                    RichText::new(subtitle)
                        .size(FONT_META)
                        .color(p.text_secondary),
                );
            }
        })
        .response
        .interact(Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

fn theme_mode_card(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    mode: ThemeMode,
    label: &str,
    active: bool,
    p: Palette,
) -> egui::Response {
    let preview = theme::palette(mode);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let stroke = if active {
        Stroke::new(1.5_f32, p.accent)
    } else {
        Stroke::new(1.0_f32, p.border_default)
    };
    ui.painter()
        .rect(rect, Rounding::same(RADIUS_CARD), preview.bg_canvas, stroke);

    let mini_h = (height - 34.0).max(16.0);
    let mini_surface = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.top() + 8.0),
        Vec2::new(rect.width() - 20.0, mini_h),
    );
    ui.painter()
        .rect_filled(mini_surface, Rounding::same(RADIUS_BTN), preview.bg_surface);
    ui.painter().rect_filled(
        Rect::from_min_size(
            Pos2::new(mini_surface.left() + 8.0, mini_surface.top() + 6.0),
            Vec2::new(mini_surface.width() * 0.45, 3.5),
        ),
        Rounding::same(2.0),
        preview.text_primary,
    );
    ui.painter().rect_filled(
        Rect::from_min_size(
            Pos2::new(mini_surface.left() + 8.0, mini_surface.top() + 13.0),
            Vec2::new(mini_surface.width() * 0.28, 3.5),
        ),
        Rounding::same(2.0),
        preview.accent,
    );

    let icon = if mode.is_dark() {
        Icon::Moon
    } else {
        Icon::Sun
    };
    let icon_r = Rect::from_min_size(
        Pos2::new(rect.left() + 12.0, rect.bottom() - 20.0),
        Vec2::splat(13.0),
    );
    icons::paint_icon(ui.painter(), icon_r, icon, preview.text_primary);
    ui.painter().text(
        Pos2::new(icon_r.right() + 6.0, icon_r.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(FONT_META),
        preview.text_primary,
    );
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_serialize_and_parse_roundtrip() {
        let orig = AppSettings {
            lang: Some(Lang::Ko),
            theme_mode: ThemeMode::Light,
            app_mode: Some(AppMode::Direct),
            web_auto_focus: false,
            backend_kind: Some(BackendKind::AntigravityCli),
            model_id: "agy-default".into(),
            hotkey_spec: "Ctrl+Shift+G".into(),
            hotkey_enabled: true,
            fallback_enabled: false,
            enter_to_send: false,
            auto_edit: true,
            secret_guard_enabled: false,
            fullscreen_auto_yield: false,
            allow_explicit_external_files: false,
            allowed_roots: vec![PathBuf::from("C:/extra"), PathBuf::from("D:/docs")],
            gemini_api_key: Some("test-gemini-key".into()),
            local_base_url: "http://127.0.0.1:11434".into(),
            local_model: "qwen2.5-coder".into(),
            local_api_key: Some("test-local-token".into()),
            workspace_root: None,
            window_width: Some(1040.0),
            window_height: Some(680.0),
            window_maximized: true,
        };
        let raw = orig.serialize();
        let parsed = AppSettings::parse(&raw);
        assert_eq!(parsed.lang, Some(Lang::Ko));
        assert_eq!(parsed.theme_mode, ThemeMode::Light);
        assert_eq!(parsed.app_mode, Some(AppMode::Direct));
        assert!(!parsed.web_auto_focus);
        assert_eq!(parsed.backend_kind, Some(BackendKind::AntigravityCli));
        assert_eq!(parsed.model_id, "agy-default");
        assert_eq!(parsed.hotkey_spec, "Ctrl+Shift+G");
        assert!(parsed.hotkey_enabled);
        assert!(!parsed.fallback_enabled);
        assert!(!parsed.enter_to_send);
        assert!(parsed.auto_edit);
        assert!(!parsed.secret_guard_enabled);
        assert!(!parsed.fullscreen_auto_yield);
        assert!(!parsed.allow_explicit_external_files);
        assert_eq!(
            parsed.allowed_roots,
            vec![PathBuf::from("C:/extra"), PathBuf::from("D:/docs")]
        );
        assert_eq!(parsed.gemini_api_key.as_deref(), Some("test-gemini-key"));
        assert_eq!(parsed.local_base_url, "http://127.0.0.1:11434");
        assert_eq!(parsed.local_model, "qwen2.5-coder");
        assert_eq!(parsed.local_api_key.as_deref(), Some("test-local-token"));
        assert_eq!(parsed.window_width, Some(1040.0));
        assert_eq!(parsed.window_height, Some(680.0));
        assert!(parsed.window_maximized);

        let disabled = AppSettings::parse("hotkey=none\n");
        assert!(!disabled.hotkey_enabled);
        assert!(disabled.web_auto_focus);
        assert_eq!(disabled.app_mode, None);

        let web_cfg = AppSettings::parse("app_mode=web\nweb_auto_focus=true\n");
        assert_eq!(web_cfg.app_mode, Some(AppMode::GeminiWeb));
        assert!(web_cfg.web_auto_focus);
    }

    #[test]
    fn backend_model_sync_is_consistent() {
        assert_eq!(backend_for_model("gemini-2.5-pro"), BackendKind::GeminiCli);
        assert_eq!(
            backend_for_model("gemini-2.5-flash"),
            BackendKind::GeminiCli
        );
        assert_eq!(
            backend_for_model("agy-default"),
            BackendKind::AntigravityCli
        );
        assert_eq!(backend_for_model("local"), BackendKind::LocalOpenAi);
    }

    #[test]
    fn handoff_block_formats_clean_markdown() {
        let diff = DiffPreview {
            path: "src/lib.rs".into(),
            reason: "Fix edge case".into(),
            unified_diff: "+let ok = true;".into(),
        };
        let md = format_handoff_block("my-repo", "Fix bug", "Patched the parser.", Some(&diff));
        assert!(md.contains("## Context from gemini-dock"));
        assert!(md.contains("`my-repo`"));
        assert!(md.contains("Patched the parser."));
        assert!(md.contains("```diff"));
    }

    struct TempTestDir(PathBuf);

    impl TempTestDir {
        fn new(tag: &str) -> Self {
            static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir()
                .join(format!("gemini-dock-ui-{tag}-{}-{n}", std::process::id()));
            let _ = std::fs::create_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for TempTestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write_synthetic_skill(root: &Path, name: &str, body: &str) {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).expect("mkdir skill");
        let md = format!("---\nname: {name}\ndescription: Synthetic skill {name}\n---\n{body}\n");
        std::fs::write(dir.join("SKILL.md"), md).expect("write skill");
    }

    fn make_test_app(
        ctx: egui::Context,
        workspace_root: PathBuf,
        store: Option<SessionStore>,
    ) -> GeminiDockApp {
        let rt = Arc::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("test tokio runtime"),
        );
        let saved_sessions = store
            .as_ref()
            .and_then(|s| s.list_recent_sessions(40).ok())
            .unwrap_or_default();
        let security_guard = SecurityGuard::with_allowed_roots(workspace_root.clone(), Vec::new());
        let (event_tx, event_rx) = SwarmOrchestrator::event_channel();
        let (bg_tx, bg_rx) = std_mpsc::channel();
        GeminiDockApp {
            rt,
            egui_ctx: ctx,
            workspace_input: workspace_root.display().to_string(),
            workspace_root,
            allowed_roots: Vec::new(),
            allow_explicit_external_files: true,
            security_guard,
            lang: Lang::Ko,
            theme_mode: ThemeMode::Light,
            app_mode: AppMode::Direct,
            web_auto_focus: true,
            detected_browser_name: Some("Chrome".to_string()),
            cached_web_window: None,
            embedded_web: None,
            embedded_web_error: None,
            embedded_web_init_attempted: false,
            last_web_bundle: None,
            onboarding_direct_expanded: false,
            backend_kind: BackendKind::GeminiCli,
            model_id: "gemini-2.5-pro".to_string(),
            gemini_api_key: None,
            gemini_api_key_input: String::new(),
            gemini_api_key_from_env: false,
            local_config: OpenAiCompatConfig::default(),
            local_api_key_input: String::new(),
            local_api_key_from_env: false,
            fallback_chain: QuotaFallbackChain::default(),
            enter_to_send: true,
            auto_edit: false,
            secret_guard_enabled: true,
            fullscreen_auto_yield: true,
            show_onboarding: false,
            sidebar_collapsed: false,
            swarm_active_session: false,
            native_hwnd: None,
            win_chrome_applied: false,
            win11_native_border: false,
            last_chrome_maximized: false,
            pre_dock_rect: None,
            last_known_outer_pos: None,
            last_known_inner_size: None,
            window_width_saved: None,
            window_height_saved: None,
            window_maximized_saved: false,
            window_resize_dirty_since: None,
            workspace_is_unsafe_cwd: false,
            folder_picker_busy: false,
            gemini_cli_ok: true,
            gemini_auth_status: GeminiAuthStatus::Configured,
            agy_cli_ok: false,
            gemini_install_state: InstallState::Idle,
            gemini_install_cancel: Arc::new(AtomicBool::new(false)),
            gemini_signin_hint_shown: false,
            gemini_signin_polling: false,
            last_auth_poll: Instant::now(),
            other_backends_expanded: false,
            api_key_test: ConnTestState::Idle,
            gemini_test: ConnTestState::Idle,
            agy_test: ConnTestState::Idle,
            local_test: ConnTestState::Idle,
            swarm: SwarmOrchestrator::new(DEFAULT_CONTEXT_LIMIT),
            tools: None,
            agent_rules: Vec::new(),
            enabled_rule_paths: HashSet::new(),
            pinned_skills: Vec::new(),
            active_workflows: Vec::new(),
            skills: SkillLoader::new(),
            mcp: McpRegistry::new(),
            store,
            saved_sessions,
            workspace_entries: Vec::new(),
            event_tx,
            event_rx,
            bg_tx,
            bg_rx,
            overlay: OverlayKind::None,
            show_inspector: false,
            inspector_tab: InspectorTab::Diff,
            always_on_top: false,
            fullscreen_yielded: false,
            last_fullscreen_check: Instant::now(),
            docked_right: false,
            is_maximized: false,
            window_minimized: Arc::new(AtomicBool::new(false)),
            window_focused: Arc::new(AtomicBool::new(true)),
            hotkey_spec: DEFAULT_HOTKEY_SPEC.to_string(),
            hotkey_enabled: true,
            hotkey_error: None,
            hotkey_handle: None,
            hotkey_listener: None,
            input: String::new(),
            composer_focused_last_frame: false,
            composer_needs_focus: false,
            ime_composing: false,
            ime_committed_this_frame: false,
            term_cmd: String::new(),
            term_running: false,
            chips: Vec::new(),
            temp_clipboard_files: Vec::new(),
            popup_selected: 0,
            last_popup_query: String::new(),
            pending_secret_hits: Vec::new(),
            pending_secret_prompt: None,
            pending_secret_workflows: Vec::new(),
            pending_secret_skip_async_fetch: false,
            skills_tab: SkillsTab::Skills,
            creating_skill_inline: false,
            new_skill_name_input: String::new(),
            creating_skill_needs_focus: false,
            creating_rule_inline: false,
            new_rule_name_input: String::new(),
            creating_rule_needs_focus: false,
            pending_delete_skill_path: None,
            pending_delete_rule_path: None,
            search_tab: SearchTab::Conversations,
            search_query: String::new(),
            search_needs_focus: false,
            search_selected: 0,
            search_seq: 0,
            search_in_flight: false,
            search_cancel: Arc::new(AtomicBool::new(false)),
            search_history_hits: Vec::new(),
            search_filename_hits: Vec::new(),
            search_file_hits: Vec::new(),
            last_overlay_sheet_rect: Rect::NOTHING,
            copied_msg_idx: None,
            toast: None,
            screenshot_mode: false,
            screenshot_embedded_web_demo: false,
            screenshot_out: None,
            screenshot_frames: 0,
            screenshot_requested: false,
        }
    }

    #[test]
    fn skills_modal_never_overflows_with_50_skills() {
        let tmp = TempTestDir::new("skills50");
        let skills_dir = tmp.0.join("skills");
        for i in 0..50 {
            let name = format!("synthetic-skill-{i:02}");
            let body = format!("Detailed instructions for skill #{i}.");
            write_synthetic_skill(&skills_dir, &name, &body);
        }

        let ctx = egui::Context::default();
        theme::apply_theme(&ctx, ThemeMode::Light);
        let mut app = make_test_app(ctx.clone(), tmp.0.clone(), None);
        app.skills
            .scan_directory_with_origin(&skills_dir, "Project");
        assert_eq!(app.skills.skills().len(), 50);
        app.overlay = OverlayKind::SkillsMcp;

        for (w, h) in [(1120.0_f32, 760.0_f32), (1280.0_f32, 720.0_f32)] {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h));
            for _ in 0..2 {
                let raw = egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                let _ = ctx.run(raw, |ctx| {
                    let p = theme::palette(app.theme_mode);
                    app.draw_overlays(ctx, p);
                });
            }
            let r = app.last_overlay_sheet_rect;
            assert_ne!(r, Rect::NOTHING);
            assert!(
                r.height() <= h - 48.0,
                "modal height {} exceeded viewport cap {} at {w}x{h}",
                r.height(),
                h - 48.0
            );
            assert!(r.top() >= 0.0, "modal clipped top: {}", r.top());
            assert!(r.bottom() <= h, "bottom {} > {h}", r.bottom());
        }
    }

    #[test]
    fn selecting_three_skills_preserves_all_and_injects_into_context() {
        let tmp = TempTestDir::new("multiskill");
        let skills_dir = tmp.0.join("skills");
        write_synthetic_skill(&skills_dir, "alpha-skill", "UNIQUE_BODY_ALPHA");
        write_synthetic_skill(&skills_dir, "beta-skill", "UNIQUE_BODY_BETA");
        write_synthetic_skill(&skills_dir, "gamma-skill", "UNIQUE_BODY_GAMMA");
        write_synthetic_skill(&skills_dir, "delta-skill", "UNIQUE_BODY_DELTA");

        let ctx = egui::Context::default();
        let mut app = make_test_app(ctx, tmp.0.clone(), None);
        app.skills
            .scan_directory_with_origin(&skills_dir, "Project");

        let key_of = |name: &str| {
            app.skills
                .skills()
                .iter()
                .find(|sk| sk.name == name)
                .map(skill_pin_key)
                .expect("skill exists")
        };
        let k_alpha = key_of("alpha-skill");
        let k_beta = key_of("beta-skill");
        let k_gamma = key_of("gamma-skill");

        app.toggle_pinned_skill(&k_alpha);
        app.toggle_pinned_skill(&k_beta);
        app.toggle_pinned_skill(&k_gamma);
        assert_eq!(app.pinned_skills.len(), 3);
        assert_eq!(app.pinned_skill_count(), 3);

        // Toggling beta off must never affect alpha or gamma.
        app.toggle_pinned_skill(&k_beta);
        assert_eq!(app.pinned_skills.len(), 2);
        assert!(app.pinned_skills.contains(&k_alpha));
        assert!(app.pinned_skills.contains(&k_gamma));
        assert!(!app.pinned_skills.contains(&k_beta));

        // Re-enable beta and verify all 3 bodies are injected into active context.
        app.toggle_pinned_skill(&k_beta);
        assert_eq!(app.pinned_skill_count(), 3);
        let block = app.build_active_context_block("Regular user message");
        assert!(block.contains("UNIQUE_BODY_ALPHA"));
        assert!(block.contains("UNIQUE_BODY_BETA"));
        assert!(block.contains("UNIQUE_BODY_GAMMA"));
        assert!(!block.contains("UNIQUE_BODY_DELTA"));
    }

    #[test]
    fn combining_swarm_boost_and_goal_activates_and_composes_all() {
        use WorkflowKind::{Boost, Goal, Swarm};
        let tmp = TempTestDir::new("workflows");
        let ctx = egui::Context::default();
        let mut app = make_test_app(ctx, tmp.0.clone(), None);

        app.toggle_workflow(Swarm);
        app.toggle_workflow(Boost);
        app.toggle_workflow(Goal);
        assert_eq!(app.active_workflows, vec![Swarm, Boost, Goal]);

        let composed = compose_workflow_prompt(&app.active_workflows, "Refactor storage layer");
        assert!(composed.contains("/boost"));
        assert!(composed.contains("/goal"));
        assert!(composed.contains("Refactor storage layer"));

        let (inline, rest) = extract_leading_workflows("/swarm /boost /goal Audit security");
        assert_eq!(inline, vec![Swarm, Boost, Goal]);
        assert_eq!(rest, "Audit security");

        let merged = merge_workflows(&[Swarm], &[Boost, Swarm]);
        assert_eq!(merged, vec![Swarm, Boost]);

        let subtasks = SwarmOrchestrator::plan_dynamic_subtasks("Fix UI and add unit tests");
        assert!(!subtasks.is_empty());
        for (_, sub_prompt) in subtasks {
            let full_sub = compose_workflow_prompt(&app.active_workflows, &sub_prompt);
            assert!(full_sub.contains("/boost"));
            assert!(full_sub.contains("/goal"));
        }
    }

    #[test]
    fn workspace_grouped_sidebar_sessions_render_switch_and_delete() {
        let tmp = TempTestDir::new("sessions");
        let ws_alpha = tmp.0.join("alpha-ws");
        let ws_beta = tmp.0.join("beta-ws");
        std::fs::create_dir_all(&ws_alpha).expect("mkdir alpha");
        std::fs::create_dir_all(&ws_beta).expect("mkdir beta");

        let store = SessionStore::open(&tmp.0.join("sessions.db")).expect("open db");
        let sid_beta = store
            .upsert_session_with_workspace(
                None,
                "Beta backend refactor",
                &ws_beta.display().to_string(),
            )
            .expect("insert beta");
        store
            .append_message(sid_beta, MessageRole::User, "Refactor beta API")
            .expect("append beta user");
        store
            .append_message(sid_beta, MessageRole::Assistant, "Refactored beta API.")
            .expect("append beta assistant");

        let sid_alpha = store
            .upsert_session_with_workspace(
                None,
                "Alpha UI overhaul",
                &ws_alpha.display().to_string(),
            )
            .expect("insert alpha");
        store
            .append_message(sid_alpha, MessageRole::User, "Fix alpha modal")
            .expect("append alpha user");

        let ctx = egui::Context::default();
        theme::apply_theme(&ctx, ThemeMode::Light);
        let mut app = make_test_app(ctx.clone(), ws_alpha.clone(), Some(store));
        assert_eq!(app.saved_sessions.len(), 2);

        let groups = group_sessions_by_workspace(&app.saved_sessions, &ws_alpha, "General");
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, "alpha-ws");
        assert_eq!(groups[1].0, "beta-ws");

        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 760.0));
        for _ in 0..2 {
            let raw = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                let p = theme::palette(app.theme_mode);
                app.draw_left_sidebar(ctx, p);
            });
        }

        app.open_saved_session(sid_beta);
        assert_eq!(app.swarm.active_worker().session_db_id, Some(sid_beta));
        assert_eq!(app.swarm.active_worker().messages.len(), 2);
        assert!(same_path_entry(&app.workspace_root, &ws_beta));
        let first_msg = &app.swarm.active_worker().messages[0].content;
        assert_eq!(first_msg, "Refactor beta API");

        app.delete_saved_session(sid_beta);
        assert_eq!(app.saved_sessions.len(), 1);
        assert_eq!(app.saved_sessions[0].id, sid_alpha);
        assert_eq!(app.swarm.active_worker().session_db_id, None);
    }

    #[test]
    fn startup_switches_away_from_missing_saved_cli_backend() {
        let mut saved = AppSettings {
            backend_kind: Some(BackendKind::AntigravityCli),
            model_id: "agy-default".to_string(),
            ..AppSettings::default()
        };

        // Missing agy + installed gemini -> auto-switches to GeminiCli.
        let (bk, model) = resolve_initial_backend_and_model(&saved, true, false, false);
        assert_eq!(bk, BackendKind::GeminiCli);
        assert_eq!(model, "gemini-2.5-pro");

        // Missing gemini (no API key) + installed agy -> auto-switches to AntigravityCli.
        saved.backend_kind = Some(BackendKind::GeminiCli);
        saved.model_id = "gemini-2.5-flash".to_string();
        let (bk2, model2) = resolve_initial_backend_and_model(&saved, false, true, false);
        assert_eq!(bk2, BackendKind::AntigravityCli);
        assert_eq!(model2, "agy-default");

        // Missing gemini CLI, but direct GEMINI_API_KEY configured -> stays on GeminiCli!
        let (bk_key, model_key) = resolve_initial_backend_and_model(&saved, false, true, true);
        assert_eq!(bk_key, BackendKind::GeminiCli);
        assert_eq!(model_key, "gemini-2.5-flash");

        // Installed saved backend is preserved verbatim.
        let (bk3, model3) = resolve_initial_backend_and_model(&saved, true, true, false);
        assert_eq!(bk3, BackendKind::GeminiCli);
        assert_eq!(model3, "gemini-2.5-flash");
    }

    #[test]
    fn secret_guard_masks_attached_disk_files_inline() {
        let tmp = TempTestDir::new("secret-file");
        let env_path = tmp.0.join(".env");
        // Synthetic Google API key pattern (39 chars total starting with AIza)
        let fake_key = "AIzaSyD1234567890abcdefghijklmnopqrstuv";
        std::fs::write(&env_path, format!("GEMINI_API_KEY={fake_key}\n")).expect("write .env");

        let mut chips = vec![AttachmentChip {
            label: ".env".to_string(),
            path: Some(env_path),
            inline_text: None,
            texture: None,
            is_temp_clipboard: false,
        }];
        redact_secret_chips(&mut chips);
        assert!(
            chips[0].path.is_none(),
            "disk path must be cleared after masking"
        );
        let inlined = chips[0].inline_text.as_deref().unwrap_or("");
        assert!(
            !inlined.contains(fake_key),
            "raw secret must not survive masking"
        );
        assert!(inlined.contains("[REDACTED:"), "redaction tag must appear");
    }

    #[test]
    fn probe_url_parser_handles_ipv6_and_portless_hosts() {
        let (hdr, addr, is_https) = parse_host_port_for_probe("http://[::1]").expect("ipv6");
        assert_eq!(hdr, "[::1]");
        assert_eq!(addr, "[::1]:80");
        assert!(!is_https);

        let (hdr2, addr2, _) =
            parse_host_port_for_probe("http://[::1]:11434/v1").expect("ipv6 with port");
        assert_eq!(hdr2, "[::1]:11434");
        assert_eq!(addr2, "[::1]:11434");

        let (_, addr3, is_https3) =
            parse_host_port_for_probe("https://example.local").expect("https default port");
        assert_eq!(addr3, "example.local:443");
        assert!(is_https3);
    }

    #[test]
    fn unsafe_workspace_and_tilde_expansion_work() {
        if let Some(home) = user_home_dir() {
            assert!(is_unsafe_workspace_dir(&home));
            assert_eq!(expand_tilde("~/demo-proj"), home.join("demo-proj"));
        }
        let tmp = TempTestDir::new("safe-ws");
        assert!(!is_unsafe_workspace_dir(&tmp.0));
    }

    #[test]
    fn unconnected_backend_detection_handles_installed_unauthed_cli_and_api_key() {
        let tmp = TempTestDir::new("conn-state");
        let ctx = egui::Context::default();
        let mut app = make_test_app(ctx, tmp.0.clone(), None);

        // Installed gemini CLI WITHOUT auth and WITHOUT API key -> NOT connected!
        app.gemini_cli_ok = true;
        app.gemini_auth_status = GeminiAuthStatus::Missing;
        app.gemini_api_key = None;
        app.agy_cli_ok = false;
        app.backend_kind = BackendKind::GeminiCli;
        assert!(!app.has_connected_backend());

        // Adding a direct API key immediately marks backend connected.
        app.gemini_api_key = Some("AIzaTestKey123456".to_string());
        assert!(app.has_connected_backend());

        // Explicit failed API key probe marks it unconnected again.
        app.api_key_test = ConnTestState::Failed("401".to_string());
        assert!(!app.has_connected_backend());

        // Switching to Antigravity when installed marks connected.
        app.gemini_api_key = None;
        app.api_key_test = ConnTestState::Idle;
        app.agy_cli_ok = true;
        app.backend_kind = BackendKind::AntigravityCli;
        assert!(app.has_connected_backend());

        // Switching to Local AI with non-empty URL marks connected.
        app.backend_kind = BackendKind::LocalOpenAi;
        app.local_config.base_url = "http://127.0.0.1:11434".to_string();
        assert!(app.has_connected_backend());
    }

    #[test]
    fn resolve_initial_app_mode_defaults_web_and_preserves_existing_direct_users() {
        // Fresh install -> GeminiWeb default (zero API key required!)
        let fresh = AppSettings::default();
        assert_eq!(resolve_initial_app_mode(&fresh), AppMode::GeminiWeb);

        // Existing user with GeminiCli saved but NO API key -> upgrades smoothly to GeminiWeb
        let unauthed_cli = AppSettings {
            backend_kind: Some(BackendKind::GeminiCli),
            ..AppSettings::default()
        };
        assert_eq!(resolve_initial_app_mode(&unauthed_cli), AppMode::GeminiWeb);

        // Existing user with configured GEMINI_API_KEY -> preserves Direct mode!
        let api_key_user = AppSettings {
            gemini_api_key: Some("AIzaSyExistingKey1234567890".into()),
            ..AppSettings::default()
        };
        assert_eq!(resolve_initial_app_mode(&api_key_user), AppMode::Direct);

        // Existing Local AI / Antigravity user -> preserves Direct mode!
        let local_user = AppSettings {
            backend_kind: Some(BackendKind::LocalOpenAi),
            ..AppSettings::default()
        };
        assert_eq!(resolve_initial_app_mode(&local_user), AppMode::Direct);

        let agy_user = AppSettings {
            backend_kind: Some(BackendKind::AntigravityCli),
            ..AppSettings::default()
        };
        assert_eq!(resolve_initial_app_mode(&agy_user), AppMode::Direct);

        // Explicit app_mode always wins even when an API key is present
        let explicit_web = AppSettings {
            app_mode: Some(AppMode::GeminiWeb),
            gemini_api_key: Some("AIzaSyExistingKey1234567890".into()),
            ..AppSettings::default()
        };
        assert_eq!(resolve_initial_app_mode(&explicit_web), AppMode::GeminiWeb);
    }

    #[test]
    fn assemble_gemini_web_prompt_bundles_rules_skills_workflows_files_and_masks_secrets() {
        let tmp = TempTestDir::new("web-bundle");
        let src_dir = tmp.0.join("src");
        std::fs::create_dir_all(&src_dir).expect("mkdir src");
        let rs_path = src_dir.join("main.rs");
        let fake_key = "AIzaSyD1234567890abcdefghijklmnopqrstuv";
        std::fs::write(
            &rs_path,
            format!("fn main() {{\n    let k = \"{fake_key}\";\n}}\n"),
        )
        .expect("write main.rs");

        let guard = SecurityGuard::with_allowed_roots(tmp.0.clone(), Vec::new());
        let chips = vec![
            AttachmentChip {
                label: "@src/main.rs".into(),
                path: Some(rs_path),
                inline_text: None,
                texture: None,
                is_temp_clipboard: false,
            },
            AttachmentChip {
                label: "screenshot.png".into(),
                path: Some(tmp.0.join("screenshot.png")),
                inline_text: None,
                texture: None,
                is_temp_clipboard: false,
            },
        ];

        let (bundle, had_images) = assemble_gemini_web_prompt(
            "Project rule: always run clippy.",
            &[WorkflowKind::Swarm, WorkflowKind::Goal],
            &chips,
            &tmp.0,
            &guard,
            true,
            "Audit main.rs for security.",
        );
        assert!(had_images);
        assert!(bundle.contains("[RULES & SKILLS]"));
        assert!(bundle.contains("Project rule: always run clippy."));
        assert!(bundle.contains("[WORKFLOW]"));
        assert!(bundle.contains("/swarm"));
        assert!(bundle.contains("specialist perspectives"));
        assert!(bundle.contains("/goal"));
        assert!(bundle.contains("[WORKSPACE FILES]"));
        assert!(bundle.contains("### File: `src/main.rs`"));
        assert!(bundle.contains("```rust"));
        assert!(bundle.contains("[REQUEST]"));
        assert!(bundle.contains("Audit main.rs for security."));
        assert!(
            !bundle.contains(fake_key),
            "Secret Guard must mask secrets before copying to Gemini Web"
        );
        assert!(bundle.contains("[REDACTED:"));
    }

    #[test]
    fn format_gem_instructions_works() {
        assert!(format_gem_instructions("   ").is_empty());
        let formatted = format_gem_instructions("### AGENTS.md\nUse pure Rust.");
        assert!(formatted.contains("# Custom Gem Instructions"));
        assert!(formatted.contains("### AGENTS.md"));
        assert!(formatted.contains("Use pure Rust."));
    }

    #[test]
    fn record_gemini_web_reply_archives_to_session_and_rejects_echo() {
        let tmp = TempTestDir::new("web-reply");
        let store = SessionStore::open(&tmp.0.join("sessions.db")).expect("open db");
        let ctx = egui::Context::default();
        let mut app = make_test_app(ctx, tmp.0.clone(), Some(store));
        app.app_mode = AppMode::GeminiWeb;
        app.last_web_bundle = Some("[REQUEST]\nExplain ownership".to_string());

        // Reject empty clipboard
        assert_eq!(
            app.record_gemini_web_reply_text("   "),
            RecordReplyOutcome::Empty
        );

        // Reject accidentally pasting back the sent prompt bundle
        assert_eq!(
            app.record_gemini_web_reply_text("[REQUEST]\nExplain ownership"),
            RecordReplyOutcome::SameAsPrompt
        );
        assert!(app.swarm.active_worker().messages.is_empty());

        // Save actual Gemini reply to messages & SessionStore
        assert_eq!(
            app.record_gemini_web_reply_text("Ownership guarantees memory safety."),
            RecordReplyOutcome::Saved
        );
        assert_eq!(app.swarm.active_worker().messages.len(), 1);
        assert_eq!(
            app.swarm.active_worker().messages[0].role,
            MessageRole::Assistant
        );
        assert_eq!(
            app.swarm.active_worker().messages[0].content,
            "Ownership guarantees memory safety."
        );
        assert!(!app.saved_sessions.is_empty());
    }

    #[test]
    fn embedded_web_blocking_overlay_catches_all_modals_and_popups() {
        let tmp = TempTestDir::new("embedded-block");
        let ctx = egui::Context::default();
        let mut app = make_test_app(ctx, tmp.0.clone(), None);
        app.app_mode = AppMode::GeminiWeb;
        assert!(!app.has_blocking_overlay());

        app.show_onboarding = true;
        assert!(app.has_blocking_overlay());
        app.show_onboarding = false;

        for ov in [
            OverlayKind::Search,
            OverlayKind::SkillsMcp,
            OverlayKind::Settings(SettingsTab::Account),
        ] {
            app.overlay = ov;
            assert!(app.has_blocking_overlay());
        }
        app.overlay = OverlayKind::None;

        app.pending_secret_hits.push(SecretMatch {
            kind: "Google API Key",
            preview: "AIza...1234".to_string(),
        });
        assert!(app.has_blocking_overlay());
        app.pending_secret_hits.clear();

        app.swarm.active_worker_mut().pending_approval = Some(PendingApproval {
            command: "rm -rf /tmp/demo".to_string(),
            reason: "destructive".to_string(),
        });
        assert!(app.has_blocking_overlay());
        app.swarm.active_worker_mut().pending_approval = None;

        // @ and / autocomplete popups must also hide the native WebView2 child HWND
        app.input = "@git".to_string();
        assert!(app.has_blocking_overlay());
        app.input = "/pl".to_string();
        assert!(app.has_blocking_overlay());
        app.input.clear();

        app.window_minimized.store(true, Ordering::SeqCst);
        assert!(app.has_blocking_overlay());
        app.window_minimized.store(false, Ordering::SeqCst);

        assert!(!app.has_blocking_overlay());
    }

    #[test]
    fn rect_to_physical_px_handles_hidpi_and_clamps_minimum() {
        let r = Rect::from_min_size(Pos2::new(222.0, 74.0), Vec2::new(800.0, 500.0));
        assert_eq!(rect_to_physical_px(r, 1.0_f32), (222, 74, 800, 500));
        assert_eq!(rect_to_physical_px(r, 1.5_f32), (333, 111, 1200, 750));
        assert_eq!(rect_to_physical_px(r, 2.0_f32), (444, 148, 1600, 1000));

        let tiny = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(0.0, 0.0));
        assert_eq!(rect_to_physical_px(tiny, 1.25_f32), (13, 25, 1, 1));
    }

    #[test]
    fn embedded_web_stage_respects_mode_error_and_screenshot_states() {
        let tmp = TempTestDir::new("embedded-stage");
        let ctx = egui::Context::default();
        let mut app = make_test_app(ctx, tmp.0.clone(), None);

        app.app_mode = AppMode::Direct;
        assert!(!app.use_embedded_web());
        assert!(!app.show_embedded_web_stage());

        app.app_mode = AppMode::GeminiWeb;
        assert_eq!(app.use_embedded_web(), EmbeddedGeminiWeb::is_supported());
        assert_eq!(
            app.show_embedded_web_stage(),
            EmbeddedGeminiWeb::is_supported()
        );

        // Runtime WebView2 init error cleanly falls back to external browser UI
        app.embedded_web_error = Some("WebView2 missing".to_string());
        assert!(!app.use_embedded_web());
        assert!(!app.show_embedded_web_stage());
        app.embedded_web_error = None;

        // Screenshot mode keeps welcome/web-chat clean, and enables stage for embedded-web demo
        app.screenshot_mode = true;
        app.screenshot_embedded_web_demo = false;
        assert!(!app.use_embedded_web());
        assert!(!app.show_embedded_web_stage());

        app.screenshot_embedded_web_demo = true;
        assert!(!app.use_embedded_web());
        assert!(app.show_embedded_web_stage());
    }

    #[test]
    fn env_fallbacks_fill_missing_keys_without_overwriting_saved_ones() {
        use std::collections::HashMap;

        let env: HashMap<&str, &str> = HashMap::from([
            ("GEMINI_API_KEY", " AIzaEnvKey "),
            ("OPENAI_API_KEY", "sk-env-openai"),
            ("GEMINI_DOCK_LOCAL_BASE_URL", "http://127.0.0.1:8090/v1"),
            ("GEMINI_DOCK_LOCAL_MODEL", "env-model"),
        ]);
        let lookup = |k: &str| env.get(k).map(|v| v.to_string());

        // Fresh settings: env fills the keys and overrides endpoint/model.
        let mut fresh = AppSettings::default();
        let src = fresh.apply_env_fallbacks_with(lookup);
        assert!(src.gemini_api_key && src.local_api_key);
        assert_eq!(fresh.gemini_api_key.as_deref(), Some("AIzaEnvKey"));
        assert_eq!(fresh.local_api_key.as_deref(), Some("sk-env-openai"));
        assert_eq!(fresh.local_base_url, "http://127.0.0.1:8090/v1");
        assert_eq!(fresh.local_model, "env-model");

        // Saved keys always win over env.
        let mut saved = AppSettings {
            gemini_api_key: Some("saved-gemini".into()),
            local_api_key: Some("saved-local".into()),
            ..AppSettings::default()
        };
        let src2 = saved.apply_env_fallbacks_with(lookup);
        assert!(!src2.gemini_api_key && !src2.local_api_key);
        assert_eq!(saved.gemini_api_key.as_deref(), Some("saved-gemini"));
        assert_eq!(saved.local_api_key.as_deref(), Some("saved-local"));

        // Dedicated local key variable takes precedence when the generic one is absent.
        let mut only_local = AppSettings::default();
        let env2: HashMap<&str, &str> = HashMap::from([("GEMINI_DOCK_LOCAL_API_KEY", "dedicated")]);
        let src3 = only_local.apply_env_fallbacks_with(|k| env2.get(k).map(|v| v.to_string()));
        assert!(src3.local_api_key);
        assert_eq!(only_local.local_api_key.as_deref(), Some("dedicated"));
        assert!(!src3.gemini_api_key);
    }

    #[test]
    fn models_endpoint_matches_chat_completions_boundary_rules() {
        assert_eq!(
            resolve_models_endpoint("http://127.0.0.1:8090/v1"),
            "http://127.0.0.1:8090/v1/models"
        );
        assert_eq!(
            resolve_models_endpoint("http://127.0.0.1:11434"),
            "http://127.0.0.1:11434/v1/models"
        );
        assert_eq!(
            resolve_models_endpoint("https://generativelanguage.googleapis.com/v1beta/openai"),
            "https://generativelanguage.googleapis.com/v1beta/openai/models"
        );
        assert_eq!(
            resolve_models_endpoint("http://localhost:1234/v1/chat/completions"),
            "http://localhost:1234/v1/models"
        );
        assert_eq!(
            endpoint_path("http://127.0.0.1:8090/v1/models"),
            "/v1/models"
        );
        assert_eq!(endpoint_path("http://127.0.0.1:8090"), "/");
    }

    fn spawn_probe_mock(response: &'static str) -> (String, std::thread::JoinHandle<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind mock");
        let port = listener.local_addr().expect("addr").port();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buf = [0u8; 1024];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
            req
        });
        (format!("http://127.0.0.1:{port}/v1"), handle)
    }

    #[test]
    fn probe_local_openai_reports_keyless_empty_auth_failure_and_models_404() {
        let s = tr(Lang::En);

        // 200 OK -> reachable and the probe hits /v1/models with the base_url path.
        let (url, h) = spawn_probe_mock(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
        );
        let (ok, detail) = probe_local_openai(&url, None, s);
        let req = h.join().expect("mock joined");
        assert!(ok, "200 should be reachable: {detail}");
        assert!(req.starts_with("GET /v1/models HTTP/1.1"), "req: {req}");
        assert!(
            !req.to_ascii_lowercase().contains("authorization:"),
            "no Authorization header when key is absent: {req}"
        );

        // 401 -> reachable server, but the configured API key was rejected.
        let (url, h) = spawn_probe_mock(
            "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        let (ok, detail) = probe_local_openai(&url, Some("bad-key"), s);
        let req = h.join().expect("mock joined");
        assert!(!ok, "401 must not be reported as OK: {detail}");
        assert!(
            detail.contains(s.local_probe_auth_required),
            "auth hint expected: {detail}"
        );
        assert!(
            req.contains("Authorization: Bearer bad-key"),
            "probe must send the configured key: {req}"
        );

        // 404 on /v1/models still means the OpenAI-compatible server is up.
        let (url, h) = spawn_probe_mock(
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        let (ok, detail) = probe_local_openai(&url, None, s);
        let _ = h.join();
        assert!(ok, "404 /models should still be reachable: {detail}");
        assert!(detail.contains(s.local_probe_reachable));
    }
}
