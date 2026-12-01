import { invoke } from '@tauri-apps/api/core';
import { appDataDir, join } from '@tauri-apps/api/path';
import { exists, mkdir, readTextFile, rename, writeTextFile } from '@tauri-apps/plugin-fs';
import {
  cloneDefaultStatuses,
  type AppData,
  type AppSettings,
  type DailyArchive,
  type Project,
  type StatusTagDefinition,
  type Task,
} from '../types/quest';
import { createId, getLocalDateString } from '../utils/date';

export const DATA_FILENAME = 'questnote-data.json';
const CONFIG_FILENAME = 'questnote-config.json';
const BROWSER_STORAGE_KEY = 'questnote_app_data_v1';

interface StoragePointerConfig {
  customDataDir: string | null;
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export function createDefaultSettings(customDataDir: string | null = null): AppSettings {
  return {
    alwaysOnTop: false,
    unfocusedOpacity: 0.65,
    globalShortcut: 'CommandOrControl+Shift+Space',
    customDataDir,
    agentSoundEnabled: true,
    agentNotificationEnabled: true,
  };
}

export function createDefaultAppData(customDataDir: string | null = null): AppData {
  const today = getLocalDateString();
  const mainProjId = createId('proj');
  const sideProjId = createId('proj');

  const projects: Project[] = [
    {
      id: mainProjId,
      name: '主线任务',
      color: '#6366F1',
      collapsed: false,
      doneCollapsed: false,
      order: 0,
    },
    {
      id: sideProjId,
      name: 'AI 协作支线',
      color: '#06B6D4',
      collapsed: false,
      doneCollapsed: false,
      order: 1,
    },
  ];

  const nowIso = new Date().toISOString();
  const tasks: Task[] = [
    {
      id: createId('task'),
      projectId: mainProjId,
      title: '点击左侧菱形框，体验 250ms 游戏划线动效',
      note: '',
      tag: 'none',
      done: false,
      order: 0,
      createdAt: today,
      createdAtTime: nowIso,
      completedAt: null,
    },
    {
      id: createId('task'),
      projectId: mainProjId,
      title: '在顶部输入 @AI 测试快捷项目归类',
      note: '按 Shift+Enter 可换行补充注意事项',
      tag: 'review',
      done: false,
      order: 1,
      createdAt: today,
      createdAtTime: nowIso,
      completedAt: null,
    },
    {
      id: createId('task'),
      projectId: sideProjId,
      title: '等待 AI 生成接口单测用例',
      note: '',
      tag: 'ai_running',
      done: false,
      order: 0,
      createdAt: today,
      createdAtTime: nowIso,
      completedAt: null,
    },
  ];

  return {
    version: 1,
    lastActiveDate: today,
    statuses: cloneDefaultStatuses(),
    projects,
    tasks,
    archives: [],
    settings: createDefaultSettings(customDataDir),
  };
}

export function normalizeAppData(
  raw: unknown,
  activeCustomDir: string | null = null
): AppData {
  const today = getLocalDateString();
  if (!raw || typeof raw !== 'object') {
    return createDefaultAppData(activeCustomDir);
  }
  const obj = raw as Record<string, unknown>;

  const rawSettings = (obj.settings && typeof obj.settings === 'object'
    ? obj.settings
    : {}) as Record<string, unknown>;

  const rawOpacity = Number(rawSettings.unfocusedOpacity);
  const unfocusedOpacity = Number.isFinite(rawOpacity)
    ? Math.min(1, Math.max(0.3, Math.round(rawOpacity * 100) / 100))
    : 0.65;

  const settings: AppSettings = {
    alwaysOnTop: Boolean(rawSettings.alwaysOnTop),
    unfocusedOpacity,
    globalShortcut:
      typeof rawSettings.globalShortcut === 'string' && rawSettings.globalShortcut.trim()
        ? rawSettings.globalShortcut.trim()
        : 'CommandOrControl+Shift+Space',
    customDataDir:
      activeCustomDir !== undefined
        ? activeCustomDir
        : typeof rawSettings.customDataDir === 'string' && rawSettings.customDataDir.trim()
          ? rawSettings.customDataDir.trim()
          : null,
    agentSoundEnabled:
      typeof rawSettings.agentSoundEnabled === 'boolean'
        ? rawSettings.agentSoundEnabled
        : true,
    agentNotificationEnabled:
      typeof rawSettings.agentNotificationEnabled === 'boolean'
        ? rawSettings.agentNotificationEnabled
        : true,
  };

  // Backward compatible: if existing JSON has no `statuses` array yet, populate built-in defaults
  const statuses: StatusTagDefinition[] = Array.isArray(obj.statuses)
    ? obj.statuses
        .filter((s): s is Record<string, unknown> => Boolean(s && typeof s === 'object'))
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

  const validTagIds = new Set<string>(['none', ...statuses.map((s) => s.id)]);

  const projects: Project[] = Array.isArray(obj.projects)
    ? obj.projects
        .filter((p): p is Record<string, unknown> => Boolean(p && typeof p === 'object'))
        .map((p, index) => ({
          id: typeof p.id === 'string' && p.id ? p.id : createId('proj'),
          name: typeof p.name === 'string' && p.name.trim() ? p.name.trim() : `项目 ${index + 1}`,
          color: typeof p.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(p.color)
            ? p.color
            : '#6366F1',
          collapsed: Boolean(p.collapsed),
          doneCollapsed: Boolean(p.doneCollapsed),
          order: typeof p.order === 'number' && Number.isFinite(p.order) ? p.order : index,
        }))
        .sort((a, b) => a.order - b.order)
        .map((p, idx) => ({ ...p, order: idx }))
    : [];

  const tasks: Task[] = Array.isArray(obj.tasks)
    ? obj.tasks
        .filter((t): t is Record<string, unknown> => Boolean(t && typeof t === 'object'))
        .map((t, index) => ({
          id: typeof t.id === 'string' && t.id ? t.id : createId('task'),
          projectId: typeof t.projectId === 'string' ? t.projectId : projects[0]?.id ?? '',
          title: typeof t.title === 'string' ? t.title : '',
          note: typeof t.note === 'string' ? t.note : '',
          tag:
            typeof t.tag === 'string' && validTagIds.has(t.tag)
              ? t.tag
              : 'none',
          done: Boolean(t.done),
          order:
            typeof t.order === 'number' && Number.isFinite(t.order) ? t.order : index,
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

  const archives: DailyArchive[] = Array.isArray(obj.archives)
    ? obj.archives
        .filter((a): a is Record<string, unknown> => Boolean(a && typeof a === 'object'))
        .map((a) => ({
          date: typeof a.date === 'string' ? a.date : today,
          tasks: Array.isArray(a.tasks)
            ? a.tasks
                .filter((item): item is Record<string, unknown> =>
                  Boolean(item && typeof item === 'object')
                )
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
    version: typeof obj.version === 'number' && Number.isFinite(obj.version) ? obj.version : 1,
    lastActiveDate:
      typeof obj.lastActiveDate === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(obj.lastActiveDate)
        ? obj.lastActiveDate
        : today,
    statuses,
    projects,
    tasks,
    archives,
    settings,
  };
}

let writeQueue: Promise<void> = Promise.resolve();

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function ensureDir(dir: string): Promise<void> {
  const dirExists = await exists(dir);
  if (!dirExists) {
    await mkdir(dir, { recursive: true });
  }
}

/**
 * Atomic JSON write: writes `<filename>.tmp` first, then renames onto `<filename>`
 * with short backoff retries for Windows cloud-sync file lock resilience.
 */
async function writeJsonAtomic(
  dir: string,
  filename: string,
  data: unknown,
  notifyInternalWrite = false
): Promise<void> {
  const serialized = JSON.stringify(data, null, 2);
  const runWrite = async () => {
    await ensureDir(dir);
    const targetPath = await join(dir, filename);
    const tmpPath = await join(dir, `${filename}.tmp`);
    if (notifyInternalWrite && isTauriRuntime()) {
      await invoke('mark_internal_write', { content: serialized }).catch(() => {});
    }
    await writeTextFile(tmpPath, serialized);

    let lastError: unknown;
    for (let attempt = 0; attempt < 4; attempt++) {
      try {
        await rename(tmpPath, targetPath);
        return;
      } catch (err) {
        lastError = err;
        await delay(60 * (attempt + 1));
      }
    }
    throw lastError;
  };

  writeQueue = writeQueue.then(runWrite, runWrite);
  return writeQueue;
}

export async function getDataFilePath(dir: string): Promise<string> {
  if (!isTauriRuntime()) return DATA_FILENAME;
  return await join(dir, DATA_FILENAME);
}

export async function getDefaultDataDir(): Promise<string> {
  if (!isTauriRuntime()) return 'browser://localStorage';
  try {
    return await invoke<string>('get_default_data_dir');
  } catch {
    return await appDataDir();
  }
}

async function readPointerConfig(): Promise<StoragePointerConfig> {
  if (!isTauriRuntime()) return { customDataDir: null };
  try {
    const baseDir = await appDataDir();
    const cfgPath = await join(baseDir, CONFIG_FILENAME);
    if (!(await exists(cfgPath))) {
      return { customDataDir: null };
    }
    const text = await readTextFile(cfgPath);
    const parsed = JSON.parse(text) as Partial<StoragePointerConfig>;
    return {
      customDataDir:
        typeof parsed.customDataDir === 'string' && parsed.customDataDir.trim()
          ? parsed.customDataDir.trim()
          : null,
    };
  } catch (err) {
    console.warn('Failed to read pointer config, using default appDataDir:', err);
    return { customDataDir: null };
  }
}

export async function savePointerConfig(customDataDir: string | null): Promise<void> {
  if (!isTauriRuntime()) return;
  const baseDir = await appDataDir();
  await writeJsonAtomic(baseDir, CONFIG_FILENAME, { customDataDir });
}

export interface LoadStorageResult {
  data: AppData;
  resolvedDir: string;
  isFirstLaunch: boolean;
  warning: string | null;
}

export async function loadAppData(): Promise<LoadStorageResult> {
  if (!isTauriRuntime()) {
    const raw = localStorage.getItem(BROWSER_STORAGE_KEY);
    if (!raw) {
      const fresh = createDefaultAppData(null);
      localStorage.setItem(BROWSER_STORAGE_KEY, JSON.stringify(fresh));
      return {
        data: fresh,
        resolvedDir: 'browser://localStorage',
        isFirstLaunch: true,
        warning: null,
      };
    }
    try {
      return {
        data: normalizeAppData(JSON.parse(raw), null),
        resolvedDir: 'browser://localStorage',
        isFirstLaunch: false,
        warning: null,
      };
    } catch {
      return {
        data: createDefaultAppData(null),
        resolvedDir: 'browser://localStorage',
        isFirstLaunch: true,
        warning: '本地缓存解析失败，已初始化默认数据',
      };
    }
  }

  const defaultDir = await getDefaultDataDir();
  await ensureDir(defaultDir);
  const pointer = await readPointerConfig();

  let activeDir = defaultDir;
  let effectiveCustomDir: string | null = null;
  let warning: string | null = null;

  if (pointer.customDataDir) {
    try {
      await invoke('allow_storage_dir', { path: pointer.customDataDir });
      activeDir = pointer.customDataDir;
      effectiveCustomDir = pointer.customDataDir;
    } catch (err) {
      console.error('Failed to authorize custom data dir, falling back to default:', err);
      warning = `自定义目录不可用，已临时回退至默认目录`;
    }
  }

  const dataPath = await join(activeDir, DATA_FILENAME);
  if (!(await exists(dataPath))) {
    const fresh = createDefaultAppData(effectiveCustomDir);
    await writeJsonAtomic(activeDir, DATA_FILENAME, fresh);
    return {
      data: fresh,
      resolvedDir: activeDir,
      isFirstLaunch: true,
      warning,
    };
  }

  try {
    const content = await readTextFile(dataPath);
    const parsed = JSON.parse(content);
    const normalized = normalizeAppData(parsed, effectiveCustomDir);
    return {
      data: normalized,
      resolvedDir: activeDir,
      isFirstLaunch: false,
      warning,
    };
  } catch (err) {
    console.error('Failed to read or parse questnote-data.json:', err);
    const fallback = createDefaultAppData(effectiveCustomDir);
    return {
      data: fallback,
      resolvedDir: activeDir,
      isFirstLaunch: false,
      warning: '数据文件格式异常，已安全加载默认配置（原文件未覆盖）',
    };
  }
}

export async function saveAppDataAtomic(
  data: AppData,
  targetDir?: string | null
): Promise<string> {
  if (!isTauriRuntime()) {
    localStorage.setItem(BROWSER_STORAGE_KEY, JSON.stringify(data));
    return 'browser://localStorage';
  }

  let dir = targetDir || data.settings.customDataDir;
  if (dir) {
    await invoke('allow_storage_dir', { path: dir });
  } else {
    dir = await getDefaultDataDir();
  }

  await writeJsonAtomic(dir, DATA_FILENAME, data, true);
  return dir;
}

export async function inspectCustomDir(
  dirPath: string
): Promise<{ hasExistingData: boolean; existingData: AppData | null }> {
  if (!isTauriRuntime()) {
    return { hasExistingData: false, existingData: null };
  }
  await invoke('allow_storage_dir', { path: dirPath });
  const dataPath = await join(dirPath, DATA_FILENAME);
  if (!(await exists(dataPath))) {
    return { hasExistingData: false, existingData: null };
  }
  try {
    const content = await readTextFile(dataPath);
    const parsed = JSON.parse(content);
    return {
      hasExistingData: true,
      existingData: normalizeAppData(parsed, dirPath),
    };
  } catch {
    return { hasExistingData: false, existingData: null };
  }
}
