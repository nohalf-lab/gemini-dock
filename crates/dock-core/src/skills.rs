use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
struct SkillFrontmatter {
    name: String,
    #[serde(default)]
    description: String,
}

/// Parsed `SKILL.md` entry ready for `@skill` / `/skill` autocomplete and prompt injection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillEntry {
    pub name: String,
    pub description: String,
    pub body: String,
    pub source_path: PathBuf,
    #[serde(default)]
    pub source: String,
}

impl SkillEntry {
    /// Returns the short source origin tag (`"Gemini"`, `"Antigravity"`, `"Claude"`, `"Agents"`, or `"Project"`).
    pub fn source_origin(&self) -> &str {
        if !self.source.is_empty() {
            &self.source
        } else {
            infer_skill_origin(&self.source_path)
        }
    }
}

fn infer_skill_origin(path: &Path) -> &'static str {
    let norm = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    if norm.contains("/.gemini-dock/") || norm.ends_with("/.gemini-dock/skills") {
        "Gemini Dock"
    } else if norm.contains("/.gemini/antigravity/")
        || norm.ends_with("/.gemini/antigravity/skills")
    {
        "Antigravity"
    } else if norm.contains("/.claude/") || norm.ends_with("/.claude/skills") {
        "Claude"
    } else if norm.contains("/.gemini/") || norm.ends_with("/.gemini/skills") {
        "Gemini"
    } else if norm.contains("/.agents/") || norm.ends_with("/.agents/skills") {
        "Agents"
    } else {
        "Project"
    }
}

/// Dedicated per-user skills folder (`~/.gemini-dock/skills`) that never pollutes git repos.
pub fn user_dock_skills_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".gemini-dock").join("skills"))
}

/// Dedicated per-user rules folder (`~/.gemini-dock/rules`) that never pollutes git repos.
pub fn user_dock_rules_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".gemini-dock").join("rules"))
}

fn sanitize_skill_slug(name: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() || lower == '_' {
            slug.push(lower);
            prev_dash = false;
        } else if (lower == '-' || lower.is_whitespace()) && !slug.is_empty() && !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    let cleaned = slug.trim_matches('-').to_string();
    if cleaned.is_empty() {
        "my-skill".to_string()
    } else {
        cleaned
    }
}

/// Creates a starter `<dir>/<slug>/SKILL.md` template if missing and returns its path.
pub fn create_starter_skill(dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    let slug = sanitize_skill_slug(name);
    let skill_dir = dir.join(&slug);
    std::fs::create_dir_all(&skill_dir)?;
    let skill_path = skill_dir.join("SKILL.md");
    if !skill_path.exists() {
        let template = format!(
            "---\nname: {slug}\ndescription: Custom reusable skill for Gemini Dock\n---\n\n\
             # {slug}\n\n\
             Describe the step-by-step instructions the assistant should follow \
             when this skill is enabled.\n"
        );
        std::fs::write(&skill_path, template)?;
    }
    Ok(skill_path)
}

/// Creates a starter `<dir>/AGENTS.md` rule template if missing and returns its path.
pub fn create_starter_rule(dir: &Path) -> std::io::Result<PathBuf> {
    create_named_rule(dir, "AGENTS.md")
}

fn sanitize_rule_filename(name: &str) -> String {
    let raw = name.trim();
    let leaf = Path::new(raw)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .trim();
    let mut cleaned = String::new();
    for ch in leaf.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            cleaned.push(ch);
        } else if ch.is_whitespace() {
            cleaned.push('-');
        }
    }
    let cleaned = cleaned.trim_matches(['.', '-']).to_string();
    if cleaned.is_empty() {
        "AGENTS.md".to_string()
    } else if cleaned.to_ascii_lowercase().ends_with(".md") {
        cleaned
    } else {
        format!("{cleaned}.md")
    }
}

/// Creates a named `<dir>/<filename>.md` rule template if missing and returns its path.
pub fn create_named_rule(dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let filename = sanitize_rule_filename(name);
    let rule_path = dir.join(&filename);
    if !rule_path.exists() {
        let heading = rule_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Agent Rules");
        let template = format!(
            "# {heading}\n\n\
             - Keep responses concise, accurate, and actionable.\n\
             - Follow the repository's existing conventions and tests.\n\
             - Explain key trade-offs before making large structural changes.\n"
        );
        std::fs::write(&rule_path, template)?;
    }
    Ok(rule_path)
}

fn canonical_path_inside_root(root: &Path, target: &Path) -> std::io::Result<(PathBuf, PathBuf)> {
    let canon_root = std::fs::canonicalize(root)?;
    let canon_target = std::fs::canonicalize(target)?;
    if !canon_target.starts_with(&canon_root) || canon_target == canon_root {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "refusing to access path outside dedicated ~/.gemini-dock directory",
        ));
    }
    Ok((canon_root, canon_target))
}

/// Returns `true` strictly when `path` exists inside `~/.gemini-dock/skills/`.
pub fn is_user_dock_skill_path(path: &Path) -> bool {
    let Some(root) = user_dock_skills_dir() else {
        return false;
    };
    canonical_path_inside_root(&root, path).is_ok()
}

/// Returns `true` strictly when `path` exists inside `~/.gemini-dock/rules/`.
pub fn is_user_dock_rule_path(path: &Path) -> bool {
    let Some(root) = user_dock_rules_dir() else {
        return false;
    };
    canonical_path_inside_root(&root, path).is_ok()
}

fn delete_skill_within(skills_root: &Path, skill_path: &Path) -> std::io::Result<()> {
    let (canon_root, canon_target) = canonical_path_inside_root(skills_root, skill_path)?;
    let rel = canon_target.strip_prefix(&canon_root).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "target is outside ~/.gemini-dock/skills",
        )
    })?;
    let comp_count = rel.components().count();

    if canon_target.is_file() {
        let is_skill_md = canon_target
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("SKILL.md"));
        if comp_count == 2 && is_skill_md {
            let parent = canon_target.parent().ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::PermissionDenied, "invalid skill parent")
            })?;
            if parent.starts_with(&canon_root) && parent != canon_root && !parent.is_symlink() {
                return std::fs::remove_dir_all(parent);
            }
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "refusing to delete parent outside ~/.gemini-dock/skills",
            ));
        }
        std::fs::remove_file(&canon_target)
    } else if canon_target.is_dir() && comp_count == 1 {
        std::fs::remove_dir_all(&canon_target)
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "refusing to delete unexpected skill path",
        ))
    }
}

fn delete_rule_within(rules_root: &Path, rule_path: &Path) -> std::io::Result<()> {
    let (_canon_root, canon_target) = canonical_path_inside_root(rules_root, rule_path)?;
    if !canon_target.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "refusing to delete non-file rule path",
        ));
    }
    std::fs::remove_file(&canon_target)
}

/// Safely deletes a user skill strictly inside `~/.gemini-dock/skills/`.
///
/// Canonicalizes both root and target before deletion so workspace repository files
/// or paths outside `~/.gemini-dock/skills/` are ALWAYS rejected.
pub fn delete_user_dock_skill(skill_path: &Path) -> std::io::Result<()> {
    let root = user_dock_skills_dir().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "user home directory unavailable",
        )
    })?;
    delete_skill_within(&root, skill_path)
}

/// Safely deletes a user rule file strictly inside `~/.gemini-dock/rules/`.
///
/// Canonicalizes both root and target before deletion so workspace repository files
/// or paths outside `~/.gemini-dock/rules/` are ALWAYS rejected.
pub fn delete_user_dock_rule(rule_path: &Path) -> std::io::Result<()> {
    let root = user_dock_rules_dir().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "user home directory unavailable",
        )
    })?;
    delete_rule_within(&root, rule_path)
}

fn infer_mcp_origin(path: &Path) -> &'static str {
    let norm = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    if norm.contains("/.gemini/antigravity/") {
        "Antigravity"
    } else if norm.ends_with("/.claude.json") || norm.contains("/.claude/") {
        "Claude"
    } else if norm.contains("/.gemini/") {
        "Gemini"
    } else {
        "Project"
    }
}

/// Scans global (`~/.gemini/antigravity/skills`, `~/.gemini/skills`, `~/.claude/skills`,
/// `~/.agents/skills`) and workspace (`.claude/skills`, `.gemini/skills`, `.agents/skills`,
/// `.agent/skills`, `skills/`) directories for `SKILL.md`.
#[derive(Debug, Default, Clone)]
pub struct SkillLoader {
    skills: Vec<SkillEntry>,
}

impl SkillLoader {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn skills(&self) -> &[SkillEntry] {
        &self.skills
    }

    /// Scans all standard global + workspace skill roots.
    pub fn scan_default_roots(&mut self, workspace_root: &Path, extra_dir: Option<&Path>) {
        let home = dirs::home_dir();
        self.scan_roots(home.as_deref(), workspace_root, extra_dir);
    }

    /// Scans global roots under `home_dir` and project roots under `workspace_root`.
    /// Workspace skills take precedence over global skills when names collide.
    pub fn scan_roots(
        &mut self,
        home_dir: Option<&Path>,
        workspace_root: &Path,
        extra_dir: Option<&Path>,
    ) {
        self.skills.clear();

        let mut roots: Vec<(PathBuf, &'static str)> = vec![
            (workspace_root.join(".claude").join("skills"), "Claude"),
            (workspace_root.join(".gemini").join("skills"), "Project"),
            (workspace_root.join(".agents").join("skills"), "Project"),
            (workspace_root.join(".agent").join("skills"), "Project"),
            (workspace_root.join("skills"), "Project"),
        ];
        if let Some(extra) = extra_dir {
            roots.push((extra.to_path_buf(), infer_skill_origin(extra)));
        }
        if let Some(home) = home_dir {
            roots.push((home.join(".gemini-dock").join("skills"), "Gemini Dock"));
            roots.push((
                home.join(".gemini").join("antigravity").join("skills"),
                "Antigravity",
            ));
            roots.push((home.join(".gemini").join("skills"), "Gemini"));
            roots.push((home.join(".claude").join("skills"), "Claude"));
            roots.push((home.join(".agents").join("skills"), "Agents"));
        }

        for (root, origin) in roots {
            self.scan_directory_with_origin(&root, origin);
        }
        self.skills.sort_by(|a, b| a.name.cmp(&b.name));
        self.skills.dedup_by(|a, b| a.name == b.name);
    }

    /// Loads `SKILL.md` files under `dir`, inferring the source origin from `dir`.
    pub fn scan_directory(&mut self, dir: &Path) {
        self.scan_directory_with_origin(dir, infer_skill_origin(dir));
    }

    /// Loads `SKILL.md` files under `dir` and tags them with `origin`.
    pub fn scan_directory_with_origin(&mut self, dir: &Path, origin: &str) {
        if !dir.is_dir() {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let skill_file = path.join("SKILL.md");
                if skill_file.is_file() {
                    if let Some(mut parsed) = Self::parse_skill_file(&skill_file) {
                        parsed.source = origin.to_string();
                        self.skills.push(parsed);
                    }
                }
            } else if path
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("SKILL.md"))
            {
                if let Some(mut parsed) = Self::parse_skill_file(&path) {
                    parsed.source = origin.to_string();
                    self.skills.push(parsed);
                }
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("md"))
            {
                if let Some(mut parsed) = Self::parse_skill_file(&path)
                    .or_else(|| Self::parse_plain_markdown_skill(&path))
                {
                    parsed.source = origin.to_string();
                    self.skills.push(parsed);
                }
            }
        }
    }

    fn parse_plain_markdown_skill(path: &Path) -> Option<SkillEntry> {
        let raw = std::fs::read_to_string(path).ok()?;
        let stripped = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
        let body = stripped.replace("\r\n", "\n").trim().to_string();
        if body.is_empty() {
            return None;
        }
        let stem = path.file_stem()?.to_str()?.trim();
        if stem.is_empty() {
            return None;
        }
        let description = body
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with('#'))
            .unwrap_or("Custom Markdown skill")
            .chars()
            .take(120)
            .collect();
        Some(SkillEntry {
            name: stem.to_string(),
            description,
            body,
            source: infer_skill_origin(path).to_string(),
            source_path: path.to_path_buf(),
        })
    }

    pub fn parse_skill_file(path: &Path) -> Option<SkillEntry> {
        let raw = std::fs::read_to_string(path).ok()?;
        Self::parse_skill_str(&raw, path)
    }

    pub fn parse_skill_str(raw: &str, source_path: &Path) -> Option<SkillEntry> {
        let stripped = raw.strip_prefix('\u{feff}').unwrap_or(raw);
        let normalized = stripped.replace("\r\n", "\n");
        let rest = normalized.strip_prefix("---\n")?;
        let end_idx = rest.find("\n---")?;
        let yaml_block = &rest[..end_idx];
        let body = rest[end_idx + 4..].trim().to_string();

        let fm: SkillFrontmatter = serde_yaml::from_str(yaml_block).ok()?;
        let name = fm.name.trim().to_string();
        if name.is_empty() {
            return None;
        }
        Some(SkillEntry {
            name,
            description: fm.description.trim().to_string(),
            body,
            source: infer_skill_origin(source_path).to_string(),
            source_path: source_path.to_path_buf(),
        })
    }

    /// Returns matching skills for `@prefix` or `/prefix` autocomplete.
    pub fn suggest(&self, query: &str) -> Vec<&SkillEntry> {
        let q = query.trim_start_matches(['/', '@']).to_ascii_lowercase();
        self.skills
            .iter()
            .filter(|s| {
                q.is_empty()
                    || s.name.to_ascii_lowercase().contains(&q)
                    || s.description.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }

    /// Injects a selected skill's instructions ahead of the user prompt.
    pub fn inject_skill(&self, skill_name: &str, user_prompt: &str) -> Option<String> {
        let entry = self
            .skills
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(skill_name))?;
        Some(format!(
            "[Active Skill: {}]\n{}\n\n[User Request]\n{}",
            entry.name, entry.body, user_prompt
        ))
    }
}

/// Discovered MCP server entry parsed read-only from Gemini, Antigravity, Claude, or workspace JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerEntry {
    pub name: String,
    pub transport: String,
    pub source_path: PathBuf,
    pub enabled: bool,
    #[serde(default)]
    pub source: String,
}

impl McpServerEntry {
    /// Returns the short source origin tag (`"Gemini"`, `"Antigravity"`, `"Claude"`, or `"Project"`).
    pub fn source_origin(&self) -> &str {
        if !self.source.is_empty() {
            &self.source
        } else {
            infer_mcp_origin(&self.source_path)
        }
    }
}

/// Auto-discovers MCP server configurations read-only from Gemini, Antigravity, Claude, and workspace JSON files.
#[derive(Debug, Default, Clone)]
pub struct McpRegistry {
    pub servers: Vec<McpServerEntry>,
}

impl McpRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scan_default_configs(&mut self, workspace_root: &Path) {
        let home = dirs::home_dir();
        self.scan_configs(home.as_deref(), workspace_root);
    }

    /// Scans workspace and global MCP configs read-only (never fails on missing or malformed JSON).
    pub fn scan_configs(&mut self, home_dir: Option<&Path>, workspace_root: &Path) {
        self.servers.clear();
        let mut candidates: Vec<(PathBuf, &'static str)> = vec![
            (workspace_root.join(".mcp.json"), "Project"),
            (
                workspace_root.join(".gemini").join("mcp_config.json"),
                "Project",
            ),
            (workspace_root.join("mcp_config.json"), "Project"),
        ];
        if let Some(home) = home_dir {
            candidates.push((
                home.join(".gemini")
                    .join("antigravity")
                    .join("mcp_config.json"),
                "Antigravity",
            ));
            candidates.push((home.join(".gemini").join("mcp_config.json"), "Gemini"));
            candidates.push((home.join(".gemini").join("settings.json"), "Gemini"));
            candidates.push((home.join(".claude.json"), "Claude"));
        }

        for (path, origin) in candidates {
            if path.is_file() {
                self.parse_config_file_with_origin(&path, origin);
            }
        }
        self.servers.sort_by(|a, b| a.name.cmp(&b.name));
        self.servers.dedup_by(|a, b| a.name == b.name);
    }

    pub fn parse_config_file(&mut self, path: &Path) {
        self.parse_config_file_with_origin(path, infer_mcp_origin(path));
    }

    pub fn parse_config_file_with_origin(&mut self, path: &Path, origin: &str) {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else {
            return;
        };
        let Some(servers_obj) = json.get("mcpServers").and_then(|v| v.as_object()) else {
            return;
        };
        for (name, val) in servers_obj {
            let transport = if let Some(cmd) = val.get("command").and_then(|v| v.as_str()) {
                format!("stdio: {cmd}")
            } else if let Some(url) = val
                .get("serverUrl")
                .or_else(|| val.get("url"))
                .and_then(|v| v.as_str())
            {
                format!("http: {url}")
            } else {
                "configured".to_string()
            };
            let disabled = val
                .get("disabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            self.servers.push(McpServerEntry {
                name: name.clone(),
                transport,
                source_path: path.to_path_buf(),
                enabled: !disabled,
                source: origin.to_string(),
            });
        }
    }
}

/// Maximum byte length read from any single project/global rule file (`16 KiB`).
pub const MAX_AGENT_RULE_BYTES: usize = 16 * 1024;

const TRUNCATED_SUFFIX: &str = "\n...[truncated]";

/// Discovered workspace or global instruction file (`AGENTS.md`, `GEMINI.md`, `CLAUDE.md`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRuleEntry {
    pub filename: String,
    pub path: PathBuf,
    pub source: String,
    pub content: String,
}

fn read_utf8_capped(path: &Path, max_bytes: usize) -> Option<String> {
    use std::io::Read;

    let file = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    let limit = (max_bytes as u64).saturating_add(4);
    file.take(limit).read_to_end(&mut buf).ok()?;

    let truncated = buf.len() > max_bytes;
    let raw = match std::str::from_utf8(&buf) {
        Ok(s) => s,
        Err(err) => {
            let valid = err.valid_up_to();
            if valid + 4 < buf.len() {
                return None;
            }
            std::str::from_utf8(&buf[..valid]).ok()?
        }
    };

    let stripped = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let normalized = stripped.replace("\r\n", "\n");
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return None;
    }

    if !truncated && trimmed.len() <= max_bytes {
        return Some(trimmed.to_string());
    }

    let cap = max_bytes.saturating_sub(TRUNCATED_SUFFIX.len());
    let mut end = cap.min(trimmed.len());
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = trimmed[..end].trim_end().to_string();
    out.push_str(TRUNCATED_SUFFIX);
    Some(out)
}

/// Discovers project and global agent instruction files read-only.
///
/// Scans workspace `AGENTS.md`, `AGENT.md`, `GEMINI.md`, `CLAUDE.md`, `.gemini/GEMINI.md`,
/// `.claude/CLAUDE.md`, plus global `~/.gemini/GEMINI.md`, `~/.claude/CLAUDE.md`, and
/// `~/.agents/AGENTS.md`. Each file is capped safely at 16 KiB on a UTF-8 boundary.
pub fn discover_agent_rules(workspace_root: &Path, home_dir: Option<&Path>) -> Vec<AgentRuleEntry> {
    let ws_gemini = workspace_root.join(".gemini").join("GEMINI.md");
    let ws_claude = workspace_root.join(".claude").join("CLAUDE.md");
    let mut candidates: Vec<(String, PathBuf, &'static str)> = vec![
        (
            "AGENTS.md".to_string(),
            workspace_root.join("AGENTS.md"),
            "Project",
        ),
        (
            "AGENT.md".to_string(),
            workspace_root.join("AGENT.md"),
            "Project",
        ),
        (
            "GEMINI.md".to_string(),
            workspace_root.join("GEMINI.md"),
            "Project",
        ),
        (
            "CLAUDE.md".to_string(),
            workspace_root.join("CLAUDE.md"),
            "Project",
        ),
        (".gemini/GEMINI.md".to_string(), ws_gemini, "Project"),
        (".claude/CLAUDE.md".to_string(), ws_claude, "Project"),
    ];

    if let Some(home) = home_dir {
        let dock_rules_dir = home.join(".gemini-dock").join("rules");
        if let Ok(entries) = std::fs::read_dir(&dock_rules_dir) {
            let mut md_files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("md"))
                })
                .collect();
            md_files.sort();
            for path in md_files {
                if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                    candidates.push((fname.to_string(), path, "Gemini Dock"));
                }
            }
        }
        let g_gemini = home.join(".gemini").join("GEMINI.md");
        let g_claude = home.join(".claude").join("CLAUDE.md");
        let g_agents = home.join(".agents").join("AGENTS.md");
        candidates.push(("GEMINI.md".to_string(), g_gemini, "Gemini"));
        candidates.push(("CLAUDE.md".to_string(), g_claude, "Claude"));
        candidates.push(("AGENTS.md".to_string(), g_agents, "Agents"));
    }

    let mut seen = std::collections::HashSet::new();
    let mut rules = Vec::new();
    for (filename, path, source) in candidates {
        if !path.is_file() {
            continue;
        }
        let dedup_key = path.canonicalize().unwrap_or_else(|_| path.clone());
        if !seen.insert(dedup_key) {
            continue;
        }
        if let Some(content) = read_utf8_capped(&path, MAX_AGENT_RULE_BYTES) {
            rules.push(AgentRuleEntry {
                filename,
                path,
                source: source.to_string(),
                content,
            });
        }
    }
    rules
}

/// Formats enabled project/global rule files and active skills into a single system context block.
/// Returns an empty `String` if neither rules nor skills contain active instructions.
pub fn format_active_context(rules: &[AgentRuleEntry], active_skills: &[&SkillEntry]) -> String {
    let mut sections: Vec<String> = Vec::new();
    for rule in rules {
        let body = rule.content.trim();
        if body.is_empty() {
            continue;
        }
        let entry = format!("## Rule: {} ({})\n{}", rule.filename, rule.source, body);
        sections.push(entry);
    }
    for skill in active_skills {
        let body = if skill.body.trim().is_empty() {
            skill.description.trim()
        } else {
            skill.body.trim()
        };
        if body.is_empty() {
            continue;
        }
        let origin = skill.source_origin();
        let entry = format!("## Skill: {} ({})\n{}", skill.name, origin, body);
        sections.push(entry);
    }
    if sections.is_empty() {
        return String::new();
    }
    format!("[PROJECT RULES & SKILLS]\n\n{}", sections.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn write_skill(root: &Path, rel_dir: &[&str], name: &str, desc: &str) {
        let mut dir = root.to_path_buf();
        for seg in rel_dir {
            dir.push(seg);
        }
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: {desc}\n---\nInstructions for {name}.\n"),
        )
        .expect("write skill");
    }

    #[test]
    fn parses_yaml_frontmatter_and_mcp_config() {
        let dir = tempdir().expect("tempdir");
        write_skill(
            dir.path(),
            &[".gemini", "skills", "rust-review"],
            "rust-review",
            "Strict Rust review",
        );

        let mut loader = SkillLoader::new();
        loader.scan_roots(None, dir.path(), None);
        let hits = loader.suggest("@rust");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].source_origin(), "Project");

        let mcp_path = dir.path().join("mcp_config.json");
        std::fs::write(
            &mcp_path,
            r#"{"mcpServers":{"github":{"command":"npx","args":["-y","@modelcontextprotocol/server-github"]},"local-http":{"url":"http://127.0.0.1:9000"}}}"#,
        )
        .expect("write mcp");

        let mut mcp = McpRegistry::new();
        mcp.scan_configs(None, dir.path());
        assert!(mcp
            .servers
            .iter()
            .any(|s| s.name == "github" && s.source_origin() == "Project"));
        assert!(mcp
            .servers
            .iter()
            .any(|s| s.name == "local-http" && s.source_origin() == "Project"));
    }

    #[test]
    fn unified_bridge_scans_all_origins_and_tags_sources() {
        let fake_home = tempdir().expect("home");
        let fake_ws = tempdir().expect("ws");

        write_skill(
            fake_home.path(),
            &[".gemini", "antigravity", "skills", "agy-plan"],
            "agy-plan",
            "Antigravity planner",
        );
        write_skill(
            fake_home.path(),
            &[".gemini", "skills", "gem-lint"],
            "gem-lint",
            "Gemini linter",
        );
        write_skill(
            fake_home.path(),
            &[".claude", "skills", "claude-global"],
            "claude-global",
            "Claude global skill",
        );
        write_skill(
            fake_home.path(),
            &[".agents", "skills", "agents-shared"],
            "agents-shared",
            "Shared agents skill",
        );
        write_skill(
            fake_ws.path(),
            &[".claude", "skills", "claude-ws"],
            "claude-ws",
            "Workspace Claude skill",
        );
        write_skill(
            fake_ws.path(),
            &[".gemini", "skills", "proj-helper"],
            "proj-helper",
            "Project skill",
        );

        let mut loader = SkillLoader::new();
        loader.scan_roots(Some(fake_home.path()), fake_ws.path(), None);

        let find_origin = |name: &str| {
            loader
                .skills()
                .iter()
                .find(|s| s.name == name)
                .map(|s| s.source_origin().to_string())
        };
        assert_eq!(find_origin("agy-plan").as_deref(), Some("Antigravity"));
        assert_eq!(find_origin("gem-lint").as_deref(), Some("Gemini"));
        assert_eq!(find_origin("claude-global").as_deref(), Some("Claude"));
        assert_eq!(find_origin("agents-shared").as_deref(), Some("Agents"));
        assert_eq!(find_origin("claude-ws").as_deref(), Some("Claude"));
        assert_eq!(find_origin("proj-helper").as_deref(), Some("Project"));

        // Verify slash prefix also works in suggest()
        assert_eq!(loader.suggest("/agy").len(), 1);
    }

    #[test]
    fn unified_mcp_bridge_reads_antigravity_claude_project_and_ignores_malformed() {
        let fake_home = tempdir().expect("home");
        let fake_ws = tempdir().expect("ws");

        let agy_dir = fake_home.path().join(".gemini").join("antigravity");
        std::fs::create_dir_all(&agy_dir).expect("mkdir agy");
        std::fs::write(
            agy_dir.join("mcp_config.json"),
            r#"{"mcpServers":{"agy-docs":{"serverUrl":"https://docs.example.com/mcp"}}}"#,
        )
        .expect("write agy mcp");

        std::fs::write(
            fake_home.path().join(".claude.json"),
            r#"{"mcpServers":{"claude-fs":{"command":"npx","args":["@mcp/fs"]}}}"#,
        )
        .expect("write claude mcp");

        std::fs::write(
            fake_ws.path().join(".mcp.json"),
            r#"{"mcpServers":{"ws-db":{"command":"uvx","args":["mcp-sqlite"]}}}"#,
        )
        .expect("write ws mcp");

        // Malformed JSON should be safely ignored
        std::fs::write(
            fake_home.path().join(".gemini").join("settings.json"),
            "{ not valid json",
        )
        .expect("write malformed");

        let mut mcp = McpRegistry::new();
        mcp.scan_configs(Some(fake_home.path()), fake_ws.path());

        let find_mcp = |name: &str| {
            mcp.servers
                .iter()
                .find(|s| s.name == name)
                .map(|s| s.source_origin().to_string())
        };
        assert_eq!(find_mcp("agy-docs").as_deref(), Some("Antigravity"));
        assert_eq!(find_mcp("claude-fs").as_deref(), Some("Claude"));
        assert_eq!(find_mcp("ws-db").as_deref(), Some("Project"));
    }

    #[test]
    fn discovers_workspace_and_global_agent_rules_with_utf8_cap() {
        let fake_home = tempdir().expect("home");
        let fake_ws = tempdir().expect("ws");
        let ws = fake_ws.path();
        let home = fake_home.path();

        std::fs::write(ws.join("AGENTS.md"), "Use Rust 2021.\n").expect("write");
        std::fs::write(ws.join("GEMINI.md"), "Follow Gemini.\n").expect("write");
        std::fs::write(ws.join("CLAUDE.md"), "Keep diffs small.\n").expect("write");
        // Empty file must be skipped.
        std::fs::write(ws.join("AGENT.md"), "   \n\t ").expect("write");

        let ws_gemini = ws.join(".gemini");
        std::fs::create_dir_all(&ws_gemini).expect("mkdir ws .gemini");
        let huge_korean = "규칙".repeat(5_000); // 30,000 bytes > 16 KiB
        std::fs::write(ws_gemini.join("GEMINI.md"), &huge_korean).expect("write");

        let home_claude = home.join(".claude");
        std::fs::create_dir_all(&home_claude).expect("mkdir home .claude");
        std::fs::write(home_claude.join("CLAUDE.md"), "Global Claude.\n").expect("write");

        let home_agents = home.join(".agents");
        std::fs::create_dir_all(&home_agents).expect("mkdir home .agents");
        std::fs::write(home_agents.join("AGENTS.md"), "Global Agents.\n").expect("write");

        let rules = discover_agent_rules(ws, Some(home));
        assert_eq!(rules.len(), 6);
        let has_rule =
            |name: &str, src: &str| rules.iter().any(|r| r.filename == name && r.source == src);
        assert!(has_rule("AGENTS.md", "Project"));
        assert!(has_rule("GEMINI.md", "Project"));
        assert!(has_rule("CLAUDE.md", "Project"));
        assert!(has_rule("CLAUDE.md", "Claude"));
        assert!(has_rule("AGENTS.md", "Agents"));

        let capped = rules
            .iter()
            .find(|r| r.filename == ".gemini/GEMINI.md")
            .expect("capped rule present");
        assert!(capped.content.len() <= MAX_AGENT_RULE_BYTES);
        assert!(capped.content.ends_with("...[truncated]"));
    }

    #[test]
    fn format_active_context_includes_rules_and_skills_or_empty() {
        assert!(format_active_context(&[], &[]).is_empty());

        let rule = AgentRuleEntry {
            filename: "AGENTS.md".to_string(),
            path: PathBuf::from("AGENTS.md"),
            source: "Project".to_string(),
            content: "Always run cargo test.".to_string(),
        };
        let skill = SkillEntry {
            name: "rust-review".to_string(),
            description: "Strict Rust review".to_string(),
            body: "Check ownership and clippy warnings.".to_string(),
            source_path: PathBuf::from(".gemini/skills/rust-review/SKILL.md"),
            source: "Project".to_string(),
        };

        let formatted = format_active_context(&[rule], &[&skill]);
        assert!(formatted.starts_with("[PROJECT RULES & SKILLS]"));
        assert!(formatted.contains("AGENTS.md (Project)"));
        assert!(formatted.contains("Always run cargo test."));
        assert!(formatted.contains("rust-review (Project)"));
        assert!(formatted.contains("Check ownership and clippy warnings."));
    }

    #[test]
    fn strips_utf8_bom_and_discovers_dedicated_dock_skills_and_rules() {
        let fake_home = tempdir().expect("home");
        let fake_ws = tempdir().expect("ws");

        // Windows Notepad / PowerShell UTF-8 BOM frontmatter must parse cleanly.
        let bom_raw = concat!(
            "\u{feff}---\r\n",
            "name: bom-skill\r\n",
            "description: Saved on Windows\r\n",
            "---\r\n",
            "Body text\r\n",
        );
        let parsed = SkillLoader::parse_skill_str(bom_raw, Path::new("SKILL.md"))
            .expect("BOM SKILL.md parses");
        assert_eq!(parsed.name, "bom-skill");
        assert_eq!(parsed.description, "Saved on Windows");

        // Dedicated ~/.gemini-dock/skills and ~/.gemini-dock/rules creation & discovery.
        let dock_skills = fake_home.path().join(".gemini-dock").join("skills");
        let dock_rules = fake_home.path().join(".gemini-dock").join("rules");

        let created_skill =
            create_starter_skill(&dock_skills, "Code Review Helper").expect("create skill");
        assert!(created_skill.is_file());
        let created_rule = create_starter_rule(&dock_rules).expect("create rule");
        assert!(created_rule.is_file());
        std::fs::write(
            dock_rules.join("style.md"),
            "\u{feff}Always prefer clarity.\n",
        )
        .expect("write extra rule");

        let mut loader = SkillLoader::new();
        loader.scan_roots(Some(fake_home.path()), fake_ws.path(), None);
        assert!(loader
            .skills()
            .iter()
            .any(|s| s.name == "code-review-helper" && s.source_origin() == "Gemini Dock"));

        let rules = discover_agent_rules(fake_ws.path(), Some(fake_home.path()));
        assert!(rules
            .iter()
            .any(|r| r.filename == "AGENTS.md" && r.source == "Gemini Dock"));
        assert!(rules
            .iter()
            .any(|r| r.filename == "style.md" && r.content == "Always prefer clarity."));
    }

    #[test]
    fn safe_delete_removes_dock_skills_and_rules_and_rejects_outside_paths() {
        let fake_home = tempdir().expect("home");
        let fake_ws = tempdir().expect("ws");

        let dock_skills = fake_home.path().join(".gemini-dock").join("skills");
        let dock_rules = fake_home.path().join(".gemini-dock").join("rules");

        // 1. Folder-based skill (<skills>/<slug>/SKILL.md) removes <slug> directory cleanly.
        let nested_skill =
            create_starter_skill(&dock_skills, "code-review").expect("create nested skill");
        let nested_dir = nested_skill.parent().expect("skill dir").to_path_buf();
        assert!(nested_dir.is_dir());
        delete_skill_within(&dock_skills, &nested_skill).expect("delete nested skill");
        assert!(!nested_dir.exists());

        // 2. Standalone markdown skill (<skills>/<file>.md) removes only that file.
        let standalone_skill = dock_skills.join("quick-tip.md");
        std::fs::write(&standalone_skill, "Always write tests.\n").expect("write standalone");
        delete_skill_within(&dock_skills, &standalone_skill).expect("delete standalone skill");
        assert!(!standalone_skill.exists());
        assert!(dock_skills.is_dir());

        // 3. Workspace skill outside dock_skills MUST be rejected and untouched.
        let ws_skills = fake_ws.path().join(".gemini").join("skills");
        let ws_skill = create_starter_skill(&ws_skills, "repo-skill").expect("ws skill");
        let err = delete_skill_within(&dock_skills, &ws_skill)
            .expect_err("outside skill must be rejected");
        assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(ws_skill.is_file());

        // Traversal attempt (dock_skills/../rules/...) MUST also be rejected.
        let named_rule = create_named_rule(&dock_rules, "rust-style").expect("create named rule");
        assert_eq!(
            named_rule.file_name().and_then(|n| n.to_str()),
            Some("rust-style.md")
        );
        let traversal = dock_skills.join("..").join("rules").join("rust-style.md");
        let trav_err = delete_skill_within(&dock_skills, &traversal)
            .expect_err("traversal outside skills root must be rejected");
        assert_eq!(trav_err.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(named_rule.is_file());

        // 4. Deleting dock_skills root itself MUST be rejected.
        let root_err = delete_skill_within(&dock_skills, &dock_skills)
            .expect_err("deleting root dir must be rejected");
        assert_eq!(root_err.kind(), std::io::ErrorKind::PermissionDenied);

        // 5. Deleting a rule inside dock_rules succeeds; deleting workspace AGENTS.md fails.
        delete_rule_within(&dock_rules, &named_rule).expect("delete dock rule");
        assert!(!named_rule.exists());

        let ws_rule = fake_ws.path().join("AGENTS.md");
        std::fs::write(&ws_rule, "Do not delete me.\n").expect("write ws rule");
        let rule_err =
            delete_rule_within(&dock_rules, &ws_rule).expect_err("outside rule must be rejected");
        assert_eq!(rule_err.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(ws_rule.is_file());

        // 6. Named rule strips traversal components safely into dock_rules.
        let sanitized = create_named_rule(&dock_rules, "../../sneaky").expect("sanitized rule");
        assert_eq!(sanitized.parent(), Some(dock_rules.as_path()));
        assert_eq!(
            sanitized.file_name().and_then(|n| n.to_str()),
            Some("sneaky.md")
        );
    }
}
