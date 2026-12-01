<script setup lang="ts">
import { computed, nextTick, ref } from 'vue';
import {
  AlertTriangle,
  ArrowDown,
  ArrowLeft,
  ArrowUp,
  Bell,
  Bot,
  Check,
  Copy,
  Download,
  FolderOpen,
  Keyboard,
  LogOut,
  Pencil,
  Plus,
  RotateCcw,
  Settings,
  Sliders,
  Sparkles,
  Tag,
  Trash2,
  Upload,
  Volume2,
  X,
} from 'lucide-vue-next';
import {
  getStatusBadgeStyle,
  PROJECT_COLORS,
  type AppData,
  type AppSettings,
  type StatusTagDefinition,
} from '../types/quest';
import {
  copyToClipboard,
  pickDirectoryDialog,
  pickImportJsonFile,
  saveExportJsonFile,
  UNLOCK_FALLBACK_SHORTCUT,
  type AgentBridgePaths,
} from '../services/desktop';
import { DATA_FILENAME, isTauriRuntime } from '../services/storage';
import { getLocalDateString } from '../utils/date';

const props = defineProps<{
  open: boolean;
  settings: AppSettings;
  statuses: StatusTagDefinition[];
  resolvedDataDir: string;
  defaultDataDir: string;
  shortcutError: string | null;
  agentBridgePaths: AgentBridgePaths;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'update-opacity', opacity: number): void;
  (e: 'toggle-always-on-top'): void;
  (e: 'update-shortcut', shortcut: string): void;
  (e: 'inspect-and-pick-dir', dirPath: string): void;
  (
    e: 'confirm-switch-dir',
    payload: { dirPath: string | null; mode: 'migrate' | 'load_existing' }
  ): void;
  (e: 'add-status', payload: { label: string; color: string; pulse: boolean }): void;
  (
    e: 'update-status',
    payload: { id: string; label: string; color: string; pulse: boolean }
  ): void;
  (e: 'delete-status', id: string): void;
  (e: 'move-status', payload: { id: string; direction: -1 | 1 }): void;
  (e: 'reset-statuses'): void;
  (e: 'request-export-json'): void;
  (
    e: 'parse-import-file',
    payload: { filePath: string; content: string }
  ): void;
  (
    e: 'confirm-import-data',
    payload: { data: AppData; mode: 'replace' | 'merge' }
  ): void;
  (e: 'toggle-agent-sound'): void;
  (e: 'toggle-agent-notification'): void;
  (e: 'test-agent-alert'): void;
  (e: 'copied', message: string): void;
  (e: 'quit-app'): void;
}>();

const statusSectionRef = ref<HTMLElement | null>(null);
const newStatusInputRef = ref<HTMLInputElement | null>(null);
const isRecordingShortcut = ref(false);
const pendingDirConflict = ref<string | null>(null);
const pendingImportPreview = ref<{
  filePath: string;
  data: AppData;
} | null>(null);
const importError = ref<string | null>(null);
const pickingDir = ref(false);
const busyBackup = ref(false);
const copiedConfigKind = ref<
  'json' | 'codex' | 'claude_hooks' | 'agy_hooks' | 'rules' | null
>(null);

// Custom status creator & inline editor
const newStatusLabel = ref('');
const newStatusColor = ref('#A855F7');
const newStatusPulse = ref(false);

const editingStatusId = ref<string | null>(null);
const editStatusLabel = ref('');
const editStatusColor = ref('#38BDF8');
const editStatusPulse = ref(false);

const PRESET_SHORTCUTS = [
  'CommandOrControl+Shift+Space',
  'CommandOrControl+Alt+Space',
  'CommandOrControl+Shift+Q',
  'Alt+Space',
];

const displayFilePath = computed(() => {
  const dir = (props.resolvedDataDir || props.defaultDataDir || '').replace(/[\\/]+$/, '');
  if (!dir) return DATA_FILENAME;
  const sep = dir.includes('\\') ? '\\' : '/';
  return `${dir}${sep}${DATA_FILENAME}`;
});

const opacityPercent = computed(() => Math.round(props.settings.unfocusedOpacity * 100));

const mcpJsonSnippet = computed(() => {
  return JSON.stringify(
    {
      mcpServers: {
        questnote: {
          command: props.agentBridgePaths.exePath,
          args: ['--mcp'],
        },
      },
    },
    null,
    2
  );
});

const codexTomlSnippet = computed(() => {
  const escaped = props.agentBridgePaths.exePath.replace(/\\/g, '\\\\');
  return [
    `notify = ["${escaped}", "--agent-hook", "codex", "notify"]`,
    '',
    '[mcp_servers.questnote]',
    `command = "${escaped}"`,
    'args = ["--mcp"]',
  ].join('\n');
});

const claudeHooksSnippet = computed(() => {
  const quotedExe = `"${props.agentBridgePaths.exePath}"`;
  return JSON.stringify(
    {
      hooks: {
        UserPromptSubmit: [
          {
            hooks: [
              {
                type: 'command',
                command: `${quotedExe} --agent-hook claude start`,
              },
            ],
          },
        ],
        Notification: [
          {
            hooks: [
              {
                type: 'command',
                command: `${quotedExe} --agent-hook claude wait`,
              },
            ],
          },
        ],
        Stop: [
          {
            hooks: [
              {
                type: 'command',
                command: `${quotedExe} --agent-hook claude done`,
              },
            ],
          },
        ],
      },
    },
    null,
    2
  );
});

const agyHooksSnippet = computed(() => {
  const quotedExe = `"${props.agentBridgePaths.exePath}"`;
  return JSON.stringify(
    {
      'questnote-party': {
        PreInvocation: [
          {
            type: 'command',
            command: `${quotedExe} --agent-hook antigravity pre-invocation`,
            timeout: 5,
          },
        ],
        Stop: [
          {
            type: 'command',
            command: `${quotedExe} --agent-hook antigravity stop`,
            timeout: 5,
          },
        ],
      },
    },
    null,
    2
  );
});

const globalAgentRulesSnippet = `# QuestNote AI 实时工作台协作规则
- 每次开始新任务或切换阶段时，调用 QuestNote MCP 的 \`agent_start\`（传入 agent 名称如 Codex/Claude Code/Antigravity、workspace 项目名、简短中文标题），保存返回的 \`sessionId\`。
- 需要用户确认或决策时，调用 \`agent_update(sessionId, status="needs_input", summary="需要确认的内容")\`。
- 本轮全部完成后，调用 \`agent_update(sessionId, status="done", summary="一句话交付结果")\`；不要主动关闭卡片，留给用户验收后手动关闭。`;

function submitNewStatus() {
  const clean = newStatusLabel.value.trim();
  if (!clean) return;
  emit('add-status', {
    label: clean,
    color: newStatusColor.value,
    pulse: newStatusPulse.value,
  });
  newStatusLabel.value = '';
  newStatusPulse.value = false;
  newStatusColor.value =
    PROJECT_COLORS[(props.statuses.length + 1) % PROJECT_COLORS.length].hex;
}

function startEditStatus(item: StatusTagDefinition) {
  editingStatusId.value = item.id;
  editStatusLabel.value = item.label;
  editStatusColor.value = item.color;
  editStatusPulse.value = Boolean(item.pulse);
}

function saveEditStatus() {
  if (!editingStatusId.value) return;
  const clean = editStatusLabel.value.trim();
  if (!clean) return;
  emit('update-status', {
    id: editingStatusId.value,
    label: clean,
    color: editStatusColor.value,
    pulse: editStatusPulse.value,
  });
  editingStatusId.value = null;
}

async function copyAgentConfig(
  kind: 'json' | 'codex' | 'claude_hooks' | 'agy_hooks' | 'rules'
) {
  const map = {
    json: {
      text: mcpJsonSnippet.value,
      msg: '已复制通用 MCP JSON（Antigravity / Claude / Cursor）',
    },
    codex: {
      text: codexTomlSnippet.value,
      msg: '已复制 Codex 配置（MCP + notify 完成钩子）',
    },
    claude_hooks: {
      text: claudeHooksSnippet.value,
      msg: '已复制 Claude Code 生命周期 Hooks（~/.claude/settings.json）',
    },
    agy_hooks: {
      text: agyHooksSnippet.value,
      msg: '已复制 Antigravity 生命周期 Hooks（~/.gemini/config/hooks.json）',
    },
    rules: {
      text: globalAgentRulesSnippet,
      msg: '已复制全局协作规则（可贴入 AGENTS.md / CLAUDE.md / AGY Rules）',
    },
  };
  try {
    await copyToClipboard(map[kind].text);
    copiedConfigKind.value = kind;
    emit('copied', map[kind].msg);
    setTimeout(() => {
      if (copiedConfigKind.value === kind) copiedConfigKind.value = null;
    }, 2000);
  } catch (err) {
    console.error('Copy agent config failed:', err);
  }
}

function formatShortcutLabel(raw: string): string {
  return raw.replace(/CommandOrControl/gi, 'Ctrl/⌘');
}

function handleOpacityInput(event: Event) {
  const val = Number((event.target as HTMLInputElement).value);
  if (Number.isFinite(val)) {
    emit('update-opacity', Math.round(val) / 100);
  }
}

function normalizeRecordedKey(event: KeyboardEvent): string | null {
  const modifiers: string[] = [];
  if (event.ctrlKey || event.metaKey) modifiers.push('CommandOrControl');
  if (event.altKey) modifiers.push('Alt');
  if (event.shiftKey) modifiers.push('Shift');

  const ignoreOnlyModifiers = ['Control', 'Meta', 'Alt', 'Shift', 'OS'];
  if (ignoreOnlyModifiers.includes(event.key)) return null;
  if (modifiers.length === 0) return null;

  let keyPart = '';
  if (event.code === 'Space' || event.key === ' ') {
    keyPart = 'Space';
  } else if (/^Key([A-Z])$/.test(event.code)) {
    keyPart = event.code.slice(3);
  } else if (/^Digit([0-9])$/.test(event.code)) {
    keyPart = event.code.slice(5);
  } else if (/^F([1-9]|1[0-2])$/.test(event.key)) {
    keyPart = event.key;
  } else if (event.key.length === 1) {
    keyPart = event.key.toUpperCase();
  } else {
    return null;
  }

  return [...modifiers, keyPart].join('+');
}

function handleShortcutKeydown(event: KeyboardEvent) {
  if (!isRecordingShortcut.value) return;
  event.preventDefault();
  event.stopPropagation();

  if (event.key === 'Escape') {
    isRecordingShortcut.value = false;
    return;
  }

  const combo = normalizeRecordedKey(event);
  if (combo) {
    isRecordingShortcut.value = false;
    emit('update-shortcut', combo);
  }
}

async function handleChooseCustomDir() {
  if (!isTauriRuntime()) return;
  pickingDir.value = true;
  try {
    const selected = await pickDirectoryDialog(
      props.settings.customDataDir || props.defaultDataDir
    );
    if (!selected) return;
    emit('inspect-and-pick-dir', selected);
  } finally {
    pickingDir.value = false;
  }
}

function showConflictPrompt(dirPath: string) {
  pendingDirConflict.value = dirPath;
}

function resolveConflict(mode: 'migrate' | 'load_existing') {
  if (!pendingDirConflict.value) return;
  const target = pendingDirConflict.value;
  pendingDirConflict.value = null;
  emit('confirm-switch-dir', { dirPath: target, mode });
}

async function handleExportBackup(jsonContent: string) {
  busyBackup.value = true;
  try {
    const filename = `questnote-backup-${getLocalDateString()}.json`;
    const saved = await saveExportJsonFile(filename, jsonContent);
    if (saved) {
      emit('copied', `已导出备份至 ${saved}`);
    }
  } catch (err) {
    console.error('Export backup failed:', err);
    emit('copied', `导出失败：${err instanceof Error ? err.message : String(err)}`);
  } finally {
    busyBackup.value = false;
  }
}

async function handlePickImportFile() {
  if (!isTauriRuntime()) return;
  importError.value = null;
  busyBackup.value = true;
  try {
    const picked = await pickImportJsonFile();
    if (!picked) return;
    emit('parse-import-file', picked);
  } catch (err) {
    importError.value = err instanceof Error ? err.message : String(err);
  } finally {
    busyBackup.value = false;
  }
}

function showImportPreview(filePath: string, parsedData: AppData) {
  importError.value = null;
  pendingImportPreview.value = { filePath, data: parsedData };
}

function showImportError(message: string) {
  pendingImportPreview.value = null;
  importError.value = message;
}

function confirmImport(mode: 'replace' | 'merge') {
  if (!pendingImportPreview.value) return;
  const payload = pendingImportPreview.value.data;
  pendingImportPreview.value = null;
  emit('confirm-import-data', { data: payload, mode });
}

function focusStatusManager() {
  void nextTick(() => {
    statusSectionRef.value?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    newStatusInputRef.value?.focus();
  });
}

defineExpose({
  showConflictPrompt,
  showImportPreview,
  showImportError,
  handleExportBackup,
  focusStatusManager,
});
</script>

<template>
  <Transition name="drawer-slide">
    <div
      v-if="open"
      class="absolute inset-0 z-30 flex flex-col bg-[#12141c]/96 backdrop-blur-xl"
    >
      <!-- Header -->
      <div
        data-tauri-drag-region
        class="h-10 px-2.5 border-b border-white/[0.08] flex items-center justify-between gap-2 shrink-0"
      >
        <button
          type="button"
          class="px-2 py-1 rounded-md flex items-center gap-1 text-xs font-medium text-slate-300 hover:text-white hover:bg-white/[0.08] transition-colors cursor-pointer shrink-0"
          title="返回任务面板"
          @click="emit('close')"
        >
          <ArrowLeft class="w-3.5 h-3.5" />
          <span>返回</span>
        </button>

        <div
          data-tauri-drag-region
          class="flex items-center gap-1.5 min-w-0 cursor-grab active:cursor-grabbing"
        >
          <Settings class="w-3.5 h-3.5 text-indigo-300 pointer-events-none shrink-0" />
          <span
            data-tauri-drag-region
            class="text-xs font-semibold text-slate-100 truncate"
          >
            面板设置
          </span>
        </div>

        <!-- Balance spacer for centered title -->
        <div data-tauri-drag-region class="w-12 shrink-0" />
      </div>

      <!-- Settings Body -->
      <div class="flex-1 overflow-y-auto quest-scroll p-3 space-y-3.5 text-xs">
        <!-- Custom Task Status Manager -->
        <section
          ref="statusSectionRef"
          class="rounded-xl bg-white/[0.03] border border-amber-300/20 p-3 space-y-2.5"
        >
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-1.5 text-slate-200 font-semibold">
              <Tag class="w-3.5 h-3.5 text-amber-300" />
              <span>自定义任务状态</span>
            </div>
            <button
              type="button"
              class="px-1.5 py-0.5 rounded bg-white/[0.05] hover:bg-white/[0.1] text-[10px] text-slate-400 hover:text-slate-200 flex items-center gap-1 transition-colors cursor-pointer"
              title="恢复内置默认状态（AI跑中 / 待验收 / 阻塞）"
              @click="emit('reset-statuses')"
            >
              <RotateCcw class="w-2.5 h-2.5" />
              <span>恢复默认</span>
            </button>
          </div>

          <p class="text-[10.5px] text-slate-400 leading-relaxed">
            点击任务状态标签将直接弹出选择面板，一键切换；自定义状态同时支持 AI（MCP / CLI）按名称打标。
          </p>

          <!-- Status List -->
          <div class="space-y-1.5">
            <div
              v-for="(item, index) in statuses"
              :key="item.id"
              class="rounded-lg bg-black/30 border border-white/[0.07] p-1.5"
            >
              <!-- Inline Edit Mode -->
              <div v-if="editingStatusId === item.id" class="space-y-2">
                <div class="flex items-center gap-1.5">
                  <input
                    v-model="editStatusLabel"
                    type="text"
                    maxlength="16"
                    placeholder="状态名称"
                    class="flex-1 min-w-0 px-2 py-1 rounded bg-black/50 border border-indigo-400/55 text-xs text-white outline-none select-text"
                    @keydown.enter.prevent="saveEditStatus"
                    @keydown.esc.prevent="editingStatusId = null"
                  />
                  <button
                    type="button"
                    class="w-6 h-6 rounded bg-indigo-500/35 hover:bg-indigo-500/55 text-indigo-100 flex items-center justify-center cursor-pointer"
                    title="保存修改"
                    @click="saveEditStatus"
                  >
                    <Check class="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    class="w-6 h-6 rounded bg-white/[0.06] hover:bg-white/[0.12] text-slate-300 flex items-center justify-center cursor-pointer"
                    title="取消"
                    @click="editingStatusId = null"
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
                        editStatusColor === swatch.hex
                          ? 'ring-2 ring-white ring-offset-1 ring-offset-[#12141a] scale-110'
                          : 'opacity-75 hover:opacity-100'
                      "
                      :style="{ backgroundColor: swatch.hex }"
                      @click="editStatusColor = swatch.hex"
                    />
                  </div>
                  <button
                    type="button"
                    class="px-1.5 py-0.5 rounded border text-[10px] flex items-center gap-1 shrink-0 transition-colors cursor-pointer"
                    :class="
                      editStatusPulse
                        ? 'bg-sky-500/20 border-sky-400/50 text-sky-200'
                        : 'bg-white/[0.04] border-white/10 text-slate-400'
                    "
                    @click="editStatusPulse = !editStatusPulse"
                  >
                    <Sparkles class="w-2.5 h-2.5" />
                    <span>脉冲点</span>
                  </button>
                </div>
              </div>

              <!-- Display Row -->
              <div v-else class="flex items-center justify-between gap-2">
                <span
                  class="inline-flex items-center gap-1.5 px-2 py-0.5 rounded border text-[11px] font-medium"
                  :style="getStatusBadgeStyle(item.color)"
                >
                  <span
                    class="w-1.5 h-1.5 rounded-full shrink-0"
                    :class="item.pulse ? 'ai-pulse-dot' : ''"
                    :style="{ backgroundColor: item.color, color: item.color }"
                  />
                  <span>{{ item.label }}</span>
                </span>

                <div class="flex items-center gap-0.5 shrink-0">
                  <button
                    type="button"
                    :disabled="index === 0"
                    class="w-6 h-6 rounded flex items-center justify-center text-slate-500 hover:text-slate-200 hover:bg-white/[0.07] disabled:opacity-25 cursor-pointer"
                    title="上移"
                    @click="emit('move-status', { id: item.id, direction: -1 })"
                  >
                    <ArrowUp class="w-3 h-3" />
                  </button>
                  <button
                    type="button"
                    :disabled="index === statuses.length - 1"
                    class="w-6 h-6 rounded flex items-center justify-center text-slate-500 hover:text-slate-200 hover:bg-white/[0.07] disabled:opacity-25 cursor-pointer"
                    title="下移"
                    @click="emit('move-status', { id: item.id, direction: 1 })"
                  >
                    <ArrowDown class="w-3 h-3" />
                  </button>
                  <button
                    type="button"
                    class="w-6 h-6 rounded flex items-center justify-center text-slate-400 hover:text-white hover:bg-white/[0.07] cursor-pointer"
                    title="编辑状态"
                    @click="startEditStatus(item)"
                  >
                    <Pencil class="w-3 h-3" />
                  </button>
                  <button
                    type="button"
                    class="w-6 h-6 rounded flex items-center justify-center text-slate-400 hover:text-rose-300 hover:bg-rose-500/15 cursor-pointer"
                    title="删除状态（使用该状态的任务将恢复无标签）"
                    @click="emit('delete-status', item.id)"
                  >
                    <Trash2 class="w-3 h-3" />
                  </button>
                </div>
              </div>
            </div>
          </div>

          <!-- Add New Status Form -->
          <div class="pt-1 border-t border-white/[0.06] space-y-2">
            <div class="flex items-center gap-1.5">
              <input
                ref="newStatusInputRef"
                v-model="newStatusLabel"
                type="text"
                maxlength="16"
                placeholder="新增状态名（如：进行中 / 待发布 / 紧急）"
                class="flex-1 min-w-0 px-2 py-1.5 rounded-lg bg-black/40 border border-white/15 focus:border-amber-300/60 text-xs text-white placeholder:text-slate-500 outline-none select-text"
                @keydown.enter.prevent="submitNewStatus"
              />
              <button
                type="button"
                :disabled="!newStatusLabel.trim()"
                class="px-2.5 py-1.5 rounded-lg bg-amber-400/20 hover:bg-amber-400/30 border border-amber-300/45 text-amber-200 text-[11px] font-medium flex items-center gap-1 shrink-0 transition-colors cursor-pointer disabled:opacity-35"
                @click="submitNewStatus"
              >
                <Plus class="w-3 h-3" />
                <span>添加</span>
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
                    newStatusColor === swatch.hex
                      ? 'ring-2 ring-white ring-offset-1 ring-offset-[#12141a] scale-110'
                      : 'opacity-75 hover:opacity-100'
                  "
                  :style="{ backgroundColor: swatch.hex }"
                  @click="newStatusColor = swatch.hex"
                />
              </div>

              <button
                type="button"
                class="px-2 py-0.5 rounded border text-[10px] flex items-center gap-1 shrink-0 transition-colors cursor-pointer"
                :class="
                  newStatusPulse
                    ? 'bg-sky-500/20 border-sky-400/50 text-sky-200'
                    : 'bg-white/[0.04] border-white/10 text-slate-400 hover:text-slate-200'
                "
                title="开启呼吸脉冲圆点动画（适合运行中/进行中类状态）"
                @click="newStatusPulse = !newStatusPulse"
              >
                <Sparkles class="w-2.5 h-2.5" />
                <span>脉冲点动效</span>
              </button>
            </div>
          </div>
        </section>

        <!-- Global Shortcut Section -->
        <section class="rounded-xl bg-white/[0.03] border border-white/[0.07] p-3 space-y-2.5">
          <div class="flex items-center gap-1.5 text-slate-200 font-semibold">
            <Keyboard class="w-3.5 h-3.5 text-amber-300" />
            <span>全局唤起快捷键</span>
          </div>
          <p class="text-[10.5px] text-slate-400 leading-relaxed">
            任意应用下按下即可唤起面板并自动聚焦快速输入框（自动兼容 Windows Ctrl / macOS ⌘）。
          </p>

          <button
            type="button"
            class="w-full px-3 py-2 rounded-lg border text-center font-mono text-xs transition-colors cursor-pointer outline-none"
            :class="
              isRecordingShortcut
                ? 'bg-indigo-500/20 border-indigo-400 text-indigo-200 animate-pulse'
                : 'bg-black/35 border-white/15 hover:border-indigo-400/50 text-slate-100'
            "
            @click="isRecordingShortcut = !isRecordingShortcut"
            @keydown="handleShortcutKeydown"
            @blur="isRecordingShortcut = false"
          >
            {{
              isRecordingShortcut
                ? '请按下组合键（如 Ctrl+Shift+Space，Esc 取消）'
                : formatShortcutLabel(settings.globalShortcut)
            }}
          </button>

          <div
            v-if="shortcutError"
            class="px-2.5 py-1.5 rounded-lg bg-rose-500/15 border border-rose-400/35 text-[10.5px] text-rose-200 flex items-start gap-1.5"
          >
            <AlertTriangle class="w-3.5 h-3.5 shrink-0 mt-0.5" />
            <span>快捷键注册失败（可能被其他程序占用）：{{ shortcutError }}</span>
          </div>

          <div class="flex flex-wrap gap-1">
            <button
              v-for="preset in PRESET_SHORTCUTS"
              :key="preset"
              type="button"
              class="px-2 py-0.5 rounded border text-[10px] font-mono transition-colors cursor-pointer"
              :class="
                settings.globalShortcut === preset
                  ? 'bg-indigo-500/25 border-indigo-400/50 text-indigo-200'
                  : 'bg-white/[0.03] border-white/[0.08] text-slate-400 hover:text-slate-200'
              "
              @click="emit('update-shortcut', preset)"
            >
              {{ formatShortcutLabel(preset) }}
            </button>
          </div>

          <div class="text-[10px] text-slate-500 pt-0.5">
            锁定穿透解锁快捷键：<span class="font-mono text-slate-400">{{ formatShortcutLabel(UNLOCK_FALLBACK_SHORTCUT) }}</span>
            或唤起快捷键 / 点击解锁按钮
          </div>
        </section>

        <!-- Window Behavior Section -->
        <section class="rounded-xl bg-white/[0.03] border border-white/[0.07] p-3 space-y-3">
          <div class="flex items-center gap-1.5 text-slate-200 font-semibold">
            <Sliders class="w-3.5 h-3.5 text-sky-300" />
            <span>窗口显示与透明度</span>
          </div>

          <!-- Always on Top Toggle -->
          <div class="flex items-center justify-between gap-2">
            <div>
              <div class="text-slate-200">窗口始终置顶</div>
              <div class="text-[10.5px] text-slate-500">悬浮在其他窗口之上作为 HUD 面板</div>
            </div>
            <button
              type="button"
              class="w-10 h-5 rounded-full p-0.5 transition-colors cursor-pointer shrink-0"
              :class="settings.alwaysOnTop ? 'bg-amber-400/80' : 'bg-white/15'"
              @click="emit('toggle-always-on-top')"
            >
              <span
                class="block w-4 h-4 rounded-full bg-white shadow transition-transform"
                :class="settings.alwaysOnTop ? 'translate-x-5' : 'translate-x-0'"
              />
            </button>
          </div>

          <!-- Unfocused Opacity Slider -->
          <div class="space-y-1.5">
            <div class="flex items-center justify-between">
              <span class="text-slate-200">失焦时面板透明度</span>
              <span class="font-mono text-[11px] text-indigo-300">{{ opacityPercent }}%</span>
            </div>
            <input
              type="range"
              min="30"
              max="100"
              step="5"
              :value="opacityPercent"
              class="w-full accent-indigo-400 cursor-pointer"
              @input="handleOpacityInput"
            />
            <div class="flex items-center justify-between text-[10px] text-slate-500">
              <span>30%（极低干扰）</span>
              <span>悬停自动恢复 100%</span>
            </div>
          </div>
        </section>

        <!-- Storage, Backup Export/Import & Cross-Device Sync Directory -->
        <section class="rounded-xl bg-white/[0.03] border border-white/[0.07] p-3 space-y-2.5">
          <div class="flex items-center gap-1.5 text-slate-200 font-semibold">
            <FolderOpen class="w-3.5 h-3.5 text-emerald-300" />
            <span>数据备份导入与云盘同步</span>
          </div>
          <p class="text-[10.5px] text-slate-400 leading-relaxed">
            换电脑可直接导出/导入 JSON 备份（无需云盘）；也可将存储目录指向 OneDrive / 坚果云 / iCloud 实现自动同步。
          </p>

          <div
            class="px-2.5 py-2 rounded-lg bg-black/35 border border-white/[0.08] font-mono text-[10.5px] text-slate-300 break-all select-text"
          >
            {{ displayFilePath }}
          </div>

          <!-- Manual JSON Export & Import Buttons -->
          <div class="grid grid-cols-2 gap-1.5">
            <button
              type="button"
              :disabled="busyBackup"
              class="px-2.5 py-1.5 rounded-lg bg-emerald-500/15 hover:bg-emerald-500/25 border border-emerald-400/35 text-emerald-200 text-[11px] font-medium flex items-center justify-center gap-1.5 transition-colors cursor-pointer disabled:opacity-45"
              @click="emit('request-export-json')"
            >
              <Download class="w-3.5 h-3.5" />
              <span>导出 JSON 备份</span>
            </button>

            <button
              type="button"
              :disabled="busyBackup || !isTauriRuntime()"
              class="px-2.5 py-1.5 rounded-lg bg-amber-400/15 hover:bg-amber-400/25 border border-amber-300/35 text-amber-200 text-[11px] font-medium flex items-center justify-center gap-1.5 transition-colors cursor-pointer disabled:opacity-45"
              @click="handlePickImportFile"
            >
              <Upload class="w-3.5 h-3.5" />
              <span>导入 JSON 数据</span>
            </button>
          </div>

          <!-- Import Validation Error -->
          <div
            v-if="importError"
            class="px-2.5 py-1.5 rounded-lg bg-rose-500/15 border border-rose-400/35 text-[10.5px] text-rose-200 flex items-start gap-1.5"
          >
            <AlertTriangle class="w-3.5 h-3.5 shrink-0 mt-0.5" />
            <span>{{ importError }}</span>
          </div>

          <!-- Import Preview & Replace/Merge Choice -->
          <div
            v-if="pendingImportPreview"
            class="p-2.5 rounded-lg bg-indigo-500/12 border border-indigo-400/40 space-y-2"
          >
            <div class="text-[11px] text-indigo-100 font-medium">
              准备导入备份文件：
            </div>
            <div class="text-[10px] font-mono text-indigo-200/80 break-all">
              {{ pendingImportPreview.filePath }}
            </div>
            <div class="flex flex-wrap gap-1.5 text-[10px] text-slate-200">
              <span class="px-1.5 py-0.5 rounded bg-black/35">
                {{ pendingImportPreview.data.projects.length }} 个项目
              </span>
              <span class="px-1.5 py-0.5 rounded bg-black/35">
                {{ pendingImportPreview.data.tasks.length }} 条任务
              </span>
              <span class="px-1.5 py-0.5 rounded bg-black/35">
                {{ pendingImportPreview.data.statuses.length }} 个状态
              </span>
              <span class="px-1.5 py-0.5 rounded bg-black/35">
                {{ pendingImportPreview.data.archives.length }} 天归档
              </span>
            </div>
            <div class="flex items-center gap-1.5 flex-wrap pt-0.5">
              <button
                type="button"
                class="px-2.5 py-1 rounded-md bg-amber-500/30 hover:bg-amber-500/45 border border-amber-300/50 text-[11px] text-amber-100 font-medium cursor-pointer"
                @click="confirmImport('replace')"
              >
                覆盖导入（完整恢复）
              </button>
              <button
                type="button"
                class="px-2.5 py-1 rounded-md bg-emerald-500/30 hover:bg-emerald-500/45 border border-emerald-400/50 text-[11px] text-emerald-100 font-medium cursor-pointer"
                @click="confirmImport('merge')"
              >
                合并导入（保留现有）
              </button>
              <button
                type="button"
                class="px-2 py-1 rounded-md bg-white/10 hover:bg-white/20 text-[11px] text-slate-300 cursor-pointer"
                @click="pendingImportPreview = null"
              >
                取消
              </button>
            </div>
          </div>

          <!-- Existing Data Conflict Choice -->
          <div
            v-if="pendingDirConflict"
            class="p-2.5 rounded-lg bg-amber-500/12 border border-amber-400/35 space-y-2"
          >
            <div class="text-[11px] text-amber-200 font-medium">
              目标目录已存在 {{ DATA_FILENAME }}，请选择同步方式：
            </div>
            <div class="text-[10px] font-mono text-amber-100/75 break-all">
              {{ pendingDirConflict }}
            </div>
            <div class="flex items-center gap-1.5 flex-wrap">
              <button
                type="button"
                class="px-2.5 py-1 rounded-md bg-emerald-500/30 hover:bg-emerald-500/45 border border-emerald-400/45 text-[11px] text-emerald-100 font-medium cursor-pointer"
                @click="resolveConflict('load_existing')"
              >
                加载该目录已有数据
              </button>
              <button
                type="button"
                class="px-2.5 py-1 rounded-md bg-amber-500/25 hover:bg-amber-500/40 border border-amber-400/40 text-[11px] text-amber-100 cursor-pointer"
                @click="resolveConflict('migrate')"
              >
                用当前数据覆盖
              </button>
              <button
                type="button"
                class="px-2.5 py-1 rounded-md bg-white/10 hover:bg-white/20 text-[11px] text-slate-300 cursor-pointer"
                @click="pendingDirConflict = null"
              >
                取消
              </button>
            </div>
          </div>

          <div class="flex items-center gap-2">
            <button
              type="button"
              :disabled="pickingDir || !isTauriRuntime()"
              class="flex-1 px-2.5 py-1.5 rounded-lg bg-indigo-500/25 hover:bg-indigo-500/35 border border-indigo-400/40 text-indigo-100 text-[11px] font-medium flex items-center justify-center gap-1.5 transition-colors cursor-pointer disabled:opacity-45"
              @click="handleChooseCustomDir"
            >
              <FolderOpen class="w-3.5 h-3.5" />
              <span>{{ pickingDir ? '正在打开目录…' : '选择同步文件夹' }}</span>
            </button>

            <button
              v-if="settings.customDataDir"
              type="button"
              class="px-2.5 py-1.5 rounded-lg bg-white/[0.05] hover:bg-white/[0.1] border border-white/10 text-slate-300 text-[11px] flex items-center gap-1 transition-colors cursor-pointer"
              title="恢复默认 appDataDir 存储位置"
              @click="emit('confirm-switch-dir', { dirPath: null, mode: 'migrate' })"
            >
              <RotateCcw class="w-3 h-3" />
              <span>恢复默认</span>
            </button>
          </div>
        </section>

        <!-- AI Agent Integration (Party HUD, Hooks & MCP) -->
        <section class="rounded-xl bg-white/[0.03] border border-sky-400/20 p-3 space-y-2.5">
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-1.5 text-slate-200 font-semibold">
              <Bot class="w-3.5 h-3.5 text-sky-300" />
              <span>AI 军团实况 & MCP 接入</span>
            </div>
            <span
              class="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-emerald-500/15 border border-emerald-400/30 text-[9.5px] text-emerald-300"
            >
              <span class="w-1.5 h-1.5 rounded-full bg-emerald-400 text-emerald-400 ai-pulse-dot" />
              实时热同步
            </span>
          </div>

          <p class="text-[10.5px] text-slate-400 leading-relaxed">
            单文件内置原生 MCP 与生命周期 Hook，支持 Codex / Claude Code / Antigravity 多会话并发显示在面板顶部，干完高亮提醒并等你手动关闭。
          </p>

          <!-- Alert Toggles (Sound + OS Toast Notification) -->
          <div class="rounded-lg bg-black/25 border border-white/[0.06] p-2 space-y-2">
            <div class="flex items-center justify-between gap-2">
              <div class="flex items-center gap-1.5 text-[11px] text-slate-200">
                <Volume2 class="w-3.5 h-3.5 text-amber-300" />
                <span>完成 / 待确认轻提示音</span>
              </div>
              <button
                type="button"
                class="w-9 h-4.5 rounded-full p-0.5 transition-colors cursor-pointer shrink-0"
                :class="settings.agentSoundEnabled ? 'bg-amber-400/80' : 'bg-white/15'"
                @click="emit('toggle-agent-sound')"
              >
                <span
                  class="block w-3.5 h-3.5 rounded-full bg-white shadow transition-transform"
                  :class="settings.agentSoundEnabled ? 'translate-x-4.5' : 'translate-x-0'"
                />
              </button>
            </div>

            <div class="flex items-center justify-between gap-2">
              <div class="flex items-center gap-1.5 text-[11px] text-slate-200">
                <Bell class="w-3.5 h-3.5 text-sky-300" />
                <span>系统右下角通知弹窗</span>
              </div>
              <div class="flex items-center gap-1.5 shrink-0">
                <button
                  type="button"
                  class="px-1.5 py-0.5 rounded bg-white/[0.06] hover:bg-white/[0.12] text-[10px] text-slate-300 cursor-pointer"
                  title="立即试听提示音并测试系统弹窗"
                  @click="emit('test-agent-alert')"
                >
                  测试
                </button>
                <button
                  type="button"
                  class="w-9 h-4.5 rounded-full p-0.5 transition-colors cursor-pointer"
                  :class="settings.agentNotificationEnabled ? 'bg-sky-400/80' : 'bg-white/15'"
                  @click="emit('toggle-agent-notification')"
                >
                  <span
                    class="block w-3.5 h-3.5 rounded-full bg-white shadow transition-transform"
                    :class="settings.agentNotificationEnabled ? 'translate-x-4.5' : 'translate-x-0'"
                  />
                </button>
              </div>
            </div>
          </div>

          <div
            class="px-2.5 py-1.5 rounded-lg bg-black/35 border border-white/[0.08] font-mono text-[10px] text-sky-200/90 break-all select-text"
          >
            "{{ agentBridgePaths.exePath }}" --mcp
          </div>

          <div class="grid grid-cols-2 gap-1.5">
            <button
              type="button"
              class="px-2 py-1.5 rounded-lg border text-[10.5px] font-medium flex items-center justify-center gap-1 transition-colors cursor-pointer"
              :class="
                copiedConfigKind === 'codex'
                  ? 'bg-emerald-500/25 border-emerald-400/50 text-emerald-200'
                  : 'bg-emerald-500/15 hover:bg-emerald-500/25 border-emerald-400/35 text-emerald-200'
              "
              @click="copyAgentConfig('codex')"
            >
              <Check v-if="copiedConfigKind === 'codex'" class="w-3 h-3" />
              <Copy v-else class="w-3 h-3" />
              <span>Codex TOML</span>
            </button>

            <button
              type="button"
              class="px-2 py-1.5 rounded-lg border text-[10.5px] font-medium flex items-center justify-center gap-1 transition-colors cursor-pointer"
              :class="
                copiedConfigKind === 'claude_hooks'
                  ? 'bg-emerald-500/25 border-emerald-400/50 text-emerald-200'
                  : 'bg-orange-500/15 hover:bg-orange-500/25 border-orange-400/35 text-orange-200'
              "
              @click="copyAgentConfig('claude_hooks')"
            >
              <Check v-if="copiedConfigKind === 'claude_hooks'" class="w-3 h-3" />
              <Copy v-else class="w-3 h-3" />
              <span>Claude Hooks</span>
            </button>

            <button
              type="button"
              class="px-2 py-1.5 rounded-lg border text-[10.5px] font-medium flex items-center justify-center gap-1 transition-colors cursor-pointer"
              :class="
                copiedConfigKind === 'json'
                  ? 'bg-emerald-500/25 border-emerald-400/50 text-emerald-200'
                  : 'bg-sky-500/15 hover:bg-sky-500/25 border-sky-400/35 text-sky-200'
              "
              @click="copyAgentConfig('json')"
            >
              <Check v-if="copiedConfigKind === 'json'" class="w-3 h-3" />
              <Copy v-else class="w-3 h-3" />
              <span>通用 MCP JSON</span>
            </button>

            <button
              type="button"
              class="px-2 py-1.5 rounded-lg border text-[10.5px] font-medium flex items-center justify-center gap-1 transition-colors cursor-pointer"
              :class="
                copiedConfigKind === 'agy_hooks'
                  ? 'bg-emerald-500/25 border-emerald-400/50 text-emerald-200'
                  : 'bg-violet-500/15 hover:bg-violet-500/25 border-violet-400/35 text-violet-200'
              "
              @click="copyAgentConfig('agy_hooks')"
            >
              <Check v-if="copiedConfigKind === 'agy_hooks'" class="w-3 h-3" />
              <Copy v-else class="w-3 h-3" />
              <span>AGY Hooks</span>
            </button>

            <button
              type="button"
              class="px-2 py-1.5 rounded-lg border text-[10.5px] font-medium flex items-center justify-center gap-1 transition-colors cursor-pointer col-span-2"
              :class="
                copiedConfigKind === 'rules'
                  ? 'bg-emerald-500/25 border-emerald-400/50 text-emerald-200'
                  : 'bg-indigo-500/15 hover:bg-indigo-500/25 border-indigo-400/35 text-indigo-200'
              "
              @click="copyAgentConfig('rules')"
            >
              <Check v-if="copiedConfigKind === 'rules'" class="w-3 h-3" />
              <Copy v-else class="w-3 h-3" />
              <span>全局汇报规则</span>
            </button>
          </div>
        </section>

        <!-- Quit App -->
        <div class="pt-1 flex items-center justify-between text-[10.5px] text-slate-500">
          <span>QuestNote v0.1.0 · Tauri 2.0</span>
          <button
            type="button"
            class="px-2.5 py-1 rounded-md text-rose-300/90 hover:text-rose-200 hover:bg-rose-500/15 flex items-center gap-1 transition-colors cursor-pointer"
            @click="emit('quit-app')"
          >
            <LogOut class="w-3 h-3" />
            <span>彻底退出应用</span>
          </button>
        </div>
      </div>
    </div>
  </Transition>
</template>
