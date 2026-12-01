use chrono::{Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;
use uuid::Uuid;

const APP_IDENTIFIER: &str = "com.questnote.desktop";
const DATA_FILENAME: &str = "questnote-data.json";
const CONFIG_FILENAME: &str = "questnote-config.json";
const DEFAULT_PROTOCOL_VERSION: &str = "2025-03-26";

const PROJECT_COLORS: &[&str] = &[
    "#6366F1", "#10B981", "#F59E0B", "#F43F5E", "#06B6D4", "#A855F7", "#F97316", "#38BDF8",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StatusTagDefinition {
    id: String,
    label: String,
    color: String,
    #[serde(default)]
    pulse: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Project {
    id: String,
    name: String,
    color: String,
    #[serde(default)]
    collapsed: bool,
    #[serde(default)]
    done_collapsed: bool,
    #[serde(default)]
    order: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Task {
    id: String,
    project_id: String,
    title: String,
    #[serde(default)]
    note: String,
    #[serde(default = "default_none_tag")]
    tag: String,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    order: i64,
    #[serde(default = "today_ymd")]
    created_at: String,
    #[serde(default)]
    created_at_time: Option<String>,
    #[serde(default)]
    completed_at: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArchivedTask {
    project_name: String,
    #[serde(default = "default_project_color")]
    project_color: String,
    title: String,
    #[serde(default)]
    completed_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DailyArchive {
    date: String,
    #[serde(default)]
    tasks: Vec<ArchivedTask>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppSettings {
    #[serde(default)]
    always_on_top: bool,
    #[serde(default = "default_opacity")]
    unfocused_opacity: f64,
    #[serde(default = "default_shortcut")]
    global_shortcut: String,
    #[serde(default)]
    custom_data_dir: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            always_on_top: false,
            unfocused_opacity: default_opacity(),
            global_shortcut: default_shortcut(),
            custom_data_dir: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppData {
    #[serde(default = "default_version")]
    version: i64,
    #[serde(default = "today_ymd")]
    last_active_date: String,
    #[serde(default = "default_statuses")]
    statuses: Vec<StatusTagDefinition>,
    #[serde(default)]
    projects: Vec<Project>,
    #[serde(default)]
    tasks: Vec<Task>,
    #[serde(default)]
    archives: Vec<DailyArchive>,
    #[serde(default)]
    settings: AppSettings,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PointerConfig {
    custom_data_dir: Option<String>,
}

fn default_version() -> i64 {
    1
}
fn default_none_tag() -> String {
    "none".to_string()
}
fn default_project_color() -> String {
    "#6366F1".to_string()
}
fn default_opacity() -> f64 {
    0.65
}
fn default_shortcut() -> String {
    "CommandOrControl+Shift+Space".to_string()
}
fn today_ymd() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}
fn now_iso_utc() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
fn create_id(prefix: &str) -> String {
    let raw = Uuid::new_v4().to_string();
    format!("{prefix}_{}", &raw[..8])
}

fn default_statuses() -> Vec<StatusTagDefinition> {
    vec![
        StatusTagDefinition {
            id: "ai_running".into(),
            label: "AI跑中".into(),
            color: "#38BDF8".into(),
            pulse: true,
        },
        StatusTagDefinition {
            id: "review".into(),
            label: "待验收".into(),
            color: "#F59E0B".into(),
            pulse: false,
        },
        StatusTagDefinition {
            id: "blocked".into(),
            label: "阻塞".into(),
            color: "#F43F5E".into(),
            pulse: false,
        },
    ]
}

fn is_valid_hex(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b[0] == b'#' && b[1..].iter().all(|c| c.is_ascii_hexdigit())
}

fn diff_local_days(from_ymd: &str, to_ymd: &str) -> i64 {
    let Ok(d1) = NaiveDate::parse_from_str(from_ymd.trim(), "%Y-%m-%d") else {
        return 0;
    };
    let Ok(d2) = NaiveDate::parse_from_str(to_ymd.trim(), "%Y-%m-%d") else {
        return 0;
    };
    (d2 - d1).num_days()
}

struct DataLocation {
    data_path: PathBuf,
    custom_data_dir: Option<String>,
}

fn get_default_app_data_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("QUESTNOTE_APPDATA_DIR") {
        if !override_dir.trim().is_empty() {
            return PathBuf::from(override_dir.trim());
        }
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_IDENTIFIER)
}

fn resolve_data_location() -> DataLocation {
    if let Ok(env_dir) = std::env::var("QUESTNOTE_DATA_DIR") {
        let trimmed = env_dir.trim();
        if !trimmed.is_empty() {
            let dir = PathBuf::from(trimmed);
            return DataLocation {
                data_path: dir.join(DATA_FILENAME),
                custom_data_dir: Some(trimmed.to_string()),
            };
        }
    }

    let app_data_dir = get_default_app_data_dir();
    let cfg_path = app_data_dir.join(CONFIG_FILENAME);
    let mut custom_dir: Option<String> = None;

    if let Ok(text) = fs::read_to_string(&cfg_path) {
        if let Ok(cfg) = serde_json::from_str::<PointerConfig>(&text) {
            if let Some(candidate) = cfg.custom_data_dir {
                let trimmed = candidate.trim().to_string();
                if !trimmed.is_empty() {
                    let p = PathBuf::from(&trimmed);
                    if p.exists() && p.is_dir() {
                        custom_dir = Some(trimmed);
                    }
                }
            }
        }
    }

    let portable_data_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join("data")))
        .filter(|d| d.is_dir());

    let data_dir = custom_dir
        .as_ref()
        .map(PathBuf::from)
        .or(portable_data_dir)
        .unwrap_or(app_data_dir);
    DataLocation {
        data_path: data_dir.join(DATA_FILENAME),
        custom_data_dir: custom_dir,
    }
}

fn create_default_app_data(custom_data_dir: Option<String>) -> AppData {
    let today = today_ymd();
    AppData {
        version: 1,
        last_active_date: today,
        statuses: default_statuses(),
        projects: vec![Project {
            id: create_id("proj"),
            name: "主线任务".into(),
            color: "#6366F1".into(),
            collapsed: false,
            done_collapsed: false,
            order: 0,
        }],
        tasks: Vec::new(),
        archives: Vec::new(),
        settings: AppSettings {
            custom_data_dir,
            ..AppSettings::default()
        },
    }
}

fn normalize_data(mut data: AppData, custom_data_dir: Option<String>) -> AppData {
    data.settings.unfocused_opacity = data.settings.unfocused_opacity.clamp(0.3, 1.0);
    if data.settings.global_shortcut.trim().is_empty() {
        data.settings.global_shortcut = default_shortcut();
    }
    if custom_data_dir.is_some() {
        data.settings.custom_data_dir = custom_data_dir;
    }

    data.projects.sort_by_key(|p| p.order);
    for (idx, p) in data.projects.iter_mut().enumerate() {
        p.order = idx as i64;
        if !is_valid_hex(&p.color) {
            p.color = "#6366F1".into();
        }
    }

    let valid_tags: std::collections::HashSet<String> = std::iter::once("none".to_string())
        .chain(data.statuses.iter().map(|s| s.id.clone()))
        .collect();
    for t in &mut data.tasks {
        if !valid_tags.contains(&t.tag) {
            t.tag = "none".into();
        }
    }
    data.tasks.retain(|t| !t.title.trim().is_empty());
    data.archives.sort_by(|a, b| b.date.cmp(&a.date));
    data
}

fn apply_daily_rollover(data: &mut AppData, today: &str) -> bool {
    let from_date = data.last_active_date.clone();
    if from_date.is_empty() || today <= from_date.as_str() {
        return false;
    }

    let proj_map: HashMap<String, (String, String)> = data
        .projects
        .iter()
        .map(|p| (p.id.clone(), (p.name.clone(), p.color.clone())))
        .collect();

    let mut pending = Vec::new();
    let mut done_archived = Vec::new();
    for task in data.tasks.drain(..) {
        if task.done {
            let (pname, pcolor) = proj_map
                .get(&task.project_id)
                .cloned()
                .unwrap_or_else(|| ("未分类任务".into(), "#6366F1".into()));
            done_archived.push(ArchivedTask {
                project_name: pname,
                project_color: pcolor,
                title: task.title,
                completed_at: task.completed_at.unwrap_or_else(now_iso_utc),
            });
        } else {
            pending.push(task);
        }
    }

    if !done_archived.is_empty() {
        if let Some(bucket) = data.archives.iter_mut().find(|a| a.date == from_date) {
            bucket.tasks.extend(done_archived);
        } else {
            data.archives.push(DailyArchive {
                date: from_date,
                tasks: done_archived,
            });
        }
        data.archives.sort_by(|a, b| b.date.cmp(&a.date));
    }

    data.tasks = pending;
    data.last_active_date = today.to_string();
    true
}

fn write_data_atomic(data_path: &Path, data: &AppData) -> Result<(), String> {
    if let Some(parent) = data_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {e}"))?;
    }
    let tmp_path = data_path.with_file_name(format!(
        "{}.{}.tmp",
        DATA_FILENAME,
        std::process::id()
    ));
    let serialized = serde_json::to_string_pretty(data)
        .map_err(|e| format!("Failed to serialize JSON: {e}"))?;
    fs::write(&tmp_path, serialized).map_err(|e| format!("Failed to write temp file: {e}"))?;

    let mut last_err = String::new();
    for attempt in 0..5u64 {
        match fs::rename(&tmp_path, data_path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = e.to_string();
                thread::sleep(Duration::from_millis(50 * (attempt + 1)));
            }
        }
    }
    let _ = fs::remove_file(&tmp_path);
    Err(format!("Failed to atomically replace data file: {last_err}"))
}

fn load_quest_data() -> Result<(DataLocation, AppData), String> {
    let loc = resolve_data_location();
    let mut data = if !loc.data_path.exists() {
        let fresh = create_default_app_data(loc.custom_data_dir.clone());
        write_data_atomic(&loc.data_path, &fresh)?;
        fresh
    } else {
        let text = fs::read_to_string(&loc.data_path)
            .map_err(|e| format!("Failed to read {}: {e}", loc.data_path.display()))?;
        let parsed: AppData = serde_json::from_str(&text)
            .map_err(|e| format!("Failed to parse {}: {e}", loc.data_path.display()))?;
        normalize_data(parsed, loc.custom_data_dir.clone())
    };

    let today = today_ymd();
    if apply_daily_rollover(&mut data, &today) {
        write_data_atomic(&loc.data_path, &data)?;
    }

    Ok((loc, data))
}

fn score_match(text: &str, query: &str) -> i32 {
    let q = query.trim().to_lowercase();
    let t = text.trim().to_lowercase();
    if q.is_empty() {
        return 0;
    }
    if t == q {
        return 1000;
    }
    if t.starts_with(&q) {
        return 600 - (t.chars().count() as i32 - q.chars().count() as i32);
    }
    if let Some(byte_idx) = t.find(&q) {
        let char_idx = t[..byte_idx].chars().count() as i32;
        return 350 - char_idx * 5;
    }
    let q_chars: Vec<char> = q.chars().collect();
    let mut qi = 0;
    for ch in t.chars() {
        if qi < q_chars.len() && ch == q_chars[qi] {
            qi += 1;
        }
    }
    if qi == q_chars.len() {
        120
    } else {
        0
    }
}

fn find_project_idx(data: &AppData, identifier: &str) -> Option<usize> {
    let key = identifier.trim();
    if key.is_empty() {
        return None;
    }
    if let Some(idx) = data.projects.iter().position(|p| p.id == key) {
        return Some(idx);
    }
    data.projects
        .iter()
        .enumerate()
        .filter_map(|(idx, p)| {
            let s = score_match(&p.name, key);
            (s > 0).then_some((idx, s, p.order))
        })
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.2.cmp(&a.2)))
        .map(|(idx, _, _)| idx)
}

enum TaskLookup {
    Found(usize),
    Ambiguous(Vec<Value>),
    NotFound,
}

fn find_task_idx(
    data: &AppData,
    task_id: Option<&str>,
    query: Option<&str>,
    include_done: bool,
) -> TaskLookup {
    if let Some(id) = task_id.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(idx) = data.tasks.iter().position(|t| t.id == id) {
            return TaskLookup::Found(idx);
        }
    }
    let q = query.or(task_id).map(str::trim).unwrap_or("");
    if q.is_empty() {
        return TaskLookup::NotFound;
    }

    let mut ranked: Vec<(usize, i32)> = data
        .tasks
        .iter()
        .enumerate()
        .filter(|(_, t)| include_done || !t.done)
        .filter_map(|(idx, t)| {
            let s = score_match(&t.title, q);
            (s > 0).then_some((idx, s))
        })
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));

    if ranked.is_empty() {
        return TaskLookup::NotFound;
    }
    if ranked.len() == 1 || ranked[0].1 == 1000 || ranked[0].1 - ranked[1].1 >= 150 {
        return TaskLookup::Found(ranked[0].0);
    }
    let candidates = ranked
        .iter()
        .take(5)
        .map(|(idx, _)| {
            let t = &data.tasks[*idx];
            json!({ "id": t.id, "title": t.title, "done": t.done })
        })
        .collect();
    TaskLookup::Ambiguous(candidates)
}

fn resolve_status_tag(
    data: &AppData,
    input: Option<&str>,
    strict: bool,
) -> Result<(String, String), String> {
    let raw = input.unwrap_or("none").trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case("none") || raw == "无" || raw == "无标签" {
        return Ok(("none".into(), "无标签".into()));
    }
    if let Some(s) = data
        .statuses
        .iter()
        .find(|s| s.id.eq_ignore_ascii_case(raw))
    {
        return Ok((s.id.clone(), s.label.clone()));
    }
    if let Some(s) = data
        .statuses
        .iter()
        .find(|s| s.label.to_lowercase() == raw.to_lowercase())
    {
        return Ok((s.id.clone(), s.label.clone()));
    }
    if let Some((s, _)) = data
        .statuses
        .iter()
        .filter_map(|s| {
            let sc = score_match(&s.label, raw);
            (sc > 0).then_some((s, sc))
        })
        .max_by_key(|(_, sc)| *sc)
    {
        return Ok((s.id.clone(), s.label.clone()));
    }
    if !strict {
        return Ok(("none".into(), "无标签".into()));
    }
    let avail: Vec<String> = data
        .statuses
        .iter()
        .map(|s| format!("{}({})", s.label, s.id))
        .collect();
    Err(format!(
        "未找到状态「{raw}」。当前可用状态：none, {}",
        avail.join(", ")
    ))
}

fn status_label(data: &AppData, tag_id: &str) -> String {
    if tag_id.is_empty() || tag_id == "none" {
        return "无标签".into();
    }
    data.statuses
        .iter()
        .find(|s| s.id == tag_id)
        .map(|s| s.label.clone())
        .unwrap_or_else(|| tag_id.to_string())
}

fn generate_markdown_report(date: &str, items: &[(String, String)]) -> String {
    let mut lines = vec![format!("### {date} 工作日报")];
    if items.is_empty() {
        lines.push("- 今日暂无已完成任务".into());
        return lines.join("\n");
    }
    let mut order: Vec<String> = Vec::new();
    let mut grouped: HashMap<String, Vec<String>> = HashMap::new();
    for (proj, title) in items {
        let key = if proj.is_empty() {
            "未分类项目".to_string()
        } else {
            proj.clone()
        };
        if !grouped.contains_key(&key) {
            order.push(key.clone());
        }
        grouped.entry(key).or_default().push(title.clone());
    }
    for proj in order {
        lines.push(format!("**{proj}**"));
        if let Some(titles) = grouped.get(&proj) {
            for title in titles {
                lines.push(format!("- [x] {title}"));
            }
        }
    }
    lines.join("\n")
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}
fn arg_bool(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(Value::as_bool)
}

fn op_list_projects() -> Result<Value, String> {
    let (loc, data) = load_quest_data()?;
    let projects: Vec<Value> = data
        .projects
        .iter()
        .map(|p| {
            let total = data.tasks.iter().filter(|t| t.project_id == p.id).count();
            let done = data
                .tasks
                .iter()
                .filter(|t| t.project_id == p.id && t.done)
                .count();
            json!({
                "id": p.id,
                "name": p.name,
                "color": p.color,
                "order": p.order,
                "pendingCount": total - done,
                "doneCount": done,
                "totalCount": total,
            })
        })
        .collect();
    Ok(json!({
        "dataPath": loc.data_path.to_string_lossy(),
        "today": today_ymd(),
        "projects": projects,
    }))
}

fn op_create_project(args: &Value) -> Result<Value, String> {
    let name = arg_str(args, "name").unwrap_or("").trim();
    if name.is_empty() {
        return Err("项目名称不能为空 (name is required)".into());
    }
    let (loc, mut data) = load_quest_data()?;
    if let Some(existing) = data
        .projects
        .iter()
        .find(|p| p.name.to_lowercase() == name.to_lowercase())
    {
        return Ok(json!({
            "created": false,
            "project": existing,
            "message": format!("项目「{}」已存在", existing.name),
        }));
    }
    let color = arg_str(args, "color")
        .filter(|c| is_valid_hex(c))
        .map(str::to_string)
        .unwrap_or_else(|| PROJECT_COLORS[data.projects.len() % PROJECT_COLORS.len()].to_string());
    let proj = Project {
        id: create_id("proj"),
        name: name.to_string(),
        color,
        collapsed: false,
        done_collapsed: false,
        order: data.projects.len() as i64,
    };
    data.projects.push(proj.clone());
    write_data_atomic(&loc.data_path, &data)?;
    Ok(json!({
        "created": true,
        "project": proj,
        "message": format!("已创建项目「{}」", proj.name),
    }))
}

fn op_list_tasks(args: &Value) -> Result<Value, String> {
    let (loc, data) = load_quest_data()?;
    let today = today_ymd();
    let status = arg_str(args, "status").unwrap_or("pending");
    let query = arg_str(args, "query").map(str::trim).filter(|s| !s.is_empty());

    let filter_proj_id = if let Some(p) = arg_str(args, "project").filter(|s| !s.trim().is_empty()) {
        match find_project_idx(&data, p) {
            Some(idx) => Some(data.projects[idx].id.clone()),
            None => {
                return Ok(json!({
                    "dataPath": loc.data_path.to_string_lossy(),
                    "today": today,
                    "count": 0,
                    "tasks": [],
                    "warning": format!("未找到匹配「{p}」的项目"),
                }));
            }
        }
    } else {
        None
    };

    let filter_tag = arg_str(args, "tag")
        .filter(|s| !s.trim().is_empty())
        .map(|raw| resolve_status_tag(&data, Some(raw), false).map(|(id, _)| id))
        .transpose()?;

    let proj_map: HashMap<&str, (&str, &str)> = data
        .projects
        .iter()
        .map(|p| (p.id.as_str(), (p.name.as_str(), p.color.as_str())))
        .collect();

    let tasks: Vec<Value> = data
        .tasks
        .iter()
        .filter(|t| {
            if let Some(ref pid) = filter_proj_id {
                if &t.project_id != pid {
                    return false;
                }
            }
            if status == "pending" && t.done {
                return false;
            }
            if status == "done" && !t.done {
                return false;
            }
            if let Some(ref tag_id) = filter_tag {
                if &t.tag != tag_id {
                    return false;
                }
            }
            if let Some(q) = query {
                if score_match(&t.title, q) == 0 {
                    return false;
                }
            }
            true
        })
        .map(|t| {
            let (pname, pcolor) = proj_map
                .get(t.project_id.as_str())
                .copied()
                .unwrap_or(("未分类任务", "#6366F1"));
            let overdue = if !t.done {
                diff_local_days(&t.created_at, &today).max(0)
            } else {
                0
            };
            json!({
                "id": t.id,
                "title": t.title,
                "note": t.note,
                "projectId": t.project_id,
                "projectName": pname,
                "projectColor": pcolor,
                "tag": t.tag,
                "tagLabel": status_label(&data, &t.tag),
                "done": t.done,
                "createdAt": t.created_at,
                "completedAt": t.completed_at,
                "overdueDays": overdue,
            })
        })
        .collect();

    Ok(json!({
        "dataPath": loc.data_path.to_string_lossy(),
        "today": today,
        "count": tasks.len(),
        "tasks": tasks,
    }))
}

fn resolve_or_create_project(
    data: &mut AppData,
    project_arg: Option<&str>,
    create_if_missing: bool,
) -> (String, String) {
    if let Some(raw) = project_arg.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(idx) = find_project_idx(data, raw) {
            data.projects[idx].collapsed = false;
            return (data.projects[idx].id.clone(), data.projects[idx].name.clone());
        }
        if create_if_missing {
            let proj = Project {
                id: create_id("proj"),
                name: raw.to_string(),
                color: PROJECT_COLORS[data.projects.len() % PROJECT_COLORS.len()].to_string(),
                collapsed: false,
                done_collapsed: false,
                order: data.projects.len() as i64,
            };
            let res = (proj.id.clone(), proj.name.clone());
            data.projects.push(proj);
            return res;
        }
    }
    if data.projects.is_empty() {
        let proj = Project {
            id: create_id("proj"),
            name: "主线任务".into(),
            color: PROJECT_COLORS[0].to_string(),
            collapsed: false,
            done_collapsed: false,
            order: 0,
        };
        let res = (proj.id.clone(), proj.name.clone());
        data.projects.push(proj);
        return res;
    }
    data.projects[0].collapsed = false;
    (data.projects[0].id.clone(), data.projects[0].name.clone())
}

fn split_title_and_note(raw_title: &str, explicit_note: Option<&str>) -> (String, String) {
    let normalized = raw_title.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = normalized.lines();
    let first = lines
        .find(|l| !l.trim().is_empty())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let rest: Vec<&str> = lines.collect();
    let inline_note = rest.join("\n").trim().to_string();
    let final_note = match explicit_note.map(str::trim).filter(|s| !s.is_empty()) {
        Some(n) if inline_note.is_empty() => n.to_string(),
        Some(n) => format!("{inline_note}\n{n}"),
        None => inline_note,
    };
    (first, final_note)
}

fn op_add_task(args: &Value) -> Result<Value, String> {
    let raw_title = arg_str(args, "title").unwrap_or("");
    let (title, note) = split_title_and_note(raw_title, arg_str(args, "note"));
    if title.is_empty() {
        return Err("任务内容不能为空 (title is required)".into());
    }
    let (loc, mut data) = load_quest_data()?;
    let (tag_id, tag_label) = resolve_status_tag(&data, arg_str(args, "tag"), true)?;
    let create_missing = arg_bool(args, "createProjectIfMissing").unwrap_or(false);
    let (project_id, project_name) =
        resolve_or_create_project(&mut data, arg_str(args, "project"), create_missing);

    let min_order = data
        .tasks
        .iter()
        .filter(|t| t.project_id == project_id && !t.done)
        .map(|t| t.order)
        .min()
        .unwrap_or(1);

    let task = Task {
        id: create_id("task"),
        project_id,
        title,
        note,
        tag: tag_id,
        done: false,
        order: min_order - 1,
        created_at: today_ymd(),
        created_at_time: Some(now_iso_utc()),
        completed_at: None,
    };
    data.tasks.insert(0, task.clone());
    write_data_atomic(&loc.data_path, &data)?;

    let mut task_val = serde_json::to_value(&task).unwrap_or_else(|_| json!({}));
    if let Some(obj) = task_val.as_object_mut() {
        obj.insert("projectName".into(), json!(project_name));
        obj.insert("tagLabel".into(), json!(tag_label));
    }
    Ok(json!({
        "task": task_val,
        "message": format!("已添加到「{}」：{}", project_name, task.title),
    }))
}

fn op_batch_add_tasks(args: &Value) -> Result<Value, String> {
    let items = args
        .get("tasks")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or_else(|| "tasks 必须是非空数组".to_string())?;
    let create_missing = arg_bool(args, "createProjectIfMissing").unwrap_or(true);
    let (loc, mut data) = load_quest_data()?;
    let today = today_ymd();
    let mut created = Vec::new();

    for item in items {
        let (title, note) = split_title_and_note(arg_str(item, "title").unwrap_or(""), arg_str(item, "note"));
        if title.is_empty() {
            continue;
        }
        let (tag_id, tag_label) = resolve_status_tag(&data, arg_str(item, "tag"), false)?;
        let (project_id, project_name) =
            resolve_or_create_project(&mut data, arg_str(item, "project"), create_missing);
        let min_order = data
            .tasks
            .iter()
            .filter(|t| t.project_id == project_id && !t.done)
            .map(|t| t.order)
            .min()
            .unwrap_or(1);
        let task = Task {
            id: create_id("task"),
            project_id,
            title,
            note,
            tag: tag_id,
            done: false,
            order: min_order - 1,
            created_at: today.clone(),
            created_at_time: Some(now_iso_utc()),
            completed_at: None,
        };
        data.tasks.insert(0, task.clone());
        let mut tv = serde_json::to_value(&task).unwrap_or_else(|_| json!({}));
        if let Some(obj) = tv.as_object_mut() {
            obj.insert("projectName".into(), json!(project_name));
            obj.insert("tagLabel".into(), json!(tag_label));
        }
        created.push(tv);
    }

    write_data_atomic(&loc.data_path, &data)?;
    Ok(json!({
        "addedCount": created.len(),
        "tasks": created,
        "message": format!("已批量新增 {} 条任务", created.len()),
    }))
}

fn op_update_task(args: &Value) -> Result<Value, String> {
    let (loc, mut data) = load_quest_data()?;
    let idx = match find_task_idx(&data, arg_str(args, "taskId"), arg_str(args, "query"), true) {
        TaskLookup::Found(i) => i,
        TaskLookup::Ambiguous(candidates) => {
            return Ok(json!({
                "updated": false,
                "ambiguous": true,
                "candidates": candidates,
                "message": "匹配到多条相似任务，请传入精确 taskId",
            }));
        }
        TaskLookup::NotFound => {
            return Err(format!(
                "未找到匹配的任务 ({})",
                arg_str(args, "taskId")
                    .or_else(|| arg_str(args, "query"))
                    .unwrap_or("")
            ));
        }
    };

    if let Some(new_title) = arg_str(args, "title").map(str::trim).filter(|s| !s.is_empty()) {
        data.tasks[idx].title = new_title.to_string();
    }
    if let Some(new_note) = arg_str(args, "note") {
        data.tasks[idx].note = new_note.trim().to_string();
    }
    if let Some(raw_tag) = arg_str(args, "tag") {
        let (tag_id, _) = resolve_status_tag(&data, Some(raw_tag), true)?;
        data.tasks[idx].tag = tag_id;
    }
    if let Some(raw_proj) = arg_str(args, "project").map(str::trim).filter(|s| !s.is_empty()) {
        let dest_idx =
            find_project_idx(&data, raw_proj).ok_or_else(|| format!("未找到目标项目「{raw_proj}」"))?;
        data.tasks[idx].project_id = data.projects[dest_idx].id.clone();
    }

    let updated_task = data.tasks[idx].clone();
    let tag_lbl = status_label(&data, &updated_task.tag);
    let proj_name = data
        .projects
        .iter()
        .find(|p| p.id == updated_task.project_id)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "未分类任务".into());

    write_data_atomic(&loc.data_path, &data)?;
    let mut tv = serde_json::to_value(&updated_task).unwrap_or_else(|_| json!({}));
    if let Some(obj) = tv.as_object_mut() {
        obj.insert("projectName".into(), json!(proj_name));
        obj.insert("tagLabel".into(), json!(tag_lbl));
    }
    Ok(json!({
        "updated": true,
        "task": tv,
        "message": format!("已更新任务「{}」", updated_task.title),
    }))
}

fn op_complete_task(args: &Value) -> Result<Value, String> {
    let done = arg_bool(args, "done").unwrap_or(true);
    let (loc, mut data) = load_quest_data()?;
    let task_id = arg_str(args, "taskId");
    let query = arg_str(args, "query");

    let lookup = match find_task_idx(&data, task_id, query, !done) {
        TaskLookup::NotFound => find_task_idx(&data, task_id, query, true),
        other => other,
    };

    let idx = match lookup {
        TaskLookup::Found(i) => i,
        TaskLookup::Ambiguous(candidates) => {
            return Ok(json!({
                "updated": false,
                "ambiguous": true,
                "candidates": candidates,
                "message": "匹配到多条相似任务，请传入精确 taskId",
            }));
        }
        TaskLookup::NotFound => {
            return Err(format!(
                "未找到匹配的任务 ({})",
                task_id.or(query).unwrap_or("")
            ));
        }
    };

    data.tasks[idx].done = done;
    data.tasks[idx].completed_at = if done { Some(now_iso_utc()) } else { None };
    let task = data.tasks[idx].clone();
    let proj_name = data
        .projects
        .iter()
        .find(|p| p.id == task.project_id)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "未分类任务".into());
    write_data_atomic(&loc.data_path, &data)?;

    let mut tv = serde_json::to_value(&task).unwrap_or_else(|_| json!({}));
    if let Some(obj) = tv.as_object_mut() {
        obj.insert("projectName".into(), json!(proj_name));
    }
    Ok(json!({
        "updated": true,
        "task": tv,
        "message": if done {
            format!("已完成任务「{}」", task.title)
        } else {
            format!("已恢复待办「{}」", task.title)
        },
    }))
}

fn op_delete_task(args: &Value) -> Result<Value, String> {
    let (loc, mut data) = load_quest_data()?;
    let idx = match find_task_idx(&data, arg_str(args, "taskId"), arg_str(args, "query"), true) {
        TaskLookup::Found(i) => i,
        TaskLookup::Ambiguous(candidates) => {
            return Ok(json!({
                "deleted": false,
                "ambiguous": true,
                "candidates": candidates,
                "message": "匹配到多条相似任务，请传入精确 taskId 以避免误删",
            }));
        }
        TaskLookup::NotFound => {
            return Err(format!(
                "未找到匹配的任务 ({})",
                arg_str(args, "taskId")
                    .or_else(|| arg_str(args, "query"))
                    .unwrap_or("")
            ));
        }
    };

    let removed = data.tasks.remove(idx);
    write_data_atomic(&loc.data_path, &data)?;
    Ok(json!({
        "deleted": true,
        "task": removed,
        "message": format!("已删除任务「{}」", removed.title),
    }))
}

fn op_get_daily_report(args: &Value) -> Result<Value, String> {
    let (_, data) = load_quest_data()?;
    let today = today_ymd();
    let target_date = arg_str(args, "date")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&today);

    let items: Vec<(String, String)> = if target_date == today {
        let proj_map: HashMap<&str, &str> = data
            .projects
            .iter()
            .map(|p| (p.id.as_str(), p.name.as_str()))
            .collect();
        let mut done_tasks: Vec<&Task> = data.tasks.iter().filter(|t| t.done).collect();
        done_tasks.sort_by(|a, b| a.completed_at.cmp(&b.completed_at));
        done_tasks
            .into_iter()
            .map(|t| {
                let pname = proj_map
                    .get(t.project_id.as_str())
                    .copied()
                    .unwrap_or("未分类任务");
                (pname.to_string(), t.title.clone())
            })
            .collect()
    } else {
        data.archives
            .iter()
            .find(|a| a.date == target_date)
            .map(|a| {
                a.tasks
                    .iter()
                    .map(|t| (t.project_name.clone(), t.title.clone()))
                    .collect()
            })
            .unwrap_or_default()
    };

    let markdown = generate_markdown_report(target_date, &items);
    Ok(json!({
        "date": target_date,
        "count": items.len(),
        "markdown": markdown,
    }))
}

fn op_list_archives() -> Result<Value, String> {
    let (_, data) = load_quest_data()?;
    let today = today_ymd();
    let today_done = data.tasks.iter().filter(|t| t.done).count();
    let archives: Vec<Value> = data
        .archives
        .iter()
        .map(|a| json!({ "date": a.date, "count": a.tasks.len() }))
        .collect();
    Ok(json!({
        "today": today,
        "todayDoneCount": today_done,
        "archives": archives,
    }))
}

fn op_list_statuses() -> Result<Value, String> {
    let (loc, data) = load_quest_data()?;
    Ok(json!({
        "dataPath": loc.data_path.to_string_lossy(),
        "statuses": data.statuses,
    }))
}

fn op_manage_status(args: &Value) -> Result<Value, String> {
    let action = arg_str(args, "action").unwrap_or("add");
    let (loc, mut data) = load_quest_data()?;

    match action {
        "add" => {
            let label = arg_str(args, "label").unwrap_or("").trim();
            if label.is_empty() {
                return Err("新增状态需要提供名称 (label)".into());
            }
            if let Some(existing) = data
                .statuses
                .iter()
                .find(|s| s.label.to_lowercase() == label.to_lowercase())
            {
                return Ok(json!({
                    "changed": false,
                    "status": existing,
                    "message": format!("状态「{}」已存在", existing.label),
                }));
            }
            let id = arg_str(args, "id")
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s != "none")
                .map(str::to_string)
                .unwrap_or_else(|| create_id("status"));
            let color = arg_str(args, "color")
                .filter(|c| is_valid_hex(c))
                .map(str::to_string)
                .unwrap_or_else(|| {
                    PROJECT_COLORS[data.statuses.len() % PROJECT_COLORS.len()].to_string()
                });
            let status = StatusTagDefinition {
                id,
                label: label.to_string(),
                color,
                pulse: arg_bool(args, "pulse").unwrap_or(false),
            };
            data.statuses.push(status.clone());
            write_data_atomic(&loc.data_path, &data)?;
            Ok(json!({
                "changed": true,
                "status": status,
                "message": format!("已新增状态「{}」({})", status.label, status.id),
            }))
        }
        "update" => {
            let target_key = arg_str(args, "id").or_else(|| arg_str(args, "label"));
            let (target_id, _) = resolve_status_tag(&data, target_key, true)?;
            if target_id == "none" {
                return Err("无法修改无标签状态".into());
            }
            let item = data
                .statuses
                .iter_mut()
                .find(|s| s.id == target_id)
                .ok_or_else(|| "未找到目标状态".to_string())?;
            if let Some(l) = arg_str(args, "label").map(str::trim).filter(|s| !s.is_empty()) {
                item.label = l.to_string();
            }
            if let Some(c) = arg_str(args, "color").filter(|c| is_valid_hex(c)) {
                item.color = c.to_string();
            }
            if let Some(p) = arg_bool(args, "pulse") {
                item.pulse = p;
            }
            let updated = item.clone();
            write_data_atomic(&loc.data_path, &data)?;
            Ok(json!({
                "changed": true,
                "status": updated,
                "message": format!("已更新状态「{}」", updated.label),
            }))
        }
        "delete" => {
            let target_key = arg_str(args, "id").or_else(|| arg_str(args, "label"));
            let (target_id, _) = resolve_status_tag(&data, target_key, true)?;
            if target_id == "none" {
                return Err("无法删除无标签状态".into());
            }
            let idx = data
                .statuses
                .iter()
                .position(|s| s.id == target_id)
                .ok_or_else(|| "未找到目标状态".to_string())?;
            let removed = data.statuses.remove(idx);
            for t in &mut data.tasks {
                if t.tag == removed.id {
                    t.tag = "none".into();
                }
            }
            write_data_atomic(&loc.data_path, &data)?;
            Ok(json!({
                "changed": true,
                "status": removed,
                "message": format!("已删除状态「{}」", removed.label),
            }))
        }
        other => Err(format!("未知操作 \"{other}\"，允许值：add | update | delete")),
    }
}

fn dispatch_tool(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "list_projects" => op_list_projects(),
        "create_project" => op_create_project(args),
        "list_tasks" => op_list_tasks(args),
        "add_task" => op_add_task(args),
        "batch_add_tasks" => op_batch_add_tasks(args),
        "update_task" => op_update_task(args),
        "complete_task" => op_complete_task(args),
        "delete_task" => op_delete_task(args),
        "get_daily_report" => op_get_daily_report(args),
        "list_archives" => op_list_archives(),
        "list_statuses" => op_list_statuses(),
        "manage_status" => op_manage_status(args),
        "agent_start" => crate::agents::op_agent_start(args),
        "agent_update" => crate::agents::op_agent_update(args),
        "agent_list" => crate::agents::op_agent_list(),
        "agent_dismiss" => crate::agents::op_agent_dismiss(args),
        _ => Err(format!("Unknown tool: {name}")),
    }
}

fn tools_schema() -> Value {
    json!([
        {
            "name": "list_projects",
            "description": "List all QuestNote projects with their theme color, display order, and pending/completed task counts.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "create_project",
            "description": "Create a new QuestNote project group (Main Quest / Side Quest category).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Project name." },
                    "color": { "type": "string", "description": "Optional hex color like \"#6366F1\"." }
                },
                "required": ["name"],
                "additionalProperties": false
            }
        },
        {
            "name": "list_tasks",
            "description": "List tasks in QuestNote. Supports filtering by project name/ID, completion status, custom status tag, or keyword.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": { "type": "string", "description": "Optional project name (fuzzy match) or ID." },
                    "status": { "type": "string", "enum": ["pending", "done", "all"], "description": "Defaults to \"pending\"." },
                    "tag": { "type": "string", "description": "Optional status tag ID or custom status label." },
                    "query": { "type": "string", "description": "Optional keyword in task titles." }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "add_task",
            "description": "Add a new task to QuestNote. Appears live in the desktop HUD panel.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Task title/content." },
                    "note": { "type": "string", "description": "Optional multiline notes, caveats, or sub-details." },
                    "project": { "type": "string", "description": "Optional target project name (fuzzy match) or ID." },
                    "tag": { "type": "string", "description": "Optional status tag ID or custom label (default \"none\")." },
                    "createProjectIfMissing": { "type": "boolean", "description": "Create the project if it does not exist." }
                },
                "required": ["title"],
                "additionalProperties": false
            }
        },
        {
            "name": "batch_add_tasks",
            "description": "Add multiple tasks at once.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tasks": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "title": { "type": "string" },
                                "note": { "type": "string" },
                                "project": { "type": "string" },
                                "tag": { "type": "string" }
                            },
                            "required": ["title"],
                            "additionalProperties": false
                        }
                    },
                    "createProjectIfMissing": { "type": "boolean" }
                },
                "required": ["tasks"],
                "additionalProperties": false
            }
        },
        {
            "name": "update_task",
            "description": "Update a task title, notes/caveats, custom status tag, or move it to another project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "taskId": { "type": "string", "description": "Exact task ID." },
                    "query": { "type": "string", "description": "Fuzzy keyword matching task title." },
                    "title": { "type": "string", "description": "New task title." },
                    "note": { "type": "string", "description": "New multiline note/caveats (pass empty string to clear)." },
                    "tag": { "type": "string", "description": "New status tag ID, custom label, or \"none\"." },
                    "project": { "type": "string", "description": "Target project name or ID." }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "complete_task",
            "description": "Mark a task completed (triggers live 250ms RPG strikethrough animation on desktop HUD) or reopen with done=false.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "taskId": { "type": "string" },
                    "query": { "type": "string" },
                    "done": { "type": "boolean" }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "delete_task",
            "description": "Permanently delete a task by taskId or unique title keyword.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "taskId": { "type": "string" },
                    "query": { "type": "string" }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "get_daily_report",
            "description": "Generate the grouped Markdown daily work report for today (default) or an archived date (YYYY-MM-DD).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "description": "Optional YYYY-MM-DD date." }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "list_archives",
            "description": "List available historical archive dates and completed task counts.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "list_statuses",
            "description": "List all configured custom task status definitions (id, label, color, pulse).",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "manage_status",
            "description": "Create, update, or delete custom task status definitions (synced live with desktop QuestNote HUD).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["add", "update", "delete"] },
                    "id": { "type": "string" },
                    "label": { "type": "string" },
                    "color": { "type": "string" },
                    "pulse": { "type": "boolean" }
                },
                "required": ["action"],
                "additionalProperties": false
            }
        },
        {
            "name": "agent_start",
            "description": "Register or activate an AI agent conversation session on the QuestNote desktop live HUD (supports multiple concurrent sessions per agent). Returns sessionId for subsequent agent_update calls.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "agent": { "type": "string", "description": "Agent name, e.g. \"Codex\", \"Claude Code\", \"Antigravity\"." },
                    "sessionId": { "type": "string", "description": "Optional unique conversation/session ID. Auto-generated if omitted." },
                    "workspace": { "type": "string", "description": "Optional short project/workspace name, e.g. \"Swap\", \"GMX\"." },
                    "cwd": { "type": "string", "description": "Optional working directory path." },
                    "title": { "type": "string", "description": "Short 1-line summary of what this conversation is working on." },
                    "summary": { "type": "string", "description": "Current progress or sub-step details." },
                    "taskId": { "type": "string", "description": "Optional related QuestNote task ID." }
                },
                "required": ["agent", "title"],
                "additionalProperties": false
            }
        },
        {
            "name": "agent_update",
            "description": "Update an active AI agent session's status (running | needs_input | done | error) and progress/conclusion summary on the desktop HUD. Setting needs_input or done triggers a lightweight alert + OS notification; cards stay until the user manually closes them.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string", "description": "Session ID returned by agent_start." },
                    "status": { "type": "string", "enum": ["running", "needs_input", "done", "error"], "description": "Live session status." },
                    "title": { "type": "string", "description": "Optional updated short title." },
                    "summary": { "type": "string", "description": "Progress update, question needing user input, or completion summary." },
                    "workspace": { "type": "string" },
                    "taskId": { "type": "string" }
                },
                "required": ["sessionId"],
                "additionalProperties": false
            }
        },
        {
            "name": "agent_list",
            "description": "List all active AI agent sessions currently displayed on the QuestNote workbench.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "agent_dismiss",
            "description": "Manually dismiss an agent session card (or clearDone: true to clear completed cards). Normally the user closes cards manually after review.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "clearDone": { "type": "boolean" }
                },
                "additionalProperties": false
            }
        }
    ])
}

fn send_json(stdout: &mut io::BufWriter<io::StdoutLock<'_>>, value: &Value) {
    if let Ok(line) = serde_json::to_string(value) {
        let _ = writeln!(stdout, "{line}");
        let _ = stdout.flush();
    }
}

pub fn run_mcp_server() {
    let stdin = io::stdin();
    let stdout_handle = io::stdout();
    let mut stdout = io::BufWriter::new(stdout_handle.lock());

    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let Some(id) = msg.get("id").filter(|v| !v.is_null()).cloned() else {
            // Notification (no id) -> no response
            continue;
        };
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));

        let response = match method {
            "initialize" => {
                let requested = params.get("protocolVersion").and_then(Value::as_str);
                let version = match requested {
                    Some("2024-11-05") | Some("2025-03-26") | Some("2025-06-18") => {
                        requested.unwrap()
                    }
                    _ => DEFAULT_PROTOCOL_VERSION,
                };
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": version,
                        "capabilities": {
                            "tools": { "listChanged": false },
                            "resources": { "subscribe": false, "listChanged": false }
                        },
                        "serverInfo": {
                            "name": "questnote-mcp",
                            "version": env!("CARGO_PKG_VERSION")
                        },
                        "instructions": "QuestNote built-in native MCP Server. Use list_tasks / list_projects / list_statuses to inspect current quests, add_task / batch_add_tasks to add todos, update_task to switch custom status tags, complete_task to check off finished quests (animates live on desktop HUD), manage_status to customize statuses, and get_daily_report for Markdown reports."
                    }
                })
            }
            "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "tools": tools_schema() }
            }),
            "tools/call" => {
                let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let tool_args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                match dispatch_tool(tool_name, &tool_args) {
                    Ok(payload) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
                            }],
                            "isError": false
                        }
                    }),
                    Err(err) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": format!("Error: {err}")
                            }],
                            "isError": true
                        }
                    }),
                }
            }
            "resources/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "resources": [
                        {
                            "uri": "questnote://state",
                            "name": "QuestNote Active State",
                            "description": "Current projects, statuses, and active tasks in QuestNote as JSON.",
                            "mimeType": "application/json"
                        },
                        {
                            "uri": "questnote://report/today",
                            "name": "Today Markdown Daily Report",
                            "description": "Today's completed tasks formatted as a Markdown daily report.",
                            "mimeType": "text/markdown"
                        }
                    ]
                }
            }),
            "resources/read" => {
                let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
                match uri {
                    "questnote://state" => {
                        let projects = op_list_projects().unwrap_or_else(|_| json!({}));
                        let tasks = op_list_tasks(&json!({ "status": "all" }))
                            .ok()
                            .and_then(|v| v.get("tasks").cloned())
                            .unwrap_or_else(|| json!([]));
                        let statuses = op_list_statuses()
                            .ok()
                            .and_then(|v| v.get("statuses").cloned())
                            .unwrap_or_else(|| json!([]));
                        let mut state = projects;
                        if let Some(obj) = state.as_object_mut() {
                            obj.insert("statuses".into(), statuses);
                            obj.insert("tasks".into(), tasks);
                        }
                        json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "contents": [{
                                    "uri": uri,
                                    "mimeType": "application/json",
                                    "text": serde_json::to_string_pretty(&state).unwrap_or_default()
                                }]
                            }
                        })
                    }
                    "questnote://report/today" => {
                        let md = op_get_daily_report(&json!({}))
                            .ok()
                            .and_then(|v| v.get("markdown").and_then(Value::as_str).map(str::to_string))
                            .unwrap_or_default();
                        json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "contents": [{
                                    "uri": uri,
                                    "mimeType": "text/markdown",
                                    "text": md
                                }]
                            }
                        })
                    }
                    _ => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32002, "message": format!("Resource not found: {uri}") }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }),
        };

        send_json(&mut stdout, &response);
    }
}
