<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import {
  Check,
  Compass,
  FolderPlus,
  History,
  Lock,
  LockOpen,
  Pin,
  PinOff,
  Settings,
  X,
} from 'lucide-vue-next';
import { PROJECT_COLORS, type AppData, type Project, type Task, type TaskStatusTag } from './types/quest';
import {
  formatDurationBetween,
  formatFullLocalDateTime,
} from './utils/date';
import {
  cleanupShortcuts,
  getAgentBridgePaths,
  hideWindowToTray,
  quitApplication,
  registerSummonShortcut,
  setClickThroughLock,
  setUnlockShortcutActive,
  setWindowAlwaysOnTop,
  subscribeAppEvents,
  subscribeWindowFocus,
  summonMainWindow,
  UNLOCK_FALLBACK_SHORTCUT,
  updateUnlockButtonRect,
  type AgentBridgePaths,
} from './services/desktop';
import { useQuestStore } from './composables/useQuestStore';
import { usePointerDrag } from './composables/usePointerDrag';
import { useAgentParty } from './composables/useAgentParty';
import { playAgentAlertChime, sendAgentOsNotification } from './utils/alerts';
import AgentPartyBar from './components/AgentPartyBar.vue';
import QuickInputBar from './components/QuickInputBar.vue';
import ProjectGroup from './components/ProjectGroup.vue';
import TaskContextMenu from './components/TaskContextMenu.vue';
import StatusPickerPopover, {
  type PopoverAnchorRect,
} from './components/StatusPickerPopover.vue';
import HistoryDrawer from './components/HistoryDrawer.vue';
import SettingsDrawer from './components/SettingsDrawer.vue';

const store = useQuestStore();
const agentParty = useAgentParty(
  () => store.data.settings,
  (msg, ms) => store.showToast(msg, ms)
);
const mainScrollRef = ref<HTMLElement | null>(null);
const quickInputRef = ref<InstanceType<typeof QuickInputBar> | null>(null);
const settingsDrawerRef = ref<InstanceType<typeof SettingsDrawer> | null>(null);
const lockBtnRef = ref<HTMLButtonElement | null>(null);

// Smooth Pointer-Event Drag for Projects & Pending Tasks
const drag = usePointerDrag(mainScrollRef, {
  onDropProject(sourceId, targetId, position) {
    store.reorderProjects(sourceId, targetId, position);
  },
  onDropTask(sourceTaskId, targetProjectId, targetTaskId, position) {
    store.reorderTaskTo(sourceTaskId, targetProjectId, targetTaskId, position);
  },
});

// Subtle Hover Time Capsule (380ms dwell, zero permanent clutter)
const hoveredTimeTooltip = ref<{
  task: Task;
  anchor: PopoverAnchorRect;
} | null>(null);
let hoverTooltipTimer: ReturnType<typeof setTimeout> | null = null;

// Window state: focus, hover, click-through lock, drawers
const isWindowFocused = ref(true);
const isMouseHovering = ref(false);
const isLocked = ref(false);
const activeDrawer = ref<'none' | 'history' | 'settings'>('none');
const shortcutError = ref<string | null>(null);
const agentBridgePaths = ref<AgentBridgePaths>({
  exePath: 'questnote.exe',
  mcpScriptPath: 'agent/questnote-mcp.mjs',
  cliScriptPath: 'agent/questnote-cli.mjs',
});

// New project inline creator
const showNewProject = ref(false);
const newProjectName = ref('');
const newProjectColor = ref(PROJECT_COLORS[0].hex);
const newProjectInputRef = ref<HTMLInputElement | null>(null);

// Task right-click context menu & floating 1-click status picker popover
const contextMenu = ref<{ task: Task; x: number; y: number } | null>(null);
const editTriggerMap = ref<Record<string, number>>({});
const quickInputTag = ref<TaskStatusTag>('none');
const statusPicker = ref<{
  mode: 'quick-input' | 'task';
  taskId?: string;
  currentTag: TaskStatusTag;
  anchor: PopoverAnchorRect;
} | null>(null);

let rolloverTimer: ReturnType<typeof setInterval> | null = null;
let unlistenFocus: (() => void) | null = null;
let unlistenAppEvents: (() => void) | null = null;
let resizeObserver: ResizeObserver | null = null;

const panelOpacity = computed(() => {
  if (isWindowFocused.value || isMouseHovering.value || activeDrawer.value !== 'none') {
    return 1;
  }
  return store.data.settings.unfocusedOpacity;
});

function measureLockButtonRect() {
  const el = lockBtnRef.value;
  if (!el) return null;
  const r = el.getBoundingClientRect();
  return { x: r.left, y: r.top, width: r.width, height: r.height };
}

async function applyLockState(nextLocked: boolean) {
  if (nextLocked) {
    activeDrawer.value = 'none';
    contextMenu.value = null;
    statusPicker.value = null;
  }
  isLocked.value = nextLocked;
  await nextTick();
  const rect = measureLockButtonRect();
  try {
    await setClickThroughLock(nextLocked, rect);
    await setUnlockShortcutActive(nextLocked, () => {
      void applyLockState(false);
    });
    if (nextLocked) {
      store.showToast(
        `已锁定防误触 · 点击解锁图标或按 ${UNLOCK_FALLBACK_SHORTCUT.replace('CommandOrControl', 'Ctrl/⌘')} 解除`,
        3000
      );
    } else {
      store.showToast('已解除防误触锁定', 1800);
    }
  } catch (err) {
    console.error('Failed to update click-through lock:', err);
    isLocked.value = false;
  }
}

async function togglePin() {
  const next = !store.data.settings.alwaysOnTop;
  store.updateSettings({ alwaysOnTop: next });
  try {
    await setWindowAlwaysOnTop(next);
    store.showToast(next ? '已开启窗口始终置顶' : '已取消窗口置顶', 1800);
  } catch (err) {
    console.error('Failed to toggle alwaysOnTop:', err);
  }
}

function handleSummonTriggered() {
  activeDrawer.value = 'none';
  void summonMainWindow().then(() => {
    quickInputRef.value?.focusInput();
  });
}

async function applyGlobalShortcut(shortcut: string) {
  const result = await registerSummonShortcut(shortcut, handleSummonTriggered);
  if (result.ok) {
    shortcutError.value = null;
    store.updateSettings({ globalShortcut: shortcut });
    store.showToast(
      `快捷键已更新：${shortcut.replace(/CommandOrControl/gi, 'Ctrl/⌘')}`,
      2200
    );
  } else {
    shortcutError.value = result.error || '未知错误';
  }
}

async function handleInspectAndPickDir(dirPath: string) {
  try {
    const inspected = await store.inspectDirectory(dirPath);
    if (inspected.hasExistingData) {
      settingsDrawerRef.value?.showConflictPrompt(dirPath);
    } else {
      await store.switchDataDirectory(dirPath, 'migrate');
    }
  } catch (err) {
    console.error('Inspect directory failed:', err);
    store.showToast('无法访问所选目录，请检查文件夹权限', 3200);
  }
}

async function handleConfirmSwitchDir(payload: {
  dirPath: string | null;
  mode: 'migrate' | 'load_existing';
}) {
  try {
    await store.switchDataDirectory(payload.dirPath, payload.mode);
    // Re-sync window pin & shortcut in case loaded cloud data has different settings
    await setWindowAlwaysOnTop(store.data.settings.alwaysOnTop);
    const res = await registerSummonShortcut(
      store.data.settings.globalShortcut,
      handleSummonTriggered
    );
    shortcutError.value = res.ok ? null : res.error || '快捷键注册失败';
  } catch (err) {
    console.error('Switch directory failed:', err);
    store.showToast('切换数据目录失败，请确认目录可写', 3200);
  }
}

async function handleRequestExportJson() {
  const json = store.exportDataJson();
  await settingsDrawerRef.value?.handleExportBackup(json);
}

function handleParseImportFile(payload: { filePath: string; content: string }) {
  try {
    const parsed = store.parseImportCandidate(payload.content);
    settingsDrawerRef.value?.showImportPreview(payload.filePath, parsed);
  } catch (err) {
    settingsDrawerRef.value?.showImportError(
      err instanceof Error ? err.message : '无法解析所选 JSON 文件'
    );
  }
}

async function handleConfirmImportData(payload: {
  data: AppData;
  mode: 'replace' | 'merge';
}) {
  try {
    await store.importAppData(payload.data, payload.mode);
    if (payload.mode === 'replace') {
      await setWindowAlwaysOnTop(store.data.settings.alwaysOnTop);
      const res = await registerSummonShortcut(
        store.data.settings.globalShortcut,
        handleSummonTriggered
      );
      shortcutError.value = res.ok ? null : res.error || '快捷键注册失败';
    }
  } catch (err) {
    console.error('Import data failed:', err);
    store.showToast('导入失败，请检查数据目录写入权限', 3200);
  }
}

async function handleTestAgentAlert() {
  if (store.data.settings.agentSoundEnabled) {
    playAgentAlertChime('done');
  }
  if (store.data.settings.agentNotificationEnabled) {
    await sendAgentOsNotification({
      id: 'test',
      agent: 'QuestNote',
      workspace: '测试提醒',
      cwd: '',
      title: 'Agent 提醒通道测试成功',
      summary: '当 Codex / Claude Code / Antigravity 完成任务或等待确认时将这样通知你',
      status: 'done',
      taskId: null,
      startedAt: new Date().toISOString(),
      updatedAt: new Date().toISOString(),
      finishedAt: new Date().toISOString(),
    });
  }
  store.showToast('已触发测试提示音与系统通知', 2200);
}

async function handleCloseToTray() {
  await store.flushSave();
  await hideWindowToTray();
}

async function handleQuitApp() {
  await store.flushSave();
  await cleanupShortcuts();
  await quitApplication();
}

function openNewProjectForm() {
  newProjectColor.value =
    PROJECT_COLORS[store.data.projects.length % PROJECT_COLORS.length].hex;
  newProjectName.value = '';
  showNewProject.value = true;
  void nextTick(() => {
    newProjectInputRef.value?.focus();
  });
}

function createProject() {
  const created = store.addProject(newProjectName.value, newProjectColor.value);
  if (created) {
    newProjectName.value = '';
    showNewProject.value = false;
  }
}

function handleQuickSubmit(payload: {
  title: string;
  note: string;
  projectId: string | null;
  tag: TaskStatusTag;
}) {
  store.addTask(payload.title, payload.projectId, payload.tag, payload.note);
}

function triggerEditTask(taskId: string) {
  editTriggerMap.value = {
    ...editTriggerMap.value,
    [taskId]: (editTriggerMap.value[taskId] || 0) + 1,
  };
}

function clearHoverTooltip() {
  if (hoverTooltipTimer) {
    clearTimeout(hoverTooltipTimer);
    hoverTooltipTimer = null;
  }
  hoveredTimeTooltip.value = null;
}

function handleHoverTimeEnter(payload: { task: Task; anchor: PopoverAnchorRect }) {
  if (isLocked.value || drag.state.active || statusPicker.value || contextMenu.value) return;
  if (hoverTooltipTimer) clearTimeout(hoverTooltipTimer);
  hoverTooltipTimer = setTimeout(() => {
    if (!drag.state.active && !statusPicker.value && !contextMenu.value) {
      hoveredTimeTooltip.value = payload;
    }
  }, 380);
}

function handleHoverTimeLeave(taskId: string) {
  if (hoverTooltipTimer) {
    clearTimeout(hoverTooltipTimer);
    hoverTooltipTimer = null;
  }
  if (hoveredTimeTooltip.value?.task.id === taskId) {
    hoveredTimeTooltip.value = null;
  }
}

const hoverTooltipStyle = computed(() => {
  const tip = hoveredTimeTooltip.value;
  if (!tip) return {};
  const estHeight = 30;
  const topAbove = tip.anchor.top - estHeight - 4;
  const top = topAbove >= 44 ? topAbove : tip.anchor.bottom + 4;
  const left = Math.max(10, Math.min(tip.anchor.left + 12, window.innerWidth - 250));
  return {
    top: `${Math.round(top)}px`,
    left: `${Math.round(left)}px`,
    maxWidth: `${Math.max(200, window.innerWidth - 20)}px`,
  };
});

const hoverTooltipDetails = computed(() => {
  const tip = hoveredTimeTooltip.value;
  if (!tip) return null;
  const t = tip.task;
  const today = store.todayDate.value;
  const createdStr = formatFullLocalDateTime(t.createdAtTime, t.createdAt, today);
  if (t.done && t.completedAt) {
    const completedStr = formatFullLocalDateTime(t.completedAt, today, today);
    const duration = formatDurationBetween(t.createdAtTime, t.completedAt);
    return {
      isDone: true,
      createdStr,
      completedStr,
      duration,
    };
  }
  const age = t.createdAtTime
    ? formatDurationBetween(t.createdAtTime, new Date().toISOString())
    : null;
  return {
    isDone: false,
    createdStr,
    completedStr: '',
    duration: age,
  };
});

function handleProjectPointerDown(payload: { event: PointerEvent; project: Project }) {
  if (isLocked.value) return;
  clearHoverTooltip();
  drag.beginDrag(payload.event, {
    kind: 'project',
    id: payload.project.id,
    label: payload.project.name,
    color: payload.project.color,
  });
}

function handleTaskPointerDown(payload: {
  event: PointerEvent;
  task: Task;
  color: string;
}) {
  if (isLocked.value) return;
  clearHoverTooltip();
  drag.beginDrag(payload.event, {
    kind: 'task',
    id: payload.task.id,
    label: payload.task.title,
    color: payload.color,
  });
}

const dragGhostStyle = computed(() => {
  const maxX = Math.max(16, window.innerWidth - 210);
  const maxY = Math.max(16, window.innerHeight - 40);
  return {
    left: `${Math.min(Math.max(8, drag.state.pointerX + 12), maxX)}px`,
    top: `${Math.min(Math.max(8, drag.state.pointerY - 14), maxY)}px`,
  };
});

function getProjectDropIndicator(projectId: string) {
  if (drag.state.dropProject && drag.state.dropProject.projectId === projectId) {
    return drag.state.dropProject.position;
  }
  return null;
}

function openTaskContextMenu(payload: { task: Task; x: number; y: number }) {
  if (isLocked.value) return;
  statusPicker.value = null;
  contextMenu.value = payload;
}

function openQuickInputStatusPicker(anchor: PopoverAnchorRect) {
  if (isLocked.value) return;
  contextMenu.value = null;
  if (statusPicker.value?.mode === 'quick-input') {
    statusPicker.value = null;
    return;
  }
  statusPicker.value = {
    mode: 'quick-input',
    currentTag: quickInputTag.value,
    anchor,
  };
}

function openTaskStatusPicker(payload: {
  taskId: string;
  currentTag: TaskStatusTag;
  anchor: PopoverAnchorRect;
}) {
  if (isLocked.value) return;
  contextMenu.value = null;
  if (
    statusPicker.value?.mode === 'task' &&
    statusPicker.value.taskId === payload.taskId
  ) {
    statusPicker.value = null;
    return;
  }
  statusPicker.value = {
    mode: 'task',
    taskId: payload.taskId,
    currentTag: payload.currentTag,
    anchor: payload.anchor,
  };
}

function handleStatusPickerSelect(tag: TaskStatusTag) {
  const picker = statusPicker.value;
  if (!picker) return;
  if (picker.mode === 'quick-input') {
    quickInputTag.value = tag;
  } else if (picker.taskId) {
    store.setTaskTag(picker.taskId, tag);
  }
  statusPicker.value = null;
}

function openStatusManagerInSettings() {
  statusPicker.value = null;
  contextMenu.value = null;
  activeDrawer.value = 'settings';
  void nextTick(() => {
    settingsDrawerRef.value?.focusStatusManager();
  });
}

function handleWindowResize() {
  if (!isLocked.value) return;
  const rect = measureLockButtonRect();
  if (rect) {
    void updateUnlockButtonRect(rect);
  }
}

function handleGlobalKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape') return;
  if (activeDrawer.value === 'none') return;
  const active = document.activeElement as HTMLElement | null;
  if (active && (active.tagName === 'INPUT' || active.tagName === 'TEXTAREA')) return;
  activeDrawer.value = 'none';
}

function handleBeforeUnload() {
  void store.flushSave();
}

watch(isLocked, (locked) => {
  if (locked) {
    void nextTick(() => {
      const rect = measureLockButtonRect();
      if (rect) void updateUnlockButtonRect(rect);
    });
  }
});

onMounted(async () => {
  await store.initStore();
  await agentParty.initAgentParty();

  // Apply persisted always-on-top & global summon shortcut
  await setWindowAlwaysOnTop(store.data.settings.alwaysOnTop);
  const shortcutRes = await registerSummonShortcut(
    store.data.settings.globalShortcut,
    handleSummonTriggered
  );
  if (!shortcutRes.ok) {
    shortcutError.value = shortcutRes.error || '注册失败';
  }

  // Subscribe to focus changes (unfocused opacity + wake-from-sleep rollover check)
  unlistenFocus = await subscribeWindowFocus((focused) => {
    isWindowFocused.value = focused;
    if (focused) {
      store.runDailyRolloverCheck();
    } else {
      void store.flushSave();
    }
  });

  // Subscribe to Rust tray / summon / unlock / external AI sync events
  unlistenAppEvents = await subscribeAppEvents({
    onFocusQuickInput: () => {
      activeDrawer.value = 'none';
      quickInputRef.value?.focusInput();
    },
    onLockChanged: (locked) => {
      isLocked.value = locked;
      if (!locked) {
        void setUnlockShortcutActive(false, () => {});
      }
    },
    onExternalDataChanged: (rawJson) => {
      store.applyExternalDataUpdate(rawJson);
    },
    onAgentsChanged: (rawJson) => {
      agentParty.handleExternalAgentsChanged(rawJson);
    },
  });

  agentBridgePaths.value = await getAgentBridgePaths();

  // Every 60s check for midnight daily rollover
  rolloverTimer = setInterval(() => {
    store.runDailyRolloverCheck();
  }, 60_000);

  window.addEventListener('resize', handleWindowResize);
  window.addEventListener('keydown', handleGlobalKeydown);
  window.addEventListener('beforeunload', handleBeforeUnload);

  if (typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver(handleWindowResize);
    resizeObserver.observe(document.documentElement);
  }
});

onBeforeUnmount(() => {
  clearHoverTooltip();
  if (rolloverTimer) clearInterval(rolloverTimer);
  if (unlistenFocus) unlistenFocus();
  if (unlistenAppEvents) unlistenAppEvents();
  if (resizeObserver) resizeObserver.disconnect();
  window.removeEventListener('resize', handleWindowResize);
  window.removeEventListener('keydown', handleGlobalKeydown);
  window.removeEventListener('beforeunload', handleBeforeUnload);
  void store.flushSave();
  void cleanupShortcuts();
});
</script>

<template>
  <div
    class="w-full h-full p-0.5 select-none transition-opacity duration-200 ease-out"
    :class="{ 'qn-locked-mode': isLocked }"
    :style="{ opacity: panelOpacity }"
    @mouseenter="isMouseHovering = true"
    @mouseleave="isMouseHovering = false"
  >
    <div
      class="quest-panel relative w-full h-full rounded-xl overflow-hidden flex flex-col text-slate-100"
      :class="isLocked ? 'border-amber-300/35' : ''"
    >
      <!-- Top RPG Accent Hairline -->
      <div class="quest-top-glint h-[1.5px] w-full shrink-0" />

      <!-- Title / Control Bar (Draggable) -->
      <header
        :data-tauri-drag-region="isLocked ? undefined : ''"
        class="h-10 px-3 flex items-center justify-between gap-2 border-b border-white/[0.08] shrink-0"
      >
        <div
          :data-tauri-drag-region="isLocked ? undefined : ''"
          class="flex items-center gap-2 min-w-0 flex-1"
          :class="isLocked ? '' : 'cursor-grab active:cursor-grabbing'"
        >
          <span
            :data-tauri-drag-region="isLocked ? undefined : ''"
            class="w-5 h-5 rounded-md bg-indigo-500/20 border border-indigo-400/35 flex items-center justify-center shrink-0"
          >
            <Compass class="w-3.5 h-3.5 text-amber-300 pointer-events-none" />
          </span>
          <span
            :data-tauri-drag-region="isLocked ? undefined : ''"
            class="text-xs font-semibold tracking-wider uppercase text-slate-100/95 truncate"
          >
            QuestNote
          </span>
          <span
            :data-tauri-drag-region="isLocked ? undefined : ''"
            class="text-[10px] font-mono px-1.5 py-0.5 rounded bg-white/[0.06] text-slate-400 shrink-0"
          >
            {{ store.totalStats.value.done }}/{{ store.totalStats.value.total }}
          </span>
        </div>

        <!-- Micro Control Icons -->
        <div class="flex items-center gap-0.5 shrink-0">
          <!-- Always on Top Pin -->
          <button
            type="button"
            :title="store.data.settings.alwaysOnTop ? '取消窗口置顶' : '窗口始终置顶'"
            class="w-7 h-7 rounded-md flex items-center justify-center transition-colors cursor-pointer"
            :class="
              store.data.settings.alwaysOnTop
                ? 'text-amber-300 bg-amber-400/15 hover:bg-amber-400/25'
                : 'text-slate-400 hover:text-slate-100 hover:bg-white/[0.08]'
            "
            @click="togglePin"
          >
            <PinOff v-if="store.data.settings.alwaysOnTop" class="w-3.5 h-3.5" />
            <Pin v-else class="w-3.5 h-3.5" />
          </button>

          <!-- Click-Through Anti-Mistouch Lock (Remains Interactive While Locked!) -->
          <button
            ref="lockBtnRef"
            type="button"
            :title="isLocked ? '点击解除防误触锁定（鼠标穿透中）' : '开启防误触锁定（鼠标穿透）'"
            class="qn-unlock-interactive w-7 h-7 rounded-md flex items-center justify-center transition-all cursor-pointer"
            :class="
              isLocked
                ? 'text-amber-200 bg-amber-500/30 border border-amber-300/75 shadow-[0_0_12px_rgba(245,182,66,0.45)] hover:bg-amber-500/45'
                : 'text-slate-400 hover:text-slate-100 hover:bg-white/[0.08]'
            "
            @click="applyLockState(!isLocked)"
          >
            <Lock v-if="isLocked" class="w-3.5 h-3.5" />
            <LockOpen v-else class="w-3.5 h-3.5" />
          </button>

          <!-- History & Daily Report -->
          <button
            type="button"
            title="历史归档与 Markdown 日报"
            class="w-7 h-7 rounded-md flex items-center justify-center transition-colors cursor-pointer"
            :class="
              activeDrawer === 'history'
                ? 'text-amber-300 bg-amber-400/15'
                : 'text-slate-400 hover:text-slate-100 hover:bg-white/[0.08]'
            "
            @click="activeDrawer = activeDrawer === 'history' ? 'none' : 'history'"
          >
            <History class="w-3.5 h-3.5" />
          </button>

          <!-- Settings -->
          <button
            type="button"
            title="快捷键、透明度与同步目录设置"
            class="w-7 h-7 rounded-md flex items-center justify-center transition-colors cursor-pointer"
            :class="
              activeDrawer === 'settings'
                ? 'text-indigo-300 bg-indigo-500/20'
                : 'text-slate-400 hover:text-slate-100 hover:bg-white/[0.08]'
            "
            @click="activeDrawer = activeDrawer === 'settings' ? 'none' : 'settings'"
          >
            <Settings class="w-3.5 h-3.5" />
          </button>

          <!-- Close -> Hide to Tray -->
          <button
            type="button"
            title="隐藏到系统托盘（不退出程序）"
            class="w-7 h-7 rounded-md flex items-center justify-center text-slate-400 hover:text-rose-300 hover:bg-rose-500/15 transition-colors cursor-pointer"
            @click="handleCloseToTray"
          >
            <X class="w-3.5 h-3.5" />
          </button>
        </div>
      </header>

      <!-- Click-through Locked Banner -->
      <div
        v-if="isLocked"
        class="px-3 py-1 bg-amber-500/15 border-b border-amber-400/25 flex items-center justify-between text-[10px] text-amber-200 shrink-0"
      >
        <span>防误触锁定中 · 面板已鼠标穿透</span>
        <span class="font-mono opacity-80">点击锁图标或 Ctrl/⌘+Shift+L 解锁</span>
      </div>

      <!-- Live AI Agent Party Workbench Bar (Auto-hides when 0 sessions) -->
      <AgentPartyBar
        :sessions="agentParty.sortedSessions.value"
        :counts="agentParty.counts.value"
        :collapsed="agentParty.collapsed.value"
        :now-ms="agentParty.nowMs.value"
        :flashing-ids="agentParty.flashingIds"
        :tasks="store.data.tasks"
        @toggle-collapse="agentParty.collapsed.value = !agentParty.collapsed.value"
        @dismiss="agentParty.dismissSession"
        @clear-done="agentParty.clearDoneSessions"
        @mark-status="({ sessionId, status }) => agentParty.markSessionStatus(sessionId, status)"
        @complete-linked-task="store.toggleTaskDone"
      />

      <!-- Top Quick Input Bar with @Project Fuzzy Match -->
      <QuickInputBar
        ref="quickInputRef"
        :projects="store.sortedProjects.value"
        :default-project="store.activeDefaultProject.value"
        :statuses="store.data.statuses"
        :selected-tag="quickInputTag"
        @submit="handleQuickSubmit"
        @select-default-project="store.setDefaultProject"
        @open-status-picker="openQuickInputStatusPicker"
        @reset-tag="quickInputTag = 'none'"
      />

      <!-- Main Quest Project List -->
      <main
        ref="mainScrollRef"
        class="flex-1 overflow-y-auto quest-scroll px-3 py-2.5 space-y-2.5"
        @scroll.passive="clearHoverTooltip"
      >
        <ProjectGroup
          v-for="proj in store.sortedProjects.value"
          :key="proj.id"
          :project="proj"
          :pending-tasks="store.getProjectTasks(proj.id).pending"
          :done-tasks="store.getProjectTasks(proj.id).done"
          :statuses="store.data.statuses"
          :is-default="proj.id === store.activeDefaultProject.value?.id"
          :today-date="store.todayDate.value"
          :striking-task-ids="store.strikingTaskIds"
          :is-dragging-project-self="
            drag.state.active && drag.state.kind === 'project' && drag.state.sourceId === proj.id
          "
          :project-drop-indicator="getProjectDropIndicator(proj.id)"
          :dragging-task-id="
            drag.state.active && drag.state.kind === 'task' ? drag.state.sourceId : null
          "
          :task-drop-target="drag.state.dropTask"
          :just-dragged="drag.state.justDragged"
          :edit-trigger-map="editTriggerMap"
          @toggle-collapse="store.toggleProjectCollapsed"
          @toggle-done-collapse="store.toggleProjectDoneCollapsed"
          @set-default="store.setDefaultProject"
          @update-project="
            ({ projectId, name, color }) =>
              store.updateProject(projectId, { name, color })
          "
          @delete-project="store.deleteProject"
          @toggle-task="store.toggleTaskDone"
          @edit-task="store.updateTaskContent"
          @open-task-status-picker="openTaskStatusPicker"
          @task-contextmenu="openTaskContextMenu"
          @project-pointerdown="handleProjectPointerDown"
          @task-pointerdown="handleTaskPointerDown"
          @hover-time-enter="handleHoverTimeEnter"
          @hover-time-leave="handleHoverTimeLeave"
        />

        <!-- Inline New Project Form -->
        <div
          v-if="showNewProject"
          class="rounded-xl bg-white/[0.04] border border-indigo-400/35 p-2.5 space-y-2"
        >
          <div class="flex items-center gap-1.5">
            <input
              ref="newProjectInputRef"
              v-model="newProjectName"
              type="text"
              placeholder="输入新项目名称（如：后端重构 / 支线调研）"
              class="flex-1 min-w-0 px-2 py-1 rounded bg-black/45 border border-white/15 focus:border-indigo-400/60 text-xs text-white placeholder:text-slate-500 outline-none select-text"
              @keydown.enter.prevent="createProject"
              @keydown.esc.prevent="showNewProject = false"
            />
            <button
              type="button"
              class="w-6 h-6 rounded bg-indigo-500/35 hover:bg-indigo-500/55 text-indigo-100 flex items-center justify-center cursor-pointer"
              title="确认创建"
              @click="createProject"
            >
              <Check class="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              class="w-6 h-6 rounded bg-white/[0.06] hover:bg-white/[0.12] text-slate-300 flex items-center justify-center cursor-pointer"
              title="取消"
              @click="showNewProject = false"
            >
              <X class="w-3.5 h-3.5" />
            </button>
          </div>
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-1.5 flex-wrap">
              <button
                v-for="swatch in PROJECT_COLORS"
                :key="swatch.hex"
                type="button"
                :title="swatch.name"
                class="w-4 h-4 rounded-full transition-transform cursor-pointer"
                :class="
                  newProjectColor === swatch.hex
                    ? 'ring-2 ring-white ring-offset-1 ring-offset-[#12141a] scale-110'
                    : 'opacity-75 hover:opacity-100'
                "
                :style="{ backgroundColor: swatch.hex }"
                @click="newProjectColor = swatch.hex"
              />
            </div>
            <span class="text-[10px] text-slate-500 shrink-0">Enter 创建</span>
          </div>
        </div>

        <button
          v-else
          type="button"
          class="w-full py-2 rounded-xl border border-dashed border-white/[0.11] hover:border-indigo-400/45 hover:bg-white/[0.03] text-xs text-slate-400 hover:text-slate-200 flex items-center justify-center gap-1.5 transition-colors cursor-pointer"
          @click="openNewProjectForm"
        >
          <FolderPlus class="w-3.5 h-3.5 text-indigo-300/80" />
          <span>新建项目分组</span>
        </button>
      </main>

      <!-- Floating Toast -->
      <div
        v-if="store.toastMessage.value"
        class="pointer-events-none absolute left-3 right-3 bottom-9 z-40 flex justify-center"
      >
        <div
          class="px-3 py-1.5 rounded-lg bg-[#191d29]/95 border border-amber-300/30 text-[11px] text-amber-100 shadow-lg backdrop-blur-md text-center"
        >
          {{ store.toastMessage.value }}
        </div>
      </div>

      <!-- Status Footer -->
      <footer
        class="h-7 px-3 border-t border-white/[0.06] flex items-center justify-between text-[10px] text-slate-500 shrink-0"
      >
        <span class="font-mono">{{ store.todayDate.value }}</span>
        <span class="flex items-center gap-1.5">
          <span
            class="w-1.5 h-1.5 rounded-full"
            :class="{
              'bg-emerald-400/80':
                store.saveStatus.value === 'saved' || store.saveStatus.value === 'idle',
              'bg-amber-400 animate-pulse': store.saveStatus.value === 'saving',
              'bg-rose-400': store.saveStatus.value === 'error',
            }"
          />
          <span>
            {{
              store.saveStatus.value === 'saving'
                ? '正在写入…'
                : store.saveStatus.value === 'error'
                  ? '写入异常'
                  : store.data.settings.customDataDir
                    ? '自定义目录已同步'
                    : '本地已同步'
            }}
          </span>
        </span>
      </footer>

      <!-- History & Markdown Daily Report Drawer -->
      <HistoryDrawer
        :open="activeDrawer === 'history'"
        :today-date="store.todayDate.value"
        :today-completed="store.todayCompletedItems.value"
        :archives="store.data.archives"
        @close="activeDrawer = 'none'"
        @copied="store.showToast($event)"
      />

      <!-- Settings Drawer -->
      <SettingsDrawer
        ref="settingsDrawerRef"
        :open="activeDrawer === 'settings'"
        :settings="store.data.settings"
        :statuses="store.data.statuses"
        :resolved-data-dir="store.resolvedDataDir.value"
        :default-data-dir="store.defaultDataDir.value"
        :shortcut-error="shortcutError"
        :agent-bridge-paths="agentBridgePaths"
        @close="activeDrawer = 'none'"
        @update-opacity="store.updateSettings({ unfocusedOpacity: $event })"
        @toggle-always-on-top="togglePin"
        @update-shortcut="applyGlobalShortcut"
        @inspect-and-pick-dir="handleInspectAndPickDir"
        @confirm-switch-dir="handleConfirmSwitchDir"
        @add-status="store.addStatusTag"
        @update-status="
          ({ id, label, color, pulse }) =>
            store.updateStatusTag(id, { label, color, pulse })
        "
        @delete-status="store.deleteStatusTag"
        @move-status="({ id, direction }) => store.moveStatusTag(id, direction)"
        @reset-statuses="store.resetDefaultStatuses"
        @request-export-json="handleRequestExportJson"
        @parse-import-file="handleParseImportFile"
        @confirm-import-data="handleConfirmImportData"
        @toggle-agent-sound="
          store.updateSettings({
            agentSoundEnabled: !store.data.settings.agentSoundEnabled,
          })
        "
        @toggle-agent-notification="
          store.updateSettings({
            agentNotificationEnabled: !store.data.settings.agentNotificationEnabled,
          })
        "
        @test-agent-alert="handleTestAgentAlert"
        @copied="store.showToast($event)"
        @quit-app="handleQuitApp"
      />

      <!-- Floating Ghost Pill while Pointer-Dragging Project or Task -->
      <div
        v-if="drag.state.active"
        class="pointer-events-none fixed z-50 px-2.5 py-1.5 rounded-lg bg-[#161926]/95 border border-indigo-400/55 shadow-2xl backdrop-blur-md flex items-center gap-2 max-w-[200px]"
        :style="dragGhostStyle"
      >
        <span
          class="w-2 h-2 shrink-0"
          :class="drag.state.kind === 'task' ? 'rotate-45 rounded-[1.5px]' : 'rounded-full'"
          :style="{
            backgroundColor: drag.state.sourceColor,
            boxShadow: `0 0 8px ${drag.state.sourceColor}`,
          }"
        />
        <span class="text-[11.5px] font-medium text-white truncate">
          {{ drag.state.sourceLabel }}
        </span>
      </div>

      <!-- Subtle Floating Hover Time Capsule -->
      <div
        v-if="hoveredTimeTooltip && hoverTooltipDetails && !drag.state.active"
        class="pointer-events-none fixed z-40 px-2.5 py-1 rounded-lg bg-[#131621]/95 border border-white/15 shadow-xl backdrop-blur-md text-[10.5px] text-slate-300 flex items-center gap-1.5 flex-wrap"
        :style="hoverTooltipStyle"
      >
        <span class="text-slate-400">添加</span>
        <span class="font-mono text-slate-200">{{ hoverTooltipDetails.createdStr }}</span>
        <template v-if="hoverTooltipDetails.isDone">
          <span class="text-slate-600">→</span>
          <span class="text-emerald-300/90">完成</span>
          <span class="font-mono text-emerald-200">{{ hoverTooltipDetails.completedStr }}</span>
          <span
            v-if="hoverTooltipDetails.duration"
            class="text-amber-300/90 font-medium"
          >
            · 耗时 {{ hoverTooltipDetails.duration }}
          </span>
        </template>
        <template v-else-if="hoverTooltipDetails.duration">
          <span class="text-slate-500">· 已进行 {{ hoverTooltipDetails.duration }}</span>
        </template>
      </div>

      <!-- 1-Click Floating Status Picker Popover -->
      <StatusPickerPopover
        v-if="statusPicker"
        :statuses="store.data.statuses"
        :current-tag="statusPicker.currentTag"
        :anchor="statusPicker.anchor"
        @select="handleStatusPickerSelect"
        @manage="openStatusManagerInSettings"
        @close="statusPicker = null"
      />

      <!-- Custom Task Right-Click Context Menu -->
      <TaskContextMenu
        v-if="contextMenu"
        :task="contextMenu.task"
        :projects="store.sortedProjects.value"
        :statuses="store.data.statuses"
        :x="contextMenu.x"
        :y="contextMenu.y"
        @close="contextMenu = null"
        @edit-task="triggerEditTask"
        @set-tag="store.setTaskTag"
        @move-project="store.moveTaskToProject"
        @delete="store.deleteTask"
        @manage-statuses="openStatusManagerInSettings"
      />
    </div>
  </div>
</template>
