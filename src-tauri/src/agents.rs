use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs::{self, OpenOptions};
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};
use uuid::Uuid;

const APP_IDENTIFIER: &str = "com.questnote.desktop";
pub const AGENTS_FILENAME: &str = "questnote-agents.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSession {
    pub id: String,
    pub agent: String,
    #[serde(default)]
    pub workspace: String,
    #[serde(default)]
    pub cwd: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default = "default_running_status")]
    pub status: String, // "running" | "needs_input" | "done" | "error"
    #[serde(default)]
    pub task_id: Option<String>,
    pub started_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub finished_at: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentBoardData {
    #[serde(default = "default_version")]
    pub version: i64,
    #[serde(default)]
    pub sessions: Vec<AgentSession>,
}

impl Default for AgentBoardData {
    fn default() -> Self {
        Self {
            version: 1,
            sessions: Vec::new(),
        }
    }
}

fn default_version() -> i64 {
    1
}

fn default_running_status() -> String {
    "running".to_string()
}

fn now_iso_utc() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn create_session_id() -> String {
    let raw = Uuid::new_v4().to_string();
    format!("sess_{}", &raw[..8])
}

pub fn normalize_status(raw: &str) -> &'static str {
    match raw.trim().to_lowercase().as_str() {
        "running" | "start" | "working" | "busy" => "running",
        "needs_input" | "wait" | "waiting" | "attention" | "input" | "notification" => {
            "needs_input"
        }
        "done" | "completed" | "complete" | "finish" | "finished" | "stop" => "done",
        "error" | "failed" | "fail" => "error",
        _ => "running",
    }
}

pub fn normalize_agent_name(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "claude" | "claude-code" | "claudecode" | "claude code" => "Claude Code".into(),
        "codex" | "openai-codex" | "chatgpt" => "Codex".into(),
        "antigravity" | "agy" => "Antigravity".into(),
        "cursor" => "Cursor".into(),
        other if other.is_empty() => "AI Agent".into(),
        _ => raw.trim().to_string(),
    }
}

pub fn clean_snippet(raw: &str, max_chars: usize) -> String {
    let collapsed = raw
        .replace(['\r', '\n', '\t'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = collapsed.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let clipped: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{clipped}…")
    }
}

pub fn workspace_name_from_cwd(cwd: &str) -> String {
    let trimmed = cwd.trim().trim_end_matches(['\\', '/']);
    if trimmed.is_empty() {
        return String::new();
    }
    Path::new(trimmed)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| trimmed.to_string())
}

/// Resolves local machine `questnote-agents.json` path:
/// 1. `QUESTNOTE_AGENTS_DIR` / `QUESTNOTE_DATA_DIR` env (for tests)
/// 2. `<exeDir>/data/questnote-agents.json` (installed portable data dir)
/// 3. `<appDataDir>/questnote-agents.json` (dev fallback)
pub fn resolve_agents_path() -> PathBuf {
    for env_key in ["QUESTNOTE_AGENTS_DIR", "QUESTNOTE_DATA_DIR"] {
        if let Ok(val) = std::env::var(env_key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join(AGENTS_FILENAME);
            }
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let portable_data = exe_dir.join("data");
            if portable_data.is_dir() {
                return portable_data.join(AGENTS_FILENAME);
            }
        }
    }

    if let Ok(override_dir) = std::env::var("QUESTNOTE_APPDATA_DIR") {
        if !override_dir.trim().is_empty() {
            return PathBuf::from(override_dir.trim()).join(AGENTS_FILENAME);
        }
    }

    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_IDENTIFIER)
        .join(AGENTS_FILENAME)
}

struct FileLockGuard {
    path: PathBuf,
}

impl Drop for FileLockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn acquire_lock(data_path: &Path) -> Result<FileLockGuard, String> {
    if let Some(parent) = data_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create agents dir: {e}"))?;
    }
    let lock_path = data_path.with_file_name(format!("{AGENTS_FILENAME}.lock"));

    for _ in 0..40 {
        match OpenOptions::new().write(true).create_new(true).open(&lock_path) {
            Ok(_) => return Ok(FileLockGuard { path: lock_path }),
            Err(_) => {
                // Clean up stale lock older than 5 seconds
                if let Ok(meta) = fs::metadata(&lock_path) {
                    if let Ok(modified) = meta.modified() {
                        if SystemTime::now()
                            .duration_since(modified)
                            .unwrap_or_default()
                            > Duration::from_secs(5)
                        {
                            let _ = fs::remove_file(&lock_path);
                            continue;
                        }
                    }
                }
                thread::sleep(Duration::from_millis(25));
            }
        }
    }
    Err("Timed out waiting for questnote-agents.json lock".into())
}

fn read_board_unlocked(path: &Path) -> AgentBoardData {
    if !path.exists() {
        return AgentBoardData::default();
    }
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<AgentBoardData>(&text).unwrap_or_default(),
        Err(_) => AgentBoardData::default(),
    }
}

fn write_board_atomic_unlocked(path: &Path, board: &AgentBoardData) -> Result<String, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {e}"))?;
    }
    let tmp_path = path.with_file_name(format!("{}.{}.tmp", AGENTS_FILENAME, std::process::id()));
    let serialized = serde_json::to_string_pretty(board)
        .map_err(|e| format!("Failed to serialize agents JSON: {e}"))?;
    fs::write(&tmp_path, &serialized).map_err(|e| format!("Failed to write temp file: {e}"))?;

    let mut last_err = String::new();
    for attempt in 0..5u64 {
        match fs::rename(&tmp_path, path) {
            Ok(()) => return Ok(serialized),
            Err(e) => {
                last_err = e.to_string();
                thread::sleep(Duration::from_millis(40 * (attempt + 1)));
            }
        }
    }
    let _ = fs::remove_file(&tmp_path);
    Err(format!("Failed to atomically replace agents file: {last_err}"))
}

pub fn load_board_json() -> Result<String, String> {
    let path = resolve_agents_path();
    let board = read_board_unlocked(&path);
    serde_json::to_string(&board).map_err(|e| format!("Serialize error: {e}"))
}

pub struct UpsertSessionInput {
    pub id: Option<String>,
    pub agent: String,
    pub workspace: Option<String>,
    pub cwd: Option<String>,
    pub title: Option<String>,
    pub summary: Option<String>,
    pub status: String,
    pub task_id: Option<String>,
    pub reconcile_running_by_cwd: bool,
}

pub fn upsert_session(input: UpsertSessionInput) -> Result<(AgentSession, String), String> {
    let path = resolve_agents_path();
    let _lock = acquire_lock(&path)?;
    let mut board = read_board_unlocked(&path);

    let now = now_iso_utc();
    let agent_name = normalize_agent_name(&input.agent);
    let status = normalize_status(&input.status).to_string();
    let cwd = input.cwd.unwrap_or_default().trim().to_string();
    let workspace = input
        .workspace
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| workspace_name_from_cwd(&cwd));

    let incoming_id = input
        .id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    // Find existing session by exact ID first
    let mut existing_idx = incoming_id
        .as_deref()
        .and_then(|id| board.sessions.iter().position(|s| s.id == id));

    // Smart reconciliation: e.g. Codex started via MCP (`sess_xxx`) and later finishes via `notify` hook (`thread-id`) in same cwd
    if existing_idx.is_none() && input.reconcile_running_by_cwd && !cwd.is_empty() {
        existing_idx = board.sessions.iter().position(|s| {
            s.agent.eq_ignore_ascii_case(&agent_name)
                && s.status == "running"
                && s.id.starts_with("sess_")
                && s.cwd.eq_ignore_ascii_case(&cwd)
        });
    }

    let final_session = if let Some(idx) = existing_idx {
        let sess = &mut board.sessions[idx];
        if let Some(ref real_id) = incoming_id {
            if sess.id.starts_with("sess_") && !real_id.starts_with("sess_") {
                sess.id = real_id.clone();
            }
        }
        if !workspace.is_empty() {
            sess.workspace = workspace;
        }
        if !cwd.is_empty() {
            sess.cwd = cwd;
        }
        if let Some(t) = input.title.map(|s| clean_snippet(&s, 64)).filter(|s| !s.is_empty()) {
            sess.title = t;
        }
        if let Some(sum) = input.summary.map(|s| clean_snippet(&s, 140)) {
            if !sum.is_empty() {
                sess.summary = sum;
            }
        }
        if input.task_id.is_some() {
            sess.task_id = input.task_id;
        }
        if status == "running" && sess.status != "running" {
            // Re-activated conversation turn -> refresh start/finished timestamps
            sess.started_at = now.clone();
            sess.finished_at = None;
        } else if status == "done" || status == "error" {
            sess.finished_at = Some(now.clone());
        } else if status == "needs_input" {
            sess.finished_at = None;
        }
        sess.status = status;
        sess.updated_at = now;
        sess.clone()
    } else {
        let id = incoming_id.unwrap_or_else(create_session_id);
        let title = input
            .title
            .map(|s| clean_snippet(&s, 64))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if !workspace.is_empty() {
                    format!("{workspace} 会话任务")
                } else {
                    format!("{agent_name} 对话任务")
                }
            });
        let summary = input
            .summary
            .map(|s| clean_snippet(&s, 140))
            .unwrap_or_default();
        let finished_at = if status == "done" || status == "error" {
            Some(now.clone())
        } else {
            None
        };
        let sess = AgentSession {
            id,
            agent: agent_name,
            workspace,
            cwd,
            title,
            summary,
            status,
            task_id: input.task_id,
            started_at: now.clone(),
            updated_at: now,
            finished_at,
        };
        board.sessions.insert(0, sess.clone());
        // Cap total retained sessions to keep HUD crisp
        if board.sessions.len() > 30 {
            board.sessions.truncate(30);
        }
        sess
    };

    let serialized = write_board_atomic_unlocked(&path, &board)?;
    Ok((final_session, serialized))
}

pub fn dismiss_session(session_id: &str) -> Result<(bool, String), String> {
    let path = resolve_agents_path();
    let _lock = acquire_lock(&path)?;
    let mut board = read_board_unlocked(&path);
    let before = board.sessions.len();
    board.sessions.retain(|s| s.id != session_id);
    let removed = board.sessions.len() != before;
    let serialized = write_board_atomic_unlocked(&path, &board)?;
    Ok((removed, serialized))
}

pub fn clear_done_sessions() -> Result<(usize, String), String> {
    let path = resolve_agents_path();
    let _lock = acquire_lock(&path)?;
    let mut board = read_board_unlocked(&path);
    let before = board.sessions.len();
    board
        .sessions
        .retain(|s| s.status != "done" && s.status != "error");
    let removed = before - board.sessions.len();
    let serialized = write_board_atomic_unlocked(&path, &board)?;
    Ok((removed, serialized))
}

pub fn set_session_status_only(session_id: &str, status_raw: &str) -> Result<String, String> {
    let path = resolve_agents_path();
    let _lock = acquire_lock(&path)?;
    let mut board = read_board_unlocked(&path);
    let next_status = normalize_status(status_raw).to_string();
    let now = now_iso_utc();
    if let Some(sess) = board.sessions.iter_mut().find(|s| s.id == session_id) {
        sess.status = next_status.clone();
        sess.updated_at = now.clone();
        if next_status == "done" || next_status == "error" {
            sess.finished_at = Some(now);
        } else {
            sess.finished_at = None;
        }
    }
    write_board_atomic_unlocked(&path, &board)
}

// --- MCP Tool Handlers for Agent Party ---

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}
fn arg_bool(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(Value::as_bool)
}

pub fn op_agent_start(args: &Value) -> Result<Value, String> {
    let agent = normalize_agent_name(arg_str(args, "agent").unwrap_or("AI Agent"));
    let cwd = arg_str(args, "cwd")
        .map(str::to_string)
        .or_else(|| {
            std::env::current_dir()
                .ok()
                .map(|p| p.to_string_lossy().to_string())
        });
    let session_id = arg_str(args, "sessionId")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            if agent == "Antigravity" {
                std::env::var("ANTIGRAVITY_CONVERSATION_ID").ok()
            } else if agent == "Claude Code" {
                std::env::var("CLAUDE_SESSION_ID").ok()
            } else {
                None
            }
        });

    let (sess, _) = upsert_session(UpsertSessionInput {
        id: session_id,
        agent,
        workspace: arg_str(args, "workspace").map(str::to_string),
        cwd,
        title: arg_str(args, "title").map(str::to_string),
        summary: arg_str(args, "summary")
            .map(str::to_string)
            .or_else(|| Some("开始执行任务…".into())),
        status: "running".into(),
        task_id: arg_str(args, "taskId").map(str::to_string),
        reconcile_running_by_cwd: false,
    })?;

    Ok(json!({
        "sessionId": sess.id,
        "session": sess,
        "message": format!("已在 QuestNote 工作台上线：[{}] {}", sess.agent, sess.title),
    }))
}

pub fn op_agent_update(args: &Value) -> Result<Value, String> {
    let agent = normalize_agent_name(arg_str(args, "agent").unwrap_or("AI Agent"));
    let session_id = arg_str(args, "sessionId")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            if agent == "Antigravity" {
                std::env::var("ANTIGRAVITY_CONVERSATION_ID").ok()
            } else if agent == "Claude Code" {
                std::env::var("CLAUDE_SESSION_ID").ok()
            } else {
                None
            }
        })
        .ok_or_else(|| "sessionId 不能为空 (请传入 agent_start 返回的 sessionId)".to_string())?;

    let status = arg_str(args, "status").unwrap_or("running").to_string();
    let (sess, _) = upsert_session(UpsertSessionInput {
        id: Some(session_id),
        agent,
        workspace: arg_str(args, "workspace").map(str::to_string),
        cwd: arg_str(args, "cwd").map(str::to_string),
        title: arg_str(args, "title").map(str::to_string),
        summary: arg_str(args, "summary").map(str::to_string),
        status,
        task_id: arg_str(args, "taskId").map(str::to_string),
        reconcile_running_by_cwd: false,
    })?;

    Ok(json!({
        "sessionId": sess.id,
        "session": sess,
        "message": format!("已更新工作台状态：{} → {}", sess.title, sess.status),
    }))
}

pub fn op_agent_list() -> Result<Value, String> {
    let path = resolve_agents_path();
    let board = read_board_unlocked(&path);
    Ok(json!({
        "agentsPath": path.to_string_lossy(),
        "count": board.sessions.len(),
        "sessions": board.sessions,
    }))
}

pub fn op_agent_dismiss(args: &Value) -> Result<Value, String> {
    if arg_bool(args, "clearDone").unwrap_or(false) {
        let (removed, _) = clear_done_sessions()?;
        return Ok(json!({
            "clearedCount": removed,
            "message": format!("已清理 {removed} 条已完成会话"),
        }));
    }
    let session_id = arg_str(args, "sessionId")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "请提供 sessionId 或 clearDone: true".to_string())?;
    let (removed, _) = dismiss_session(session_id)?;
    Ok(json!({
        "removed": removed,
        "sessionId": session_id,
        "message": if removed { "已关闭该工作台会话卡片" } else { "未找到该会话" },
    }))
}

// --- Native Fast Hook Handler (`questnote.exe --agent-hook <provider> <event> [...]`) ---

fn read_piped_stdin_json() -> Option<Value> {
    if io::stdin().is_terminal() {
        return None;
    }
    // Guard against callers that attach an open stdin pipe without closing EOF.
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut buf = String::new();
        let _ = io::stdin().take(256 * 1024).read_to_string(&mut buf);
        let _ = tx.send(buf);
    });
    let buf = rx.recv_timeout(Duration::from_millis(350)).ok()?;
    let trimmed = buf.trim();
    if trimmed.is_empty() {
        return None;
    }
    serde_json::from_str::<Value>(trimmed).ok()
}

fn parse_flag_value(args: &[String], flag: &str) -> Option<String> {
    for i in 0..args.len() {
        if args[i] == flag {
            if let Some(val) = args.get(i + 1) {
                return Some(val.clone());
            }
        }
    }
    None
}

pub fn run_agent_hook(raw_args: &[String]) {
    // Expected after `--agent-hook`: <provider> <event> [optional payload or --flags]
    let pos = match raw_args.iter().position(|a| a == "--agent-hook") {
        Some(idx) => idx + 1,
        None => return,
    };
    let tail = &raw_args[pos..];
    if tail.is_empty() {
        return;
    }

    let provider = tail[0].as_str();
    let event = tail.get(1).map(String::as_str).unwrap_or("start");
    let rest = if tail.len() > 2 { &tail[2..] } else { &[] };

    // 1. Claude Code lifecycle hooks (JSON piped via stdin)
    if provider.eq_ignore_ascii_case("claude") {
        let payload = read_piped_stdin_json().unwrap_or_else(|| json!({}));
        let session_id = payload
            .get("session_id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| parse_flag_value(rest, "--session"));
        let cwd = payload
            .get("cwd")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| parse_flag_value(rest, "--cwd"));

        let hook_event = payload
            .get("hook_event_name")
            .and_then(Value::as_str)
            .unwrap_or(event);

        let status = match hook_event {
            "UserPromptSubmit" | "start" | "running" => "running",
            "Notification" | "PermissionRequest" | "wait" | "needs_input" => "needs_input",
            "Stop" | "SubagentStop" | "done" => "done",
            "error" => "error",
            other => normalize_status(other),
        };

        let title = payload
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| parse_flag_value(rest, "--title"));

        let summary = match status {
            "running" => Some("正在思考与执行任务…".to_string()),
            "needs_input" => payload
                .get("message")
                .and_then(Value::as_str)
                .or_else(|| payload.get("title").and_then(Value::as_str))
                .map(str::to_string)
                .or_else(|| Some("需要你的确认或回复".into())),
            "done" => payload
                .get("last_assistant_message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| Some("本轮处理已完成，待验收".into())),
            _ => parse_flag_value(rest, "--summary"),
        };

        let _ = upsert_session(UpsertSessionInput {
            id: session_id,
            agent: "Claude Code".into(),
            workspace: parse_flag_value(rest, "--workspace"),
            cwd,
            title,
            summary,
            status: status.into(),
            task_id: parse_flag_value(rest, "--task"),
            reconcile_running_by_cwd: false,
        });
        return;
    }

    // 2. Codex notify hook (JSON passed as last CLI arg by Codex)
    if provider.eq_ignore_ascii_case("codex") && event.eq_ignore_ascii_case("notify") {
        let payload = rest
            .last()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .or_else(read_piped_stdin_json)
            .unwrap_or_else(|| json!({}));

        let thread_id = payload
            .get("thread-id")
            .or_else(|| payload.get("thread_id"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let cwd = payload
            .get("cwd")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                std::env::current_dir()
                    .ok()
                    .map(|p| p.to_string_lossy().to_string())
            });

        let last_prompt = payload
            .get("input-messages")
            .and_then(Value::as_array)
            .and_then(|arr| arr.last())
            .and_then(Value::as_str)
            .map(str::to_string);

        let last_reply = payload
            .get("last-assistant-message")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| Some("本轮任务已完成，待验收".into()));

        let notify_type = payload.get("type").and_then(Value::as_str).unwrap_or("");
        let status = if notify_type.contains("approval") || notify_type.contains("input") {
            "needs_input"
        } else {
            "done"
        };

        let _ = upsert_session(UpsertSessionInput {
            id: thread_id,
            agent: "Codex".into(),
            workspace: None,
            cwd,
            title: last_prompt,
            summary: last_reply,
            status: status.into(),
            task_id: None,
            reconcile_running_by_cwd: true,
        });
        return;
    }

    // 3. Antigravity lifecycle hooks (`~/.gemini/config/hooks.json`, camelCase JSON stdin -> JSON stdout)
    if provider.eq_ignore_ascii_case("antigravity") || provider.eq_ignore_ascii_case("agy") {
        let payload = read_piped_stdin_json().unwrap_or_else(|| json!({}));
        let hook_event = payload
            .get("hookEventName")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(event);
        let is_stop = hook_event.eq_ignore_ascii_case("Stop")
            || event.eq_ignore_ascii_case("stop")
            || event.eq_ignore_ascii_case("done");

        let _ = apply_antigravity_hook(&payload, rest, is_stop);

        if is_stop {
            println!("{{\"decision\":\"allow\"}}");
        } else {
            println!("{{}}");
        }
        let _ = io::stdout().flush();
        return;
    }

    // 4. Generic hook (Codex manual / Cursor / custom scripts)
    let session_id = parse_flag_value(rest, "--session");
    let cwd = parse_flag_value(rest, "--cwd").or_else(|| {
        std::env::current_dir()
            .ok()
            .map(|p| p.to_string_lossy().to_string())
    });

    let _ = upsert_session(UpsertSessionInput {
        id: session_id,
        agent: provider.to_string(),
        workspace: parse_flag_value(rest, "--workspace"),
        cwd,
        title: parse_flag_value(rest, "--title"),
        summary: parse_flag_value(rest, "--summary"),
        status: normalize_status(event).to_string(),
        task_id: parse_flag_value(rest, "--task"),
        reconcile_running_by_cwd: false,
    });
}

fn apply_antigravity_hook(payload: &Value, rest: &[String], is_stop: bool) -> Result<(), String> {
    let path = resolve_agents_path();
    let _lock = acquire_lock(&path)?;
    let mut board = read_board_unlocked(&path);
    let now = now_iso_utc();

    let session_id = payload
        .get("conversationId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| parse_flag_value(rest, "--session"))
        .or_else(|| std::env::var("ANTIGRAVITY_CONVERSATION_ID").ok())
        .filter(|s| !s.trim().is_empty());

    let cwd = payload
        .get("cwd")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            payload
                .get("workspacePaths")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        })
        .or_else(|| parse_flag_value(rest, "--cwd"))
        .unwrap_or_default();

    let workspace = parse_flag_value(rest, "--workspace")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| workspace_name_from_cwd(&cwd));

    let explicit_title = parse_flag_value(rest, "--title")
        .map(|s| clean_snippet(&s, 64))
        .filter(|s| !s.is_empty());
    let prompt_title = payload
        .get("lastUserInput")
        .and_then(Value::as_str)
        .map(|s| clean_snippet(s, 48))
        .filter(|s| !s.is_empty());
    let explicit_summary = parse_flag_value(rest, "--summary")
        .map(|s| clean_snippet(&s, 140))
        .filter(|s| !s.is_empty());
    let task_id = parse_flag_value(rest, "--task");

    let existing_idx = session_id
        .as_deref()
        .and_then(|id| board.sessions.iter().position(|s| s.id == id));

    if !is_stop {
        // PreInvocation / SessionStart
        if let Some(idx) = existing_idx {
            let sess = &mut board.sessions[idx];
            let mut changed = false;

            if sess.status == "running" {
                if sess.cwd.is_empty() && !cwd.is_empty() {
                    sess.cwd = cwd;
                    changed = true;
                }
                if sess.workspace.is_empty() && !workspace.is_empty() {
                    sess.workspace = workspace;
                    changed = true;
                }
                if let Some(t) = explicit_title {
                    if sess.title != t {
                        sess.title = t;
                        changed = true;
                    }
                } else if sess.title.is_empty() {
                    if let Some(t) = prompt_title {
                        sess.title = t;
                        changed = true;
                    }
                }
                if let Some(sum) = explicit_summary {
                    if sess.summary != sum {
                        sess.summary = sum;
                        changed = true;
                    }
                }
                if !changed {
                    return Ok(());
                }
                sess.updated_at = now;
            } else {
                // Returning from done / error / needs_input -> start a fresh active turn
                sess.status = "running".into();
                sess.started_at = now.clone();
                sess.updated_at = now;
                sess.finished_at = None;
                if !cwd.is_empty() {
                    sess.cwd = cwd;
                }
                if !workspace.is_empty() {
                    sess.workspace = workspace;
                }
                if let Some(t) = explicit_title {
                    sess.title = t;
                } else if sess.title.is_empty() || sess.title == "Antigravity 对话任务" {
                    if let Some(t) = prompt_title {
                        sess.title = t;
                    }
                }
                sess.summary = explicit_summary.unwrap_or_else(|| "正在思考与执行任务…".into());
                if task_id.is_some() {
                    sess.task_id = task_id;
                }
            }
        } else {
            let id = session_id.unwrap_or_else(create_session_id);
            let title = explicit_title
                .or(prompt_title)
                .unwrap_or_else(|| {
                    if !workspace.is_empty() {
                        format!("{workspace} 对话任务")
                    } else {
                        "Antigravity 对话任务".into()
                    }
                });
            let sess = AgentSession {
                id,
                agent: "Antigravity".into(),
                workspace,
                cwd,
                title,
                summary: explicit_summary.unwrap_or_else(|| "正在思考与执行任务…".into()),
                status: "running".into(),
                task_id,
                started_at: now.clone(),
                updated_at: now,
                finished_at: None,
            };
            board.sessions.insert(0, sess);
            if board.sessions.len() > 30 {
                board.sessions.truncate(30);
            }
        }

        write_board_atomic_unlocked(&path, &board)?;
        return Ok(());
    }

    // Stop event
    let termination_reason = payload
        .get("terminationReason")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let error_text = payload
        .get("error")
        .and_then(Value::as_str)
        .map(|s| clean_snippet(s, 140))
        .filter(|s| !s.is_empty());

    let is_error = termination_reason.eq_ignore_ascii_case("ERROR") || error_text.is_some();
    let is_canceled = termination_reason.eq_ignore_ascii_case("USER_CANCELED");

    if let Some(idx) = existing_idx {
        let sess = &mut board.sessions[idx];
        if is_error {
            sess.status = "error".into();
            sess.finished_at = Some(now.clone());
            sess.updated_at = now;
            sess.summary = error_text.unwrap_or_else(|| "执行出错，请查看对话".into());
        } else if sess.status == "needs_input" || sess.status == "done" {
            // Preserve MCP-authored needs_input / done state and summary from this turn
            return Ok(());
        } else {
            sess.status = "done".into();
            sess.finished_at = Some(now.clone());
            sess.updated_at = now;
            if sess.cwd.is_empty() && !cwd.is_empty() {
                sess.cwd = cwd;
            }
            if sess.workspace.is_empty() && !workspace.is_empty() {
                sess.workspace = workspace;
            }
            if is_canceled {
                sess.summary = "已手动中止".into();
            } else if let Some(sum) = explicit_summary {
                sess.summary = sum;
            } else if sess.summary.is_empty()
                || sess.summary == "正在思考与执行任务…"
                || sess.summary == "开始执行任务…"
                || sess.summary.starts_with("正在")
            {
                sess.summary = "本轮处理已完成，待验收".into();
            }
        }
    } else {
        let id = session_id.unwrap_or_else(create_session_id);
        let title = explicit_title
            .or(prompt_title)
            .unwrap_or_else(|| {
                if !workspace.is_empty() {
                    format!("{workspace} 对话任务")
                } else {
                    "Antigravity 对话任务".into()
                }
            });
        let status = if is_error { "error" } else { "done" };
        let summary = if is_error {
            error_text.unwrap_or_else(|| "执行出错，请查看对话".into())
        } else if is_canceled {
            "已手动中止".into()
        } else {
            explicit_summary.unwrap_or_else(|| "本轮处理已完成，待验收".into())
        };
        let sess = AgentSession {
            id,
            agent: "Antigravity".into(),
            workspace,
            cwd,
            title,
            summary,
            status: status.into(),
            task_id,
            started_at: now.clone(),
            updated_at: now.clone(),
            finished_at: Some(now),
        };
        board.sessions.insert(0, sess);
        if board.sessions.len() > 30 {
            board.sessions.truncate(30);
        }
    }

    write_board_atomic_unlocked(&path, &board)?;
    Ok(())
}
