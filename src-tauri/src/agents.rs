use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, IsTerminal, Read, Seek, SeekFrom, Write};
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workspace_paths: Vec<String>,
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
            transcript_path: None,
            artifact_dir: None,
            workspace_paths: Vec::new(),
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

    let workspace_paths: Vec<String> = payload
        .get("workspacePaths")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let transcript_path = payload
        .get("transcriptPath")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let artifact_dir = payload
        .get("artifactDirectoryPath")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let cwd = payload
        .get("cwd")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| workspace_paths.first().cloned())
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
                if sess.transcript_path.is_none() && transcript_path.is_some() {
                    sess.transcript_path = transcript_path;
                    changed = true;
                }
                if sess.artifact_dir.is_none() && artifact_dir.is_some() {
                    sess.artifact_dir = artifact_dir;
                    changed = true;
                }
                if sess.workspace_paths.is_empty() && !workspace_paths.is_empty() {
                    sess.workspace_paths = workspace_paths;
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
                if transcript_path.is_some() {
                    sess.transcript_path = transcript_path;
                }
                if artifact_dir.is_some() {
                    sess.artifact_dir = artifact_dir;
                }
                if !workspace_paths.is_empty() {
                    sess.workspace_paths = workspace_paths;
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
                transcript_path,
                artifact_dir,
                workspace_paths,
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
    // In Antigravity protojson Stop payloads, `fullyIdle: true` is emitted when all
    // background tasks & subagents are finished; `false` (or omitted default) means
    // the agent only paused its turn while waiting for background work.
    let has_termination_reason = !termination_reason.is_empty();
    let is_fully_idle = payload
        .get("fullyIdle")
        .and_then(Value::as_bool)
        .unwrap_or(!has_termination_reason);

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
        } else if !is_canceled && !is_fully_idle {
            // Background tasks / subagents are still running — keep card in running state!
            sess.status = "running".into();
            sess.finished_at = None;
            if sess.summary.is_empty()
                || sess.summary == "正在思考与执行任务…"
                || sess.summary == "开始执行任务…"
            {
                sess.summary = "等待后台任务执行完成…".into();
                sess.updated_at = now;
            } else {
                return Ok(());
            }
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
                || sess.summary == "等待后台任务执行完成…"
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
        let (status, finished_at, summary) = if is_error {
            (
                "error",
                Some(now.clone()),
                error_text.unwrap_or_else(|| "执行出错，请查看对话".into()),
            )
        } else if is_canceled {
            ("done", Some(now.clone()), "已手动中止".into())
        } else if !is_fully_idle {
            ("running", None, "等待后台任务执行完成…".into())
        } else {
            (
                "done",
                Some(now.clone()),
                explicit_summary.unwrap_or_else(|| "本轮处理已完成，待验收".into()),
            )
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
            updated_at: now,
            finished_at,
            transcript_path,
            artifact_dir,
            workspace_paths,
        };
        board.sessions.insert(0, sess);
        if board.sessions.len() > 30 {
            board.sessions.truncate(30);
        }
    }

    write_board_atomic_unlocked(&path, &board)?;
    Ok(())
}

// --- Read-only Antigravity Approval-Wait Detector (watches official transcriptPath) ---

#[derive(Debug, PartialEq, Eq)]
pub enum TranscriptWaitState {
    WaitingApproval { step_index: i64, summary: String },
    NoLongerWaiting { latest_step_index: i64 },
    RunningNormal,
}

fn normalize_path_for_prefix(raw: &str) -> String {
    let unified = raw.trim().replace('\\', "/");
    let stripped = unified.trim_end_matches('/');
    if cfg!(windows) {
        stripped.to_lowercase()
    } else {
        stripped.to_string()
    }
}

fn decode_transcript_arg_str(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => {
            if let Ok(unquoted) = serde_json::from_str::<String>(s) {
                Some(unquoted)
            } else {
                Some(s.clone())
            }
        }
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn is_truthy_arg(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => {
            let unq = serde_json::from_str::<String>(s).unwrap_or_else(|_| s.clone());
            unq.trim().eq_ignore_ascii_case("true")
        }
        _ => false,
    }
}

fn resolve_antigravity_transcript(sess: &AgentSession) -> Option<PathBuf> {
    if let Some(ref tp) = sess.transcript_path {
        let p = PathBuf::from(tp);
        if p.is_file() {
            return Some(p);
        }
    }
    if !sess.id.starts_with("sess_") && !sess.id.is_empty() {
        if let Some(home) = dirs::home_dir() {
            let p = home
                .join(".gemini")
                .join("antigravity")
                .join("brain")
                .join(&sess.id)
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn is_path_inside_allowed_roots(target_raw: &str, sess: &AgentSession, transcript_path: &Path) -> bool {
    let target = normalize_path_for_prefix(target_raw);
    if target.is_empty() {
        return true;
    }

    let mut roots: Vec<String> = Vec::new();
    for wp in &sess.workspace_paths {
        let norm = normalize_path_for_prefix(wp);
        if !norm.is_empty() {
            roots.push(norm);
        }
    }
    if !sess.cwd.is_empty() {
        roots.push(normalize_path_for_prefix(&sess.cwd));
    }
    if let Some(ref art) = sess.artifact_dir {
        let norm = normalize_path_for_prefix(art);
        if !norm.is_empty() {
            roots.push(norm);
        }
    }
    // Brain conversation directory (parent of `.system_generated/logs/transcript.jsonl`)
    if let Some(brain_dir) = transcript_path
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
    {
        let norm = normalize_path_for_prefix(&brain_dir.to_string_lossy());
        if !norm.is_empty() {
            roots.push(norm);
        }
    }
    // Antigravity builtin skills & MCP schema directories (always auto-readable)
    if let Some(home) = dirs::home_dir() {
        for sub in ["builtin", "mcp"] {
            let p = home.join(".gemini").join("antigravity").join(sub);
            roots.push(normalize_path_for_prefix(&p.to_string_lossy()));
        }
    }

    roots.iter().any(|root| {
        !root.is_empty() && (target == *root || target.starts_with(&format!("{root}/")))
    })
}

fn read_tail_jsonl_entries(path: &Path, max_bytes: u64) -> Vec<Value> {
    let Ok(mut file) = fs::File::open(path) else {
        return Vec::new();
    };
    let Ok(meta) = file.metadata() else {
        return Vec::new();
    };
    let len = meta.len();
    let start = len.saturating_sub(max_bytes);
    if start > 0 && file.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut buf = Vec::new();
    if file.read_to_end(&mut buf).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&buf);
    let slice = if start > 0 {
        match text.find('\n') {
            Some(idx) => &text[idx + 1..],
            None => return Vec::new(),
        }
    } else {
        text.as_ref()
    };

    slice
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                None
            } else {
                serde_json::from_str::<Value>(trimmed).ok()
            }
        })
        .collect()
}

pub fn inspect_transcript_approval_wait(
    transcript_path: &Path,
    sess: &AgentSession,
    now_utc: DateTime<Utc>,
) -> TranscriptWaitState {
    let entries = read_tail_jsonl_entries(transcript_path, 256 * 1024);
    if entries.is_empty() {
        return TranscriptWaitState::RunningNormal;
    }

    let latest_step_index = entries
        .last()
        .and_then(|e| e.get("step_index").and_then(Value::as_i64))
        .unwrap_or(0);

    let Some(planner_pos) = entries
        .iter()
        .rposition(|e| e.get("type").and_then(Value::as_str) == Some("PLANNER_RESPONSE"))
    else {
        return TranscriptWaitState::NoLongerWaiting { latest_step_index };
    };

    let trailing = &entries[planner_pos + 1..];
    if trailing
        .iter()
        .any(|e| e.get("type").and_then(Value::as_str) == Some("USER_INPUT"))
    {
        return TranscriptWaitState::NoLongerWaiting { latest_step_index };
    }

    let planner = &entries[planner_pos];
    let Some(tool_calls) = planner.get("tool_calls").and_then(Value::as_array) else {
        return TranscriptWaitState::NoLongerWaiting { latest_step_index };
    };
    if tool_calls.is_empty() || trailing.len() >= tool_calls.len() {
        return TranscriptWaitState::NoLongerWaiting { latest_step_index };
    }

    let step_index = planner
        .get("step_index")
        .and_then(Value::as_i64)
        .unwrap_or(latest_step_index);

    // Measure seconds since the last recorded activity in transcript.jsonl
    let last_activity_secs = entries
        .last()
        .and_then(|e| e.get("created_at").and_then(Value::as_str))
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| (now_utc - dt.with_timezone(&Utc)).num_seconds())
        .or_else(|| {
            fs::metadata(transcript_path)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|mtime| SystemTime::now().duration_since(mtime).ok())
                .map(|d| d.as_secs() as i64)
        })
        .unwrap_or(0);

    // Priority 1: ask_question (interactive user question)
    for tc in tool_calls {
        let name = tc.get("name").and_then(Value::as_str).unwrap_or("");
        if name == "ask_question" && last_activity_secs >= 1 {
            return TranscriptWaitState::WaitingApproval {
                step_index,
                summary: "等待你回答 / 选择问题".into(),
            };
        }
    }

    // Priority 2: run_command with BypassSandbox: true
    for tc in tool_calls {
        let name = tc.get("name").and_then(Value::as_str).unwrap_or("");
        if name == "run_command" {
            let args = tc.get("args");
            if is_truthy_arg(args.and_then(|a| a.get("BypassSandbox"))) && last_activity_secs >= 2 {
                let cmd = args
                    .and_then(|a| a.get("CommandLine"))
                    .and_then(decode_transcript_arg_str)
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        args.and_then(|a| a.get("toolSummary"))
                            .and_then(decode_transcript_arg_str)
                    })
                    .unwrap_or_else(|| "外部命令".into());
                return TranscriptWaitState::WaitingApproval {
                    step_index,
                    summary: format!("等待授权执行：{}", clean_snippet(&cmd, 64)),
                };
            }
        }
    }

    // Priority 3: write_file / edit_file / read_file targeting path outside workspace & artifact dirs
    for tc in tool_calls {
        let name = tc.get("name").and_then(Value::as_str).unwrap_or("");
        if matches!(name, "write_file" | "edit_file" | "read_file") && last_activity_secs >= 2 {
            if let Some(target_path) = tc
                .get("args")
                .and_then(|a| a.get("Path"))
                .and_then(decode_transcript_arg_str)
            {
                if !is_path_inside_allowed_roots(&target_path, sess, transcript_path) {
                    let file_name = Path::new(&target_path)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| clean_snippet(&target_path, 40));
                    let verb = if name == "read_file" { "访问" } else { "修改" };
                    return TranscriptWaitState::WaitingApproval {
                        step_index,
                        summary: format!("等待授权{verb}外部文件：{file_name}"),
                    };
                }
            }
        }
    }

    // Priority 4: call_mcp_tool waiting >= 3s (e.g., first-time MCP tool approval)
    for tc in tool_calls {
        let name = tc.get("name").and_then(Value::as_str).unwrap_or("");
        if name == "call_mcp_tool" && last_activity_secs >= 3 {
            let server = tc
                .get("args")
                .and_then(|a| a.get("ServerName"))
                .and_then(decode_transcript_arg_str)
                .unwrap_or_default();
            let tool = tc
                .get("args")
                .and_then(|a| a.get("ToolName"))
                .and_then(decode_transcript_arg_str)
                .unwrap_or_default();
            let label = match (server.is_empty(), tool.is_empty()) {
                (false, false) => format!("{server}/{tool}"),
                (false, true) => server,
                (true, false) => tool,
                (true, true) => "MCP 工具".into(),
            };
            return TranscriptWaitState::WaitingApproval {
                step_index,
                summary: format!("等待授权调用 MCP：{label}"),
            };
        }
    }

    TranscriptWaitState::RunningNormal
}

/// Polls active Antigravity sessions' transcript.jsonl files to detect permission prompts
/// (`running` -> `needs_input`) and automatic resumption (`needs_input` -> `running`).
/// Returns `Some(serialized_board_json)` only when at least one session changed state.
pub fn poll_antigravity_approval_waits(
    auto_waiting_steps: &mut HashMap<String, i64>,
) -> Option<String> {
    let path = resolve_agents_path();
    let preview = read_board_unlocked(&path);

    // Prune tracking entries for sessions that are gone or already finished
    auto_waiting_steps.retain(|id, _| {
        preview
            .sessions
            .iter()
            .any(|s| s.id == *id && (s.status == "running" || s.status == "needs_input"))
    });

    let now_utc = Utc::now();
    let mut transitions: Vec<(String, String, String, Option<i64>)> = Vec::new();

    for sess in &preview.sessions {
        if !sess.agent.eq_ignore_ascii_case("Antigravity") {
            continue;
        }
        let is_auto_waiting = auto_waiting_steps.contains_key(&sess.id);
        if sess.status != "running" && !(sess.status == "needs_input" && is_auto_waiting) {
            continue;
        }
        let Some(tp) = resolve_antigravity_transcript(sess) else {
            continue;
        };

        match inspect_transcript_approval_wait(&tp, sess, now_utc) {
            TranscriptWaitState::WaitingApproval {
                step_index,
                summary,
            } => {
                if sess.status == "running" && auto_waiting_steps.get(&sess.id) != Some(&step_index)
                {
                    transitions.push((
                        sess.id.clone(),
                        "needs_input".into(),
                        summary,
                        Some(step_index),
                    ));
                }
            }
            TranscriptWaitState::NoLongerWaiting { .. } => {
                if sess.status == "needs_input" && is_auto_waiting {
                    transitions.push((
                        sess.id.clone(),
                        "running".into(),
                        "已获批准，继续执行中…".into(),
                        None,
                    ));
                }
            }
            TranscriptWaitState::RunningNormal => {}
        }
    }

    if transitions.is_empty() {
        return None;
    }

    let _lock = acquire_lock(&path).ok()?;
    let mut board = read_board_unlocked(&path);
    let now_str = now_iso_utc();
    let mut changed = false;

    for (id, next_status, next_summary, waiting_step) in transitions {
        if let Some(sess) = board.sessions.iter_mut().find(|s| s.id == id) {
            if next_status == "needs_input" && sess.status == "running" {
                sess.status = "needs_input".into();
                sess.summary = next_summary;
                sess.updated_at = now_str.clone();
                sess.finished_at = None;
                if let Some(step) = waiting_step {
                    auto_waiting_steps.insert(id, step);
                }
                changed = true;
            } else if next_status == "running" && sess.status == "needs_input" {
                sess.status = "running".into();
                sess.summary = next_summary;
                sess.updated_at = now_str.clone();
                sess.finished_at = None;
                auto_waiting_steps.remove(&id);
                changed = true;
            }
        }
    }

    if !changed {
        return None;
    }
    write_board_atomic_unlocked(&path, &board).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration as ChronoDuration;

    fn make_session(id: &str, workspace: &str, transcript: &Path) -> AgentSession {
        AgentSession {
            id: id.into(),
            agent: "Antigravity".into(),
            workspace: "PRD".into(),
            cwd: workspace.into(),
            title: "测试审批检测".into(),
            summary: "正在思考与执行任务…".into(),
            status: "running".into(),
            task_id: None,
            started_at: now_iso_utc(),
            updated_at: now_iso_utc(),
            finished_at: None,
            transcript_path: Some(transcript.to_string_lossy().to_string()),
            artifact_dir: Some(r"C:\Users\demo\.gemini\antigravity\brain\conv1".into()),
            workspace_paths: vec![workspace.into()],
        }
    }

    #[test]
    fn detects_bypass_sandbox_wait_and_recovery() {
        let dir = std::env::temp_dir().join(format!("qn_wait_test_{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let tp = dir.join("transcript.jsonl");
        let sess = make_session("conv1", r"e:\workv2\pwork\PRD", &tp);

        let three_secs_ago = (Utc::now() - ChronoDuration::seconds(3)).to_rfc3339();
        let line1 = json!({
            "step_index": 880,
            "type": "PLANNER_RESPONSE",
            "status": "DONE",
            "created_at": three_secs_ago,
            "tool_calls": [{
                "name": "run_command",
                "args": {
                    "BypassSandbox": "true",
                    "CommandLine": "\"git push -u origin main\""
                }
            }]
        });
        fs::write(&tp, format!("{line1}\n")).unwrap();

        let state = inspect_transcript_approval_wait(&tp, &sess, Utc::now());
        assert_eq!(
            state,
            TranscriptWaitState::WaitingApproval {
                step_index: 880,
                summary: "等待授权执行：git push -u origin main".into(),
            }
        );

        // Once approved and completed, GENERIC result appends -> NoLongerWaiting
        let line2 = json!({
            "step_index": 881,
            "type": "GENERIC",
            "status": "DONE",
            "created_at": Utc::now().to_rfc3339(),
            "content": "Command exited with code 0."
        });
        fs::write(&tp, format!("{line1}\n{line2}\n")).unwrap();
        let state2 = inspect_transcript_approval_wait(&tp, &sess, Utc::now());
        assert_eq!(
            state2,
            TranscriptWaitState::NoLongerWaiting {
                latest_step_index: 881
            }
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ignores_sandboxed_long_command_and_workspace_write() {
        let dir = std::env::temp_dir().join(format!("qn_wait_test_{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let tp = dir.join("transcript.jsonl");
        let sess = make_session("conv2", r"e:\workv2\pwork\PRD", &tp);

        let ten_secs_ago = (Utc::now() - ChronoDuration::seconds(10)).to_rfc3339();
        let line = json!({
            "step_index": 100,
            "type": "PLANNER_RESPONSE",
            "status": "DONE",
            "created_at": ten_secs_ago,
            "tool_calls": [
                {
                    "name": "run_command",
                    "args": { "CommandLine": "\"cargo build --release\"" }
                },
                {
                    "name": "write_file",
                    "args": { "Path": "\"e:\\\\workv2\\\\pwork\\\\PRD\\\\README.md\"" }
                }
            ]
        });
        fs::write(&tp, format!("{line}\n")).unwrap();

        let state = inspect_transcript_approval_wait(&tp, &sess, Utc::now());
        assert_eq!(state, TranscriptWaitState::RunningNormal);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_parallel_external_file_write_after_sibling_completes() {
        let dir = std::env::temp_dir().join(format!("qn_wait_test_{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let tp = dir.join("transcript.jsonl");
        let sess = make_session("conv3", r"e:\workv2\pwork\PRD", &tp);

        let four_secs_ago = (Utc::now() - ChronoDuration::seconds(4)).to_rfc3339();
        let line1 = json!({
            "step_index": 810,
            "type": "PLANNER_RESPONSE",
            "status": "DONE",
            "created_at": four_secs_ago,
            "tool_calls": [
                { "name": "update_focus", "args": {} },
                { "name": "write_file", "args": { "Path": "\"C:\\\\Users\\\\18734\\\\.gemini\\\\config\\\\hooks.json\"" } }
            ]
        });
        let line2 = json!({
            "step_index": 811,
            "type": "GENERIC",
            "status": "DONE",
            "created_at": four_secs_ago,
            "content": "OK"
        });
        fs::write(&tp, format!("{line1}\n{line2}\n")).unwrap();

        let state = inspect_transcript_approval_wait(&tp, &sess, Utc::now());
        assert_eq!(
            state,
            TranscriptWaitState::WaitingApproval {
                step_index: 810,
                summary: "等待授权修改外部文件：hooks.json".into(),
            }
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
