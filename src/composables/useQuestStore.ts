import { computed, reactive, ref } from 'vue';
import {
  cloneDefaultStatuses,
  PROJECT_COLORS,
  type AppData,
  type AppSettings,
  type Project,
  type StatusTagDefinition,
  type Task,
  type TaskStatusTag,
} from '../types/quest';
import {
  createDefaultAppData,
  getDataFilePath,
  getDefaultDataDir,
  inspectCustomDir,
  loadAppData,
  normalizeAppData,
  saveAppDataAtomic,
  savePointerConfig,
} from '../services/storage';
import { watchDataFile } from '../services/desktop';
import { createId, getLocalDateString } from '../utils/date';
import { applyDailyRollover, type RolloverResult } from '../utils/rollover';

const DEBOUNCE_SAVE_MS = 300;
const STRIKE_ANIMATION_MS = 280;

export function useQuestStore() {
  const data = reactive<AppData>(createDefaultAppData());
  const isLoaded = ref(false);
  const resolvedDataDir = ref('');
  const defaultDataDir = ref('');
  const selectedProjectId = ref<string>('');
  const todayDate = ref(getLocalDateString());
  const toastMessage = ref<string | null>(null);
  const saveStatus = ref<'idle' | 'saving' | 'saved' | 'error'>('idle');
  const strikingTaskIds = reactive<Record<string, boolean>>({});

  let saveTimer: ReturnType<typeof setTimeout> | null = null;
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  const strikeTimers = new Map<string, ReturnType<typeof setTimeout>>();

  function showToast(message: string, durationMs = 2400) {
    toastMessage.value = message;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastMessage.value = null;
    }, durationMs);
  }

  function snapshotData(): AppData {
    return JSON.parse(JSON.stringify(data)) as AppData;
  }

  async function flushSave(): Promise<void> {
    if (saveTimer) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    if (!isLoaded.value) return;
    saveStatus.value = 'saving';
    try {
      const dir = await saveAppDataAtomic(snapshotData());
      resolvedDataDir.value = dir;
      saveStatus.value = 'saved';
    } catch (err) {
      console.error('Atomic save failed:', err);
      saveStatus.value = 'error';
      showToast('保存数据失败，请检查目录写入权限', 3500);
    }
  }

  function scheduleSave() {
    if (!isLoaded.value) return;
    saveStatus.value = 'saving';
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      saveTimer = null;
      void flushSave();
    }, DEBOUNCE_SAVE_MS);
  }

  const sortedProjects = computed<Project[]>(() =>
    [...data.projects].sort((a, b) => a.order - b.order)
  );

  const activeDefaultProject = computed<Project | null>(() => {
    const found = data.projects.find((p) => p.id === selectedProjectId.value);
    return found ?? sortedProjects.value[0] ?? null;
  });

  function ensureSelectedProject() {
    if (
      !selectedProjectId.value ||
      !data.projects.some((p) => p.id === selectedProjectId.value)
    ) {
      selectedProjectId.value = sortedProjects.value[0]?.id ?? '';
    }
  }

  function replaceAppData(next: AppData) {
    data.version = next.version;
    data.lastActiveDate = next.lastActiveDate;
    data.statuses.splice(0, data.statuses.length, ...next.statuses);
    data.projects.splice(0, data.projects.length, ...next.projects);
    data.tasks.splice(0, data.tasks.length, ...next.tasks);
    data.archives.splice(0, data.archives.length, ...next.archives);
    data.settings.alwaysOnTop = next.settings.alwaysOnTop;
    data.settings.unfocusedOpacity = next.settings.unfocusedOpacity;
    data.settings.globalShortcut = next.settings.globalShortcut;
    data.settings.customDataDir = next.settings.customDataDir;
    data.settings.agentSoundEnabled = next.settings.agentSoundEnabled;
    data.settings.agentNotificationEnabled = next.settings.agentNotificationEnabled;
    ensureSelectedProject();
  }

  function getStatusLabel(tagId: string): string {
    if (!tagId || tagId === 'none') return '无标签';
    return data.statuses.find((s) => s.id === tagId)?.label ?? tagId;
  }

  async function syncWatcher() {
    if (!resolvedDataDir.value) return;
    try {
      const filePath = await getDataFilePath(resolvedDataDir.value);
      await watchDataFile(filePath);
    } catch (err) {
      console.warn('Failed to start live file watcher:', err);
    }
  }

  async function initStore(): Promise<RolloverResult | null> {
    defaultDataDir.value = await getDefaultDataDir();
    const loaded = await loadAppData();
    replaceAppData(loaded.data);
    resolvedDataDir.value = loaded.resolvedDir;
    isLoaded.value = true;

    if (loaded.warning) {
      showToast(loaded.warning, 3500);
    }

    const rollover = runDailyRolloverCheck();
    await syncWatcher();
    return rollover;
  }

  /**
   * Hot-reloads external changes made by AI Agents (MCP/CLI) or cloud sync,
   * replaying the 250ms RPG slash animation live when an agent completes a task!
   */
  function applyExternalDataUpdate(rawJson: string) {
    // Do not clobber an active local unsaved debounce edit
    if (saveTimer) return;

    let incoming: AppData;
    try {
      const parsed = JSON.parse(rawJson);
      incoming = normalizeAppData(parsed, data.settings.customDataDir);
    } catch {
      return;
    }

    const prevMap = new Map(data.tasks.map((t) => [t.id, t]));
    const newlyCompleted: Task[] = [];
    const newlyAdded: Task[] = [];
    const tagChanged: Task[] = [];

    for (const nextTask of incoming.tasks) {
      const prev = prevMap.get(nextTask.id);
      if (!prev) {
        newlyAdded.push(nextTask);
      } else {
        if (!prev.done && nextTask.done) {
          newlyCompleted.push(nextTask);
        } else if (prev.tag !== nextTask.tag) {
          tagChanged.push(nextTask);
        }
      }
    }

    // Hold newly completed tasks briefly in pending state while playing 250ms slash animation
    const completedSnapshot = new Map(newlyCompleted.map((t) => [t.id, t.completedAt]));
    const stagedTasks = incoming.tasks.map((t) => {
      if (completedSnapshot.has(t.id)) {
        return { ...t, done: false, completedAt: null };
      }
      return t;
    });

    data.version = incoming.version;
    data.lastActiveDate = incoming.lastActiveDate;
    data.statuses.splice(0, data.statuses.length, ...incoming.statuses);
    data.projects.splice(0, data.projects.length, ...incoming.projects);
    data.tasks.splice(0, data.tasks.length, ...stagedTasks);
    data.archives.splice(0, data.archives.length, ...incoming.archives);
    ensureSelectedProject();
    saveStatus.value = 'saved';

    // Trigger live RPG strike animation for tasks completed by AI
    for (const completed of newlyCompleted) {
      const existingTimer = strikeTimers.get(completed.id);
      if (existingTimer) clearTimeout(existingTimer);
      strikingTaskIds[completed.id] = true;
      const finalCompletedAt = completedSnapshot.get(completed.id) ?? new Date().toISOString();
      const timer = setTimeout(() => {
        strikeTimers.delete(completed.id);
        delete strikingTaskIds[completed.id];
        const liveTask = data.tasks.find((t) => t.id === completed.id);
        if (liveTask) {
          liveTask.done = true;
          liveTask.completedAt = finalCompletedAt;
        }
      }, STRIKE_ANIMATION_MS);
      strikeTimers.set(completed.id, timer);
    }

    if (newlyCompleted.length > 0) {
      const suffix = newlyCompleted.length > 1 ? ` 等 ${newlyCompleted.length} 项` : '';
      showToast(`⚡ AI 同步 · 已划掉「${newlyCompleted[0].title}」${suffix}`, 2800);
    } else if (newlyAdded.length > 0) {
      const suffix = newlyAdded.length > 1 ? ` 等 ${newlyAdded.length} 项` : '';
      showToast(`⚡ AI 同步 · 新增「${newlyAdded[0].title}」${suffix}`, 2800);
    } else if (tagChanged.length > 0) {
      const label = getStatusLabel(tagChanged[0].tag);
      showToast(`⚡ AI 同步 · 「${tagChanged[0].title}」→ ${label}`, 2600);
    } else {
      showToast('⚡ 已同步外部数据变更', 2000);
    }
  }

  function runDailyRolloverCheck(): RolloverResult {
    const nowYmd = getLocalDateString();
    todayDate.value = nowYmd;
    const result = applyDailyRollover(data, nowYmd);
    if (result.changed) {
      scheduleSave();
      if (result.archivedCount > 0 || result.rolledOverCount > 0) {
        const parts: string[] = [];
        if (result.archivedCount > 0) parts.push(`归档 ${result.archivedCount} 项已完成`);
        if (result.rolledOverCount > 0) parts.push(`顺延 ${result.rolledOverCount} 项待办`);
        showToast(`新的一天 · 已自动${parts.join('，')}`, 3600);
      }
    }
    return result;
  }

  // --- Project CRUD & Drag Reordering ---

  function addProject(name: string, color?: string): Project | null {
    const trimmed = name.trim();
    if (!trimmed) return null;
    const pickedColor =
      color || PROJECT_COLORS[data.projects.length % PROJECT_COLORS.length].hex;
    const project: Project = {
      id: createId('proj'),
      name: trimmed,
      color: pickedColor,
      collapsed: false,
      doneCollapsed: false,
      order: data.projects.length,
    };
    data.projects.push(project);
    selectedProjectId.value = project.id;
    scheduleSave();
    return project;
  }

  function updateProject(projectId: string, patch: Partial<Pick<Project, 'name' | 'color'>>) {
    const project = data.projects.find((p) => p.id === projectId);
    if (!project) return;
    if (typeof patch.name === 'string' && patch.name.trim()) {
      project.name = patch.name.trim();
    }
    if (typeof patch.color === 'string' && patch.color) {
      project.color = patch.color;
    }
    scheduleSave();
  }

  function deleteProject(projectId: string) {
    const idx = data.projects.findIndex((p) => p.id === projectId);
    if (idx === -1) return;
    data.projects.splice(idx, 1);
    // Remove tasks under deleted project
    for (let i = data.tasks.length - 1; i >= 0; i--) {
      if (data.tasks[i].projectId === projectId) {
        data.tasks.splice(i, 1);
      }
    }
    // Re-normalize order
    sortedProjects.value.forEach((p, index) => {
      p.order = index;
    });
    ensureSelectedProject();
    scheduleSave();
  }

  function toggleProjectCollapsed(projectId: string) {
    const project = data.projects.find((p) => p.id === projectId);
    if (!project) return;
    project.collapsed = !project.collapsed;
    scheduleSave();
  }

  function toggleProjectDoneCollapsed(projectId: string) {
    const project = data.projects.find((p) => p.id === projectId);
    if (!project) return;
    project.doneCollapsed = !project.doneCollapsed;
    scheduleSave();
  }

  function reorderProjects(sourceId: string, targetId: string, position: 'before' | 'after' = 'before') {
    if (sourceId === targetId) return;
    const ordered = [...sortedProjects.value];
    const fromIdx = ordered.findIndex((p) => p.id === sourceId);
    if (fromIdx === -1) return;
    const [moved] = ordered.splice(fromIdx, 1);
    const targetIdx = ordered.findIndex((p) => p.id === targetId);
    if (targetIdx === -1) {
      ordered.push(moved);
    } else {
      const insertAt = position === 'after' ? targetIdx + 1 : targetIdx;
      ordered.splice(insertAt, 0, moved);
    }
    ordered.forEach((p, idx) => {
      p.order = idx;
    });
    scheduleSave();
  }

  function normalizeProjectPendingOrder(projectId: string) {
    const pending = data.tasks
      .filter((t) => t.projectId === projectId && !t.done)
      .sort((a, b) => a.order - b.order);
    pending.forEach((t, idx) => {
      t.order = idx;
    });
  }

  function reorderTaskTo(
    sourceTaskId: string,
    targetProjectId: string,
    targetTaskId: string | null,
    position: 'before' | 'after'
  ) {
    const task = data.tasks.find((t) => t.id === sourceTaskId);
    if (!task || task.done) return;
    if (!data.projects.some((p) => p.id === targetProjectId)) return;
    if (targetTaskId === sourceTaskId) return;

    const oldProjectId = task.projectId;
    task.projectId = targetProjectId;

    // Expand target project if collapsed so user immediately sees dropped task
    const destProj = data.projects.find((p) => p.id === targetProjectId);
    if (destProj && destProj.collapsed) {
      destProj.collapsed = false;
    }

    const destPending = data.tasks
      .filter((t) => t.projectId === targetProjectId && !t.done && t.id !== sourceTaskId)
      .sort((a, b) => a.order - b.order);

    if (!targetTaskId) {
      destPending.push(task);
    } else {
      const targetIdx = destPending.findIndex((t) => t.id === targetTaskId);
      if (targetIdx === -1) {
        destPending.push(task);
      } else {
        const insertAt = position === 'after' ? targetIdx + 1 : targetIdx;
        destPending.splice(insertAt, 0, task);
      }
    }

    destPending.forEach((t, idx) => {
      t.order = idx;
    });
    if (oldProjectId !== targetProjectId) {
      normalizeProjectPendingOrder(oldProjectId);
    }
    scheduleSave();
  }

  function setDefaultProject(projectId: string) {
    if (data.projects.some((p) => p.id === projectId)) {
      selectedProjectId.value = projectId;
    }
  }

  // --- Task CRUD, Tags & 250ms RPG Strikethrough Completion ---

  function addTask(
    title: string,
    projectId?: string | null,
    tag: TaskStatusTag = 'none',
    note = ''
  ): Task | null {
    const clean = title.trim();
    if (!clean) return null;

    let targetProjectId = projectId || activeDefaultProject.value?.id;
    if (!targetProjectId || !data.projects.some((p) => p.id === targetProjectId)) {
      const created = addProject('主线任务', PROJECT_COLORS[0].hex);
      targetProjectId = created?.id ?? '';
    }

    // Automatically expand project if user adds a task to a collapsed project
    const proj = data.projects.find((p) => p.id === targetProjectId);
    if (proj && proj.collapsed) {
      proj.collapsed = false;
    }

    const minOrder = data.tasks
      .filter((t) => t.projectId === targetProjectId && !t.done)
      .reduce((m, t) => Math.min(m, t.order), 1);

    const task: Task = {
      id: createId('task'),
      projectId: targetProjectId,
      title: clean,
      note: note.trim(),
      tag,
      done: false,
      order: minOrder - 1,
      createdAt: getLocalDateString(),
      createdAtTime: new Date().toISOString(),
      completedAt: null,
    };

    data.tasks.unshift(task);
    normalizeProjectPendingOrder(targetProjectId);
    scheduleSave();
    return task;
  }

  function toggleTaskDone(taskId: string) {
    const task = data.tasks.find((t) => t.id === taskId);
    if (!task) return;

    // Cancel any in-flight strike animation if toggled rapidly
    const existingTimer = strikeTimers.get(taskId);
    if (existingTimer) {
      clearTimeout(existingTimer);
      strikeTimers.delete(taskId);
      delete strikingTaskIds[taskId];
      return;
    }

    if (!task.done) {
      // Phase 1: trigger 250ms CSS linear strike-through + dimming in place
      strikingTaskIds[taskId] = true;
      const timer = setTimeout(() => {
        strikeTimers.delete(taskId);
        delete strikingTaskIds[taskId];
        const liveTask = data.tasks.find((t) => t.id === taskId);
        if (!liveTask) return;
        liveTask.done = true;
        liveTask.completedAt = new Date().toISOString();
        scheduleSave();
      }, STRIKE_ANIMATION_MS);
      strikeTimers.set(taskId, timer);
    } else {
      // Un-complete immediately and place at top of pending priority list
      const minOrder = data.tasks
        .filter((t) => t.projectId === task.projectId && !t.done)
        .reduce((m, t) => Math.min(m, t.order), 1);
      task.done = false;
      task.completedAt = null;
      task.order = minOrder - 1;
      normalizeProjectPendingOrder(task.projectId);
      scheduleSave();
    }
  }

  function updateTaskContent(taskId: string, title: string, note?: string) {
    const clean = title.trim();
    const task = data.tasks.find((t) => t.id === taskId);
    if (!task || !clean) return;
    task.title = clean;
    if (note !== undefined) {
      task.note = note.trim();
    }
    scheduleSave();
  }

  // --- Custom Status Tag CRUD & Ordering ---

  function addStatusTag(payload: {
    label: string;
    color?: string;
    pulse?: boolean;
  }): StatusTagDefinition | null {
    const clean = payload.label.trim();
    if (!clean) return null;
    const status: StatusTagDefinition = {
      id: createId('status'),
      label: clean,
      color:
        payload.color && /^#[0-9a-fA-F]{6}$/.test(payload.color)
          ? payload.color
          : PROJECT_COLORS[data.statuses.length % PROJECT_COLORS.length].hex,
      pulse: Boolean(payload.pulse),
    };
    data.statuses.push(status);
    scheduleSave();
    return status;
  }

  function updateStatusTag(
    statusId: string,
    patch: Partial<Pick<StatusTagDefinition, 'label' | 'color' | 'pulse'>>
  ) {
    const item = data.statuses.find((s) => s.id === statusId);
    if (!item) return;
    if (typeof patch.label === 'string' && patch.label.trim()) {
      item.label = patch.label.trim();
    }
    if (typeof patch.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(patch.color)) {
      item.color = patch.color;
    }
    if (typeof patch.pulse === 'boolean') {
      item.pulse = patch.pulse;
    }
    scheduleSave();
  }

  function deleteStatusTag(statusId: string) {
    const idx = data.statuses.findIndex((s) => s.id === statusId);
    if (idx === -1) return;
    data.statuses.splice(idx, 1);
    // Reset any task referencing the deleted status back to 'none'
    for (const t of data.tasks) {
      if (t.tag === statusId) {
        t.tag = 'none';
      }
    }
    scheduleSave();
  }

  function moveStatusTag(statusId: string, direction: -1 | 1) {
    const idx = data.statuses.findIndex((s) => s.id === statusId);
    if (idx === -1) return;
    const nextIdx = idx + direction;
    if (nextIdx < 0 || nextIdx >= data.statuses.length) return;
    const [moved] = data.statuses.splice(idx, 1);
    data.statuses.splice(nextIdx, 0, moved);
    scheduleSave();
  }

  function resetDefaultStatuses() {
    const defaults = cloneDefaultStatuses();
    const validIds = new Set(['none', ...defaults.map((s) => s.id)]);
    data.statuses.splice(0, data.statuses.length, ...defaults);
    for (const t of data.tasks) {
      if (!validIds.has(t.tag)) {
        t.tag = 'none';
      }
    }
    scheduleSave();
    showToast('已恢复默认任务状态', 2000);
  }

  function setTaskTag(taskId: string, tag: TaskStatusTag) {
    const task = data.tasks.find((t) => t.id === taskId);
    if (!task) return;
    const valid = tag === 'none' || data.statuses.some((s) => s.id === tag);
    task.tag = valid ? tag : 'none';
    scheduleSave();
  }

  function moveTaskToProject(taskId: string, projectId: string) {
    const task = data.tasks.find((t) => t.id === taskId);
    if (!task || !data.projects.some((p) => p.id === projectId)) return;
    const oldProjectId = task.projectId;
    const minOrder = data.tasks
      .filter((t) => t.projectId === projectId && !t.done)
      .reduce((m, t) => Math.min(m, t.order), 1);
    task.projectId = projectId;
    if (!task.done) {
      task.order = minOrder - 1;
      normalizeProjectPendingOrder(projectId);
      normalizeProjectPendingOrder(oldProjectId);
    }
    scheduleSave();
  }

  function deleteTask(taskId: string) {
    const timer = strikeTimers.get(taskId);
    if (timer) {
      clearTimeout(timer);
      strikeTimers.delete(taskId);
      delete strikingTaskIds[taskId];
    }
    const idx = data.tasks.findIndex((t) => t.id === taskId);
    if (idx !== -1) {
      data.tasks.splice(idx, 1);
      scheduleSave();
    }
  }

  function getProjectTasks(projectId: string) {
    const pending: Task[] = [];
    const done: Task[] = [];
    for (const t of data.tasks) {
      if (t.projectId !== projectId) continue;
      if (t.done) {
        done.push(t);
      } else {
        pending.push(t);
      }
    }
    pending.sort((a, b) => a.order - b.order);
    done.sort((a, b) => (b.completedAt ?? '').localeCompare(a.completedAt ?? ''));
    return { pending, done };
  }

  // --- Settings & Custom Storage Directory ---

  function updateSettings(patch: Partial<AppSettings>) {
    if (typeof patch.alwaysOnTop === 'boolean') {
      data.settings.alwaysOnTop = patch.alwaysOnTop;
    }
    if (typeof patch.unfocusedOpacity === 'number' && Number.isFinite(patch.unfocusedOpacity)) {
      data.settings.unfocusedOpacity = Math.min(1, Math.max(0.3, patch.unfocusedOpacity));
    }
    if (typeof patch.globalShortcut === 'string' && patch.globalShortcut.trim()) {
      data.settings.globalShortcut = patch.globalShortcut.trim();
    }
    if (patch.customDataDir !== undefined) {
      data.settings.customDataDir = patch.customDataDir;
    }
    if (typeof patch.agentSoundEnabled === 'boolean') {
      data.settings.agentSoundEnabled = patch.agentSoundEnabled;
    }
    if (typeof patch.agentNotificationEnabled === 'boolean') {
      data.settings.agentNotificationEnabled = patch.agentNotificationEnabled;
    }
    scheduleSave();
  }

  function exportDataJson(): string {
    return JSON.stringify(snapshotData(), null, 2);
  }

  function parseImportCandidate(rawJson: string): AppData {
    const parsed = JSON.parse(rawJson);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      throw new Error('JSON 根结构无效');
    }
    const obj = parsed as Record<string, unknown>;
    if (!Array.isArray(obj.projects) && !Array.isArray(obj.tasks) && !Array.isArray(obj.archives)) {
      throw new Error('该文件不是有效的 QuestNote 数据备份（缺少 projects/tasks/archives）');
    }
    return normalizeAppData(parsed, data.settings.customDataDir);
  }

  async function importAppData(
    incoming: AppData,
    mode: 'replace' | 'merge'
  ): Promise<{ projects: number; tasks: number; archives: number }> {
    if (mode === 'replace') {
      // Preserve current machine's storage directory pointer while restoring all user content
      const preservedDir = data.settings.customDataDir;
      replaceAppData({
        ...incoming,
        settings: {
          ...incoming.settings,
          customDataDir: preservedDir,
        },
      });
      runDailyRolloverCheck();
      await flushSave();
      showToast(
        `已覆盖导入：${data.projects.length} 个项目、${data.tasks.length} 条任务、${data.archives.length} 天归档`,
        3200
      );
      return {
        projects: data.projects.length,
        tasks: data.tasks.length,
        archives: data.archives.length,
      };
    }

    // Smart merge mode: keep existing items and append non-duplicate statuses, projects, tasks & archives
    const statusIdRemap = new Map<string, string>();
    for (const s of incoming.statuses) {
      const existing = data.statuses.find(
        (cur) => cur.id === s.id || cur.label.toLowerCase() === s.label.toLowerCase()
      );
      if (existing) {
        statusIdRemap.set(s.id, existing.id);
      } else {
        data.statuses.push({ ...s });
        statusIdRemap.set(s.id, s.id);
      }
    }

    const projectIdRemap = new Map<string, string>();
    let addedProjects = 0;
    for (const p of incoming.projects) {
      const existing = data.projects.find(
        (cur) => cur.id === p.id || cur.name.toLowerCase() === p.name.toLowerCase()
      );
      if (existing) {
        projectIdRemap.set(p.id, existing.id);
      } else {
        const newProj: Project = {
          ...p,
          id: data.projects.some((cur) => cur.id === p.id) ? createId('proj') : p.id,
          order: data.projects.length,
        };
        data.projects.push(newProj);
        projectIdRemap.set(p.id, newProj.id);
        addedProjects++;
      }
    }

    let addedTasks = 0;
    const existingTaskIds = new Set(data.tasks.map((t) => t.id));
    const existingTaskKeys = new Set(
      data.tasks.map((t) => `${t.projectId}::${t.title.trim().toLowerCase()}::${t.createdAt}`)
    );
    for (const t of incoming.tasks) {
      const mappedProjId =
        projectIdRemap.get(t.projectId) ?? data.projects[0]?.id ?? t.projectId;
      const mappedTag =
        t.tag === 'none' ? 'none' : (statusIdRemap.get(t.tag) ?? 'none');
      const dedupKey = `${mappedProjId}::${t.title.trim().toLowerCase()}::${t.createdAt}`;
      if (existingTaskIds.has(t.id) || existingTaskKeys.has(dedupKey)) {
        continue;
      }
      const nextTask: Task = {
        ...t,
        projectId: mappedProjId,
        tag: mappedTag,
      };
      data.tasks.push(nextTask);
      existingTaskIds.add(nextTask.id);
      existingTaskKeys.add(dedupKey);
      addedTasks++;
    }

    let addedArchiveItems = 0;
    const archiveByDate = new Map(data.archives.map((a) => [a.date, a]));
    for (const arc of incoming.archives) {
      let bucket = archiveByDate.get(arc.date);
      if (!bucket) {
        bucket = { date: arc.date, tasks: [] };
        data.archives.push(bucket);
        archiveByDate.set(arc.date, bucket);
      }
      const seen = new Set(
        bucket.tasks.map((item) => `${item.projectName}::${item.title}::${item.completedAt}`)
      );
      for (const item of arc.tasks) {
        const k = `${item.projectName}::${item.title}::${item.completedAt}`;
        if (!seen.has(k)) {
          bucket.tasks.push({ ...item });
          seen.add(k);
          addedArchiveItems++;
        }
      }
    }
    data.archives.sort((a, b) => b.date.localeCompare(a.date));

    ensureSelectedProject();
    runDailyRolloverCheck();
    await flushSave();
    showToast(
      `合并导入完成：新增 ${addedProjects} 个项目、${addedTasks} 条任务、${addedArchiveItems} 条历史记录`,
      3400
    );
    return {
      projects: addedProjects,
      tasks: addedTasks,
      archives: addedArchiveItems,
    };
  }

  async function inspectDirectory(dirPath: string) {
    return inspectCustomDir(dirPath);
  }

  async function switchDataDirectory(
    newDir: string | null,
    mode: 'migrate' | 'load_existing' = 'migrate'
  ): Promise<void> {
    if (saveTimer) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }

    if (newDir && mode === 'load_existing') {
      const inspected = await inspectCustomDir(newDir);
      if (inspected.existingData) {
        await savePointerConfig(newDir);
        replaceAppData(inspected.existingData);
        data.settings.customDataDir = newDir;
        resolvedDataDir.value = newDir;
        runDailyRolloverCheck();
        await flushSave();
        await syncWatcher();
        showToast('已切换并加载目标目录的任务数据', 2600);
        return;
      }
    }

    data.settings.customDataDir = newDir;
    await savePointerConfig(newDir);
    const savedDir = await saveAppDataAtomic(snapshotData(), newDir);
    resolvedDataDir.value = savedDir;
    saveStatus.value = 'saved';
    await syncWatcher();
    showToast(newDir ? '已切换至自定义同步目录并写入数据' : '已恢复默认数据目录', 2600);
  }

  const todayCompletedItems = computed(() => {
    const projectMap = new Map(data.projects.map((p) => [p.id, p]));
    return data.tasks
      .filter((t) => t.done)
      .sort((a, b) => (a.completedAt ?? '').localeCompare(b.completedAt ?? ''))
      .map((t) => {
        const proj = projectMap.get(t.projectId);
        return {
          projectName: proj?.name ?? '未分类项目',
          projectColor: proj?.color ?? '#6366F1',
          title: t.title,
          completedAt: t.completedAt ?? '',
        };
      });
  });

  const totalStats = computed(() => {
    let pending = 0;
    let done = 0;
    for (const t of data.tasks) {
      if (t.done) done++;
      else pending++;
    }
    return { pending, done, total: pending + done };
  });

  return {
    data,
    isLoaded,
    resolvedDataDir,
    defaultDataDir,
    selectedProjectId,
    todayDate,
    toastMessage,
    saveStatus,
    strikingTaskIds,
    sortedProjects,
    activeDefaultProject,
    todayCompletedItems,
    totalStats,
    showToast,
    initStore,
    flushSave,
    runDailyRolloverCheck,
    applyExternalDataUpdate,
    addProject,
    updateProject,
    deleteProject,
    toggleProjectCollapsed,
    toggleProjectDoneCollapsed,
    reorderProjects,
    reorderTaskTo,
    setDefaultProject,
    addStatusTag,
    updateStatusTag,
    deleteStatusTag,
    moveStatusTag,
    resetDefaultStatuses,
    addTask,
    toggleTaskDone,
    updateTaskContent,
    setTaskTag,
    moveTaskToProject,
    deleteTask,
    getProjectTasks,
    updateSettings,
    exportDataJson,
    parseImportCandidate,
    importAppData,
    inspectDirectory,
    switchDataDirectory,
  };
}
