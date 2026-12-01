import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

export const APP_IDENTIFIER = 'com.questnote.desktop';
export const DATA_FILENAME = 'questnote-data.json';
export const CONFIG_FILENAME = 'questnote-config.json';

export const PROJECT_COLORS = [
  '#6366F1',
  '#10B981',
  '#F59E0B',
  '#F43F5E',
  '#06B6D4',
  '#A855F7',
  '#F97316',
  '#38BDF8',
];

export const DEFAULT_STATUS_TAGS = [
  { id: 'ai_running', label: 'AI跑中', color: '#38BDF8', pulse: true },
  { id: 'review', label: '待验收', color: '#F59E0B', pulse: false },
  { id: 'blocked', label: '阻塞', color: '#F43F5E', pulse: false },
];

function cloneDefaultStatuses() {
  return DEFAULT_STATUS_TAGS.map((s) => ({ ...s }));
}

export function getLocalDateString(date = new Date()) {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, '0');
  const day = String(date.getDate()).padStart(2, '0');
  return `${year}-${month}-${day}`;
}

export function diffLocalDays(fromYmd, toYmd) {
  const m1 = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(fromYmd || '').trim());
  const m2 = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(toYmd || '').trim());
  if (!m1 || !m2) return 0;
  const utc1 = Date.UTC(Number(m1[1]), Number(m1[2]) - 1, Number(m1[3]));
  const utc2 = Date.UTC(Number(m2[1]), Number(m2[2]) - 1, Number(m2[3]));
  return Math.floor((utc2 - utc1) / (24 * 60 * 60 * 1000));
}

export function createId(prefix) {
  return `${prefix}_${crypto.randomUUID().slice(0, 8)}`;
}

/**
 * Matches Tauri 2.0 `appDataDir()` for `com.questnote.desktop` across Windows/macOS/Linux.
 */
export function getDefaultAppDataDir() {
  if (process.env.QUESTNOTE_APPDATA_DIR) {
    return path.resolve(process.env.QUESTNOTE_APPDATA_DIR);
  }
  const platform = process.platform;
  if (platform === 'win32') {
    const appData = process.env.APPDATA || path.join(os.homedir(), 'AppData', 'Roaming');
    return path.join(appData, APP_IDENTIFIER);
  }
  if (platform === 'darwin') {
    return path.join(os.homedir(), 'Library', 'Application Support', APP_IDENTIFIER);
  }
  const xdg = process.env.XDG_DATA_HOME || path.join(os.homedir(), '.local', 'share');
  return path.join(xdg, APP_IDENTIFIER);
}

/**
 * Resolves active data directory respecting `QUESTNOTE_DATA_DIR` env and `questnote-config.json`.
 */
export function resolveDataLocation() {
  if (process.env.QUESTNOTE_DATA_DIR && process.env.QUESTNOTE_DATA_DIR.trim()) {
    const customDir = path.resolve(process.env.QUESTNOTE_DATA_DIR.trim());
    return {
      appDataDir: getDefaultAppDataDir(),
      dataDir: customDir,
      dataPath: path.join(customDir, DATA_FILENAME),
      customDataDir: customDir,
    };
  }

  const appDataDir = getDefaultAppDataDir();
  const cfgPath = path.join(appDataDir, CONFIG_FILENAME);
  let customDataDir = null;

  if (fs.existsSync(cfgPath)) {
    try {
      const parsed = JSON.parse(fs.readFileSync(cfgPath, 'utf8'));
      if (typeof parsed?.customDataDir === 'string' && parsed.customDataDir.trim()) {
        const candidate = parsed.customDataDir.trim();
        if (fs.existsSync(candidate) && fs.statSync(candidate).isDirectory()) {
          customDataDir = candidate;
        }
      }
    } catch {
      // Fall back to default appDataDir safely
    }
  }

  const dataDir = customDataDir || appDataDir;
  return {
    appDataDir,
    dataDir,
    dataPath: path.join(dataDir, DATA_FILENAME),
    customDataDir,
  };
}

export function createDefaultAppData(customDataDir = null) {
  const today = getLocalDateString();
  const mainProjId = createId('proj');
  return {
    version: 1,
    lastActiveDate: today,
    statuses: cloneDefaultStatuses(),
    projects: [
      {
        id: mainProjId,
        name: '主线任务',
        color: '#6366F1',
        collapsed: false,
        doneCollapsed: false,
        order: 0,
      },
    ],
    tasks: [],
    archives: [],
    settings: {
      alwaysOnTop: false,
      unfocusedOpacity: 0.65,
      globalShortcut: 'CommandOrControl+Shift+Space',
      customDataDir,
    },
  };
}

export function normalizeAppData(raw, customDataDir = null) {
  const today = getLocalDateString();
  if (!raw || typeof raw !== 'object') {
    return createDefaultAppData(customDataDir);
  }

  const rawSettings = raw.settings && typeof raw.settings === 'object' ? raw.settings : {};
  const rawOpacity = Number(rawSettings.unfocusedOpacity);
  const unfocusedOpacity = Number.isFinite(rawOpacity)
    ? Math.min(1, Math.max(0.3, Math.round(rawOpacity * 100) / 100))
    : 0.65;

  const statuses = Array.isArray(raw.statuses)
    ? raw.statuses
        .filter((s) => s && typeof s === 'object')
        .map((s) => ({
          id:
            typeof s.id === 'string' && s.id.trim() && s.id.trim() !== 'none'
              ? s.id.trim()
              : createId('status'),
          label: typeof s.label === 'string' && s.label.trim() ? s.label.trim() : '自定义状态',
          color:
            typeof s.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(s.color)
              ? s.color
              : '#38BDF8',
          pulse: Boolean(s.pulse),
        }))
        .filter((item, idx, arr) => arr.findIndex((x) => x.id === item.id) === idx)
    : cloneDefaultStatuses();

  const validTagIds = new Set(['none', ...statuses.map((s) => s.id)]);

  const projects = Array.isArray(raw.projects)
    ? raw.projects
        .filter((p) => p && typeof p === 'object')
        .map((p, idx) => ({
          id: typeof p.id === 'string' && p.id ? p.id : createId('proj'),
          name: typeof p.name === 'string' && p.name.trim() ? p.name.trim() : `项目 ${idx + 1}`,
          color:
            typeof p.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(p.color)
              ? p.color
              : '#6366F1',
          collapsed: Boolean(p.collapsed),
          doneCollapsed: Boolean(p.doneCollapsed),
          order: typeof p.order === 'number' && Number.isFinite(p.order) ? p.order : idx,
        }))
        .sort((a, b) => a.order - b.order)
        .map((p, idx) => ({ ...p, order: idx }))
    : [];

  const tasks = Array.isArray(raw.tasks)
    ? raw.tasks
        .filter((t) => t && typeof t === 'object')
        .map((t, idx) => ({
          id: typeof t.id === 'string' && t.id ? t.id : createId('task'),
          projectId: typeof t.projectId === 'string' ? t.projectId : projects[0]?.id ?? '',
          title: typeof t.title === 'string' ? t.title : '',
          note: typeof t.note === 'string' ? t.note : '',
          tag: typeof t.tag === 'string' && validTagIds.has(t.tag) ? t.tag : 'none',
          done: Boolean(t.done),
          order: typeof t.order === 'number' && Number.isFinite(t.order) ? t.order : idx,
          createdAt:
            typeof t.createdAt === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(t.createdAt)
              ? t.createdAt
              : today,
          createdAtTime:
            typeof t.createdAtTime === 'string' && t.createdAtTime.trim()
              ? t.createdAtTime
              : null,
          completedAt: typeof t.completedAt === 'string' ? t.completedAt : null,
        }))
        .filter((t) => t.title.trim().length > 0)
    : [];

  const archives = Array.isArray(raw.archives)
    ? raw.archives
        .filter((a) => a && typeof a === 'object')
        .map((a) => ({
          date: typeof a.date === 'string' ? a.date : today,
          tasks: Array.isArray(a.tasks)
            ? a.tasks
                .filter((item) => item && typeof item === 'object')
                .map((item) => ({
                  projectName:
                    typeof item.projectName === 'string' ? item.projectName : '未分类项目',
                  projectColor:
                    typeof item.projectColor === 'string' ? item.projectColor : '#6366F1',
                  title: typeof item.title === 'string' ? item.title : '',
                  completedAt:
                    typeof item.completedAt === 'string'
                      ? item.completedAt
                      : new Date().toISOString(),
                }))
                .filter((item) => item.title.trim().length > 0)
            : [],
        }))
        .sort((a, b) => b.date.localeCompare(a.date))
    : [];

  return {
    version: typeof raw.version === 'number' && Number.isFinite(raw.version) ? raw.version : 1,
    lastActiveDate:
      typeof raw.lastActiveDate === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(raw.lastActiveDate)
        ? raw.lastActiveDate
        : today,
    statuses,
    projects,
    tasks,
    archives,
    settings: {
      alwaysOnTop: Boolean(rawSettings.alwaysOnTop),
      unfocusedOpacity,
      globalShortcut:
        typeof rawSettings.globalShortcut === 'string' && rawSettings.globalShortcut.trim()
          ? rawSettings.globalShortcut.trim()
          : 'CommandOrControl+Shift+Space',
      customDataDir:
        customDataDir !== null
          ? customDataDir
          : typeof rawSettings.customDataDir === 'string' && rawSettings.customDataDir.trim()
            ? rawSettings.customDataDir.trim()
            : null,
    },
  };
}

export function applyDailyRollover(data, today = getLocalDateString()) {
  const fromDate = data.lastActiveDate;
  if (!fromDate || today <= fromDate) {
    return { changed: false, archivedCount: 0, rolledOverCount: 0 };
  }

  const projectMap = new Map(data.projects.map((p) => [p.id, p]));
  const doneTasks = data.tasks.filter((t) => t.done);
  const pendingTasks = data.tasks.filter((t) => !t.done);

  if (doneTasks.length > 0) {
    const archiveByDate = new Map(
      data.archives.map((a) => [a.date, { date: a.date, tasks: [...a.tasks] }])
    );
    for (const task of doneTasks) {
      let bucket = archiveByDate.get(fromDate);
      if (!bucket) {
        bucket = { date: fromDate, tasks: [] };
        archiveByDate.set(fromDate, bucket);
      }
      const proj = projectMap.get(task.projectId);
      bucket.tasks.push({
        projectName: proj?.name ?? '未分类任务',
        projectColor: proj?.color ?? '#6366F1',
        title: task.title,
        completedAt: task.completedAt ?? new Date().toISOString(),
      });
    }
    data.archives = Array.from(archiveByDate.values()).sort((a, b) =>
      b.date.localeCompare(a.date)
    );
  }

  data.tasks = pendingTasks;
  data.lastActiveDate = today;
  return {
    changed: true,
    archivedCount: doneTasks.length,
    rolledOverCount: pendingTasks.length,
  };
}

function sleepSync(ms) {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
}

export function writeDataAtomic(dataPath, data) {
  const dir = path.dirname(dataPath);
  fs.mkdirSync(dir, { recursive: true });
  const tmpPath = `${dataPath}.${process.pid}.tmp`;
  const serialized = JSON.stringify(data, null, 2);
  fs.writeFileSync(tmpPath, serialized, 'utf8');

  let lastErr;
  for (let attempt = 0; attempt < 5; attempt++) {
    try {
      fs.renameSync(tmpPath, dataPath);
      return;
    } catch (err) {
      lastErr = err;
      sleepSync(50 * (attempt + 1));
    }
  }
  try {
    fs.unlinkSync(tmpPath);
  } catch {
    // ignore cleanup error
  }
  throw lastErr;
}

export function loadQuestData() {
  const loc = resolveDataLocation();
  let data;
  if (!fs.existsSync(loc.dataPath)) {
    data = createDefaultAppData(loc.customDataDir);
    writeDataAtomic(loc.dataPath, data);
  } else {
    const raw = JSON.parse(fs.readFileSync(loc.dataPath, 'utf8'));
    data = normalizeAppData(raw, loc.customDataDir);
  }

  const rollover = applyDailyRollover(data);
  if (rollover.changed) {
    writeDataAtomic(loc.dataPath, data);
  }

  return { loc, data };
}

function scoreMatch(text, query) {
  const q = String(query || '').trim().toLowerCase();
  const t = String(text || '').trim().toLowerCase();
  if (!q) return 0;
  if (t === q) return 1000;
  if (t.startsWith(q)) return 600 - (t.length - q.length);
  const idx = t.indexOf(q);
  if (idx !== -1) return 350 - idx * 5;
  let qi = 0;
  for (let i = 0; i < t.length && qi < q.length; i++) {
    if (t[i] === q[qi]) qi++;
  }
  return qi === q.length ? 120 : 0;
}

export function findProject(data, identifier) {
  if (!identifier || !String(identifier).trim()) return null;
  const key = String(identifier).trim();
  const byId = data.projects.find((p) => p.id === key);
  if (byId) return byId;

  const ranked = data.projects
    .map((p) => ({ p, score: scoreMatch(p.name, key) }))
    .filter((item) => item.score > 0)
    .sort((a, b) => b.score - a.score || a.p.order - b.p.order);

  return ranked[0]?.p ?? null;
}

export function findTask(data, { taskId, query, includeDone = true } = {}) {
  if (taskId && String(taskId).trim()) {
    const exact = data.tasks.find((t) => t.id === String(taskId).trim());
    if (exact) return { task: exact, candidates: [exact] };
  }

  const q = String(query || taskId || '').trim();
  if (!q) return { task: null, candidates: [] };

  const pool = includeDone ? data.tasks : data.tasks.filter((t) => !t.done);
  const ranked = pool
    .map((t) => ({ t, score: scoreMatch(t.title, q) }))
    .filter((item) => item.score > 0)
    .sort((a, b) => b.score - a.score);

  if (ranked.length === 0) return { task: null, candidates: [] };
  if (ranked.length === 1 || ranked[0].score === 1000 || ranked[0].score - ranked[1].score >= 150) {
    return { task: ranked[0].t, candidates: ranked.map((r) => r.t) };
  }
  return { task: null, candidates: ranked.slice(0, 5).map((r) => r.t), ambiguous: true };
}

export function generateMarkdownReport(date, items) {
  const lines = [`### ${date} 工作日报`];
  if (!items || items.length === 0) {
    lines.push('- 今日暂无已完成任务');
    return lines.join('\n');
  }
  const grouped = new Map();
  for (const item of items) {
    const key = item.projectName || '未分类项目';
    if (!grouped.has(key)) grouped.set(key, []);
    grouped.get(key).push(item.title);
  }
  for (const [projectName, titles] of grouped.entries()) {
    lines.push(`**${projectName}**`);
    for (const title of titles) {
      lines.push(`- [x] ${title}`);
    }
  }
  return lines.join('\n');
}

export function resolveStatusTag(data, input, { strict = true } = {}) {
  const raw = String(input ?? 'none').trim();
  if (!raw || raw.toLowerCase() === 'none' || raw === '无' || raw === '无标签') {
    return { id: 'none', label: '无标签' };
  }
  const byId = data.statuses.find((s) => s.id.toLowerCase() === raw.toLowerCase());
  if (byId) return byId;

  const byExactLabel = data.statuses.find((s) => s.label.toLowerCase() === raw.toLowerCase());
  if (byExactLabel) return byExactLabel;

  const ranked = data.statuses
    .map((s) => ({ s, score: scoreMatch(s.label, raw) }))
    .filter((item) => item.score > 0)
    .sort((a, b) => b.score - a.score);
  if (ranked.length > 0) return ranked[0].s;

  if (!strict) return { id: 'none', label: '无标签' };
  const available = data.statuses.map((s) => `${s.label}(${s.id})`).join(', ');
  throw new Error(`未找到状态「${raw}」。当前可用状态：none, ${available}`);
}

export function getStatusLabel(data, tagId) {
  if (!tagId || tagId === 'none') return '无标签';
  return data.statuses.find((s) => s.id === tagId)?.label ?? tagId;
}

export function opListStatuses() {
  const { loc, data } = loadQuestData();
  return {
    dataPath: loc.dataPath,
    statuses: data.statuses,
  };
}

export function opManageStatus({ action = 'add', id, label, color, pulse } = {}) {
  const { loc, data } = loadQuestData();
  if (action === 'add') {
    const cleanLabel = String(label || '').trim();
    if (!cleanLabel) throw new Error('新增状态需要提供名称 (label)');
    const existing = data.statuses.find(
      (s) => s.label.toLowerCase() === cleanLabel.toLowerCase()
    );
    if (existing) {
      return { changed: false, status: existing, message: `状态「${existing.label}」已存在` };
    }
    const status = {
      id:
        typeof id === 'string' && id.trim() && id.trim() !== 'none'
          ? id.trim()
          : createId('status'),
      label: cleanLabel,
      color:
        typeof color === 'string' && /^#[0-9a-fA-F]{6}$/.test(color)
          ? color
          : PROJECT_COLORS[data.statuses.length % PROJECT_COLORS.length],
      pulse: Boolean(pulse),
    };
    data.statuses.push(status);
    writeDataAtomic(loc.dataPath, data);
    return { changed: true, status, message: `已新增状态「${status.label}」(${status.id})` };
  }

  if (action === 'update') {
    const target = resolveStatusTag(data, id || label);
    if (target.id === 'none') throw new Error('无法修改无标签状态');
    const item = data.statuses.find((s) => s.id === target.id);
    if (!item) throw new Error('未找到目标状态');
    if (typeof label === 'string' && label.trim()) item.label = label.trim();
    if (typeof color === 'string' && /^#[0-9a-fA-F]{6}$/.test(color)) item.color = color;
    if (typeof pulse === 'boolean') item.pulse = pulse;
    writeDataAtomic(loc.dataPath, data);
    return { changed: true, status: item, message: `已更新状态「${item.label}」` };
  }

  if (action === 'delete') {
    const target = resolveStatusTag(data, id || label);
    if (target.id === 'none') throw new Error('无法删除无标签状态');
    const idx = data.statuses.findIndex((s) => s.id === target.id);
    if (idx === -1) throw new Error('未找到目标状态');
    const [removed] = data.statuses.splice(idx, 1);
    for (const t of data.tasks) {
      if (t.tag === removed.id) t.tag = 'none';
    }
    writeDataAtomic(loc.dataPath, data);
    return { changed: true, status: removed, message: `已删除状态「${removed.label}」` };
  }

  throw new Error(`未知操作 "${action}"，允许值：add | update | delete`);
}

// --- High-level Domain Operations (Shared by MCP Server & CLI) ---

export function opListProjects() {
  const { loc, data } = loadQuestData();
  const projects = [...data.projects]
    .sort((a, b) => a.order - b.order)
    .map((p) => {
      const projTasks = data.tasks.filter((t) => t.projectId === p.id);
      const done = projTasks.filter((t) => t.done).length;
      const pending = projTasks.length - done;
      return {
        id: p.id,
        name: p.name,
        color: p.color,
        order: p.order,
        pendingCount: pending,
        doneCount: done,
        totalCount: projTasks.length,
      };
    });
  return { dataPath: loc.dataPath, today: getLocalDateString(), projects };
}

export function opCreateProject({ name, color } = {}) {
  const clean = String(name || '').trim();
  if (!clean) throw new Error('项目名称不能为空 (name is required)');

  const { loc, data } = loadQuestData();
  const existing = data.projects.find((p) => p.name.toLowerCase() === clean.toLowerCase());
  if (existing) {
    return { created: false, project: existing, message: `项目「${existing.name}」已存在` };
  }

  const pickedColor =
    typeof color === 'string' && /^#[0-9a-fA-F]{6}$/.test(color)
      ? color
      : PROJECT_COLORS[data.projects.length % PROJECT_COLORS.length];

  const project = {
    id: createId('proj'),
    name: clean,
    color: pickedColor,
    collapsed: false,
    doneCollapsed: false,
    order: data.projects.length,
  };
  data.projects.push(project);
  writeDataAtomic(loc.dataPath, data);
  return { created: true, project, message: `已创建项目「${project.name}」` };
}

export function opListTasks({ project, status = 'pending', tag, query } = {}) {
  const { loc, data } = loadQuestData();
  const today = getLocalDateString();
  const projectMap = new Map(data.projects.map((p) => [p.id, p]));

  let targetProjectId = null;
  if (project) {
    const matched = findProject(data, project);
    if (!matched) {
      return {
        dataPath: loc.dataPath,
        today,
        tasks: [],
        warning: `未找到匹配「${project}」的项目`,
      };
    }
    targetProjectId = matched.id;
  }

  let tasks = data.tasks;
  if (targetProjectId) {
    tasks = tasks.filter((t) => t.projectId === targetProjectId);
  }
  if (status === 'pending') {
    tasks = tasks.filter((t) => !t.done);
  } else if (status === 'done') {
    tasks = tasks.filter((t) => t.done);
  }
  if (tag !== undefined && String(tag).trim()) {
    const resolvedTag = resolveStatusTag(data, tag, { strict: false });
    tasks = tasks.filter((t) => t.tag === resolvedTag.id);
  }
  if (query && String(query).trim()) {
    tasks = tasks.filter((t) => scoreMatch(t.title, query) > 0);
  }

  const enriched = tasks.map((t) => {
    const proj = projectMap.get(t.projectId);
    const overdueDays = !t.done ? Math.max(0, diffLocalDays(t.createdAt, today)) : 0;
    return {
      id: t.id,
      title: t.title,
      note: t.note || '',
      projectId: t.projectId,
      projectName: proj?.name ?? '未分类任务',
      projectColor: proj?.color ?? '#6366F1',
      tag: t.tag,
      tagLabel: getStatusLabel(data, t.tag),
      done: t.done,
      createdAt: t.createdAt,
      completedAt: t.completedAt,
      overdueDays,
    };
  });

  return { dataPath: loc.dataPath, today, count: enriched.length, tasks: enriched };
}

export function opAddTask({
  title,
  project,
  tag = 'none',
  createProjectIfMissing = false,
} = {}) {
  const cleanTitle = String(title || '').trim();
  if (!cleanTitle) throw new Error('任务内容不能为空 (title is required)');

  const { loc, data } = loadQuestData();
  const resolvedTag = resolveStatusTag(data, tag);
  let targetProject = project ? findProject(data, project) : null;

  if (!targetProject && project && createProjectIfMissing) {
    targetProject = {
      id: createId('proj'),
      name: String(project).trim(),
      color: PROJECT_COLORS[data.projects.length % PROJECT_COLORS.length],
      collapsed: false,
      doneCollapsed: false,
      order: data.projects.length,
    };
    data.projects.push(targetProject);
  }

  if (!targetProject) {
    if (data.projects.length === 0) {
      targetProject = {
        id: createId('proj'),
        name: '主线任务',
        color: PROJECT_COLORS[0],
        collapsed: false,
        doneCollapsed: false,
        order: 0,
      };
      data.projects.push(targetProject);
    } else {
      targetProject = [...data.projects].sort((a, b) => a.order - b.order)[0];
    }
  }

  targetProject.collapsed = false;
  const minOrder = data.tasks
    .filter((t) => t.projectId === targetProject.id && !t.done)
    .reduce((m, t) => Math.min(m, t.order ?? 0), 1);
  const task = {
    id: createId('task'),
    projectId: targetProject.id,
    title: cleanTitle,
    tag: resolvedTag.id,
    done: false,
    order: minOrder - 1,
    createdAt: getLocalDateString(),
    createdAtTime: new Date().toISOString(),
    completedAt: null,
  };

  data.tasks.unshift(task);
  writeDataAtomic(loc.dataPath, data);

  return {
    task: {
      ...task,
      tagLabel: resolvedTag.label,
      projectName: targetProject.name,
    },
    message: `已添加到「${targetProject.name}」：${task.title}`,
  };
}

export function opBatchAddTasks({ tasks: items = [], createProjectIfMissing = true } = {}) {
  if (!Array.isArray(items) || items.length === 0) {
    throw new Error('tasks 必须是非空数组');
  }

  const { loc, data } = loadQuestData();
  const created = [];
  const today = getLocalDateString();

  for (const item of items) {
    const cleanTitle = String(item?.title || '').trim();
    if (!cleanTitle) continue;
    const resolvedTag = resolveStatusTag(data, item?.tag ?? 'none', { strict: false });

    let targetProject = item?.project ? findProject(data, item.project) : null;
    if (!targetProject && item?.project && createProjectIfMissing) {
      targetProject = {
        id: createId('proj'),
        name: String(item.project).trim(),
        color: PROJECT_COLORS[data.projects.length % PROJECT_COLORS.length],
        collapsed: false,
        doneCollapsed: false,
        order: data.projects.length,
      };
      data.projects.push(targetProject);
    }
    if (!targetProject) {
      if (data.projects.length === 0) {
        targetProject = {
          id: createId('proj'),
          name: '主线任务',
          color: PROJECT_COLORS[0],
          collapsed: false,
          doneCollapsed: false,
          order: 0,
        };
        data.projects.push(targetProject);
      } else {
        targetProject = [...data.projects].sort((a, b) => a.order - b.order)[0];
      }
    }

    targetProject.collapsed = false;
    const minOrder = data.tasks
      .filter((t) => t.projectId === targetProject.id && !t.done)
      .reduce((m, t) => Math.min(m, t.order ?? 0), 1);
    const task = {
      id: createId('task'),
      projectId: targetProject.id,
      title: cleanTitle,
      tag: resolvedTag.id,
      done: false,
      order: minOrder - 1,
      createdAt: today,
      createdAtTime: new Date().toISOString(),
      completedAt: null,
    };
    data.tasks.unshift(task);
    created.push({ ...task, tagLabel: resolvedTag.label, projectName: targetProject.name });
  }

  writeDataAtomic(loc.dataPath, data);
  return {
    addedCount: created.length,
    tasks: created,
    message: `已批量新增 ${created.length} 条任务`,
  };
}

export function opUpdateTask({ taskId, query, title, tag, project } = {}) {
  const { loc, data } = loadQuestData();
  const lookup = findTask(data, { taskId, query, includeDone: true });
  if (!lookup.task) {
    if (lookup.ambiguous) {
      return {
        updated: false,
        ambiguous: true,
        candidates: lookup.candidates.map((t) => ({ id: t.id, title: t.title, done: t.done })),
        message: '匹配到多条相似任务，请传入精确 taskId',
      };
    }
    throw new Error(`未找到匹配的任务 (${taskId || query || ''})`);
  }

  const task = lookup.task;
  if (typeof title === 'string' && title.trim()) {
    task.title = title.trim();
  }
  if (tag !== undefined) {
    const resolvedTag = resolveStatusTag(data, tag);
    task.tag = resolvedTag.id;
  }
  if (project !== undefined && String(project).trim()) {
    const dest = findProject(data, project);
    if (!dest) throw new Error(`未找到目标项目「${project}」`);
    task.projectId = dest.id;
  }

  writeDataAtomic(loc.dataPath, data);
  const proj = data.projects.find((p) => p.id === task.projectId);
  return {
    updated: true,
    task: {
      ...task,
      tagLabel: getStatusLabel(data, task.tag),
      projectName: proj?.name ?? '未分类任务',
    },
    message: `已更新任务「${task.title}」`,
  };
}

export function opCompleteTask({ taskId, query, done = true } = {}) {
  const { loc, data } = loadQuestData();
  const lookup = findTask(data, {
    taskId,
    query,
    includeDone: !done, // When marking done, prioritize pending tasks first
  });

  // Fallback search across all tasks if not found in filtered subset
  const resolved = lookup.task || lookup.ambiguous
    ? lookup
    : findTask(data, { taskId, query, includeDone: true });

  if (!resolved.task) {
    if (resolved.ambiguous) {
      return {
        updated: false,
        ambiguous: true,
        candidates: resolved.candidates.map((t) => ({ id: t.id, title: t.title, done: t.done })),
        message: '匹配到多条相似任务，请传入精确 taskId',
      };
    }
    throw new Error(`未找到匹配的任务 (${taskId || query || ''})`);
  }

  const task = resolved.task;
  task.done = Boolean(done);
  task.completedAt = task.done ? new Date().toISOString() : null;
  writeDataAtomic(loc.dataPath, data);

  const proj = data.projects.find((p) => p.id === task.projectId);
  return {
    updated: true,
    task: { ...task, projectName: proj?.name ?? '未分类任务' },
    message: task.done ? `已完成任务「${task.title}」` : `已恢复待办「${task.title}」`,
  };
}

export function opDeleteTask({ taskId, query } = {}) {
  const { loc, data } = loadQuestData();
  const lookup = findTask(data, { taskId, query, includeDone: true });
  if (!lookup.task) {
    if (lookup.ambiguous) {
      return {
        deleted: false,
        ambiguous: true,
        candidates: lookup.candidates.map((t) => ({ id: t.id, title: t.title, done: t.done })),
        message: '匹配到多条相似任务，请传入精确 taskId 以避免误删',
      };
    }
    throw new Error(`未找到匹配的任务 (${taskId || query || ''})`);
  }

  const idx = data.tasks.findIndex((t) => t.id === lookup.task.id);
  const [removed] = data.tasks.splice(idx, 1);
  writeDataAtomic(loc.dataPath, data);
  return {
    deleted: true,
    task: removed,
    message: `已删除任务「${removed.title}」`,
  };
}

export function opGetDailyReport({ date } = {}) {
  const { data } = loadQuestData();
  const today = getLocalDateString();
  const targetDate = date && String(date).trim() ? String(date).trim() : today;

  if (targetDate === today) {
    const projectMap = new Map(data.projects.map((p) => [p.id, p]));
    const items = data.tasks
      .filter((t) => t.done)
      .sort((a, b) => (a.completedAt ?? '').localeCompare(b.completedAt ?? ''))
      .map((t) => {
        const proj = projectMap.get(t.projectId);
        return {
          projectName: proj?.name ?? '未分类任务',
          projectColor: proj?.color ?? '#6366F1',
          title: t.title,
          completedAt: t.completedAt,
        };
      });
    return {
      date: today,
      count: items.length,
      markdown: generateMarkdownReport(today, items),
    };
  }

  const archive = data.archives.find((a) => a.date === targetDate);
  const items = archive?.tasks ?? [];
  return {
    date: targetDate,
    count: items.length,
    markdown: generateMarkdownReport(targetDate, items),
  };
}

export function opListArchives() {
  const { data } = loadQuestData();
  const today = getLocalDateString();
  const todayDoneCount = data.tasks.filter((t) => t.done).length;
  return {
    today,
    todayDoneCount,
    archives: data.archives.map((a) => ({
      date: a.date,
      count: a.tasks.length,
    })),
  };
}
