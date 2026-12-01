<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { ChevronDown, CornerDownLeft, Plus, Tag } from 'lucide-vue-next';
import {
  getStatusBadgeStyle,
  type Project,
  type StatusTagDefinition,
  type TaskStatusTag,
} from '../types/quest';
import { parseQuickInput, searchProjects } from '../utils/fuzzy';
import type { PopoverAnchorRect } from './StatusPickerPopover.vue';

const props = defineProps<{
  projects: Project[];
  defaultProject: Project | null;
  statuses: StatusTagDefinition[];
  selectedTag: TaskStatusTag;
}>();

const emit = defineEmits<{
  (
    e: 'submit',
    payload: { title: string; note: string; projectId: string | null; tag: TaskStatusTag }
  ): void;
  (e: 'select-default-project', projectId: string): void;
  (e: 'open-status-picker', anchor: PopoverAnchorRect): void;
  (e: 'reset-tag'): void;
}>();

const textareaRef = ref<HTMLTextAreaElement | null>(null);
const rawText = ref('');
const activeDropdownIdx = ref(0);
const dropdownDismissed = ref(false);
const showDefaultPicker = ref(false);

const MAX_TEXTAREA_HEIGHT = 112;

const activeStatus = computed<StatusTagDefinition | null>(() => {
  if (!props.selectedTag || props.selectedTag === 'none') return null;
  return props.statuses.find((s) => s.id === props.selectedTag) ?? null;
});

const parsed = computed(() => parseQuickInput(rawText.value, props.projects));

const mentionCandidates = computed(() => {
  if (!parsed.value.isMentioning || dropdownDismissed.value) return [];
  return searchProjects(props.projects, parsed.value.mentionQuery).map((m) => m.project);
});

const showMentionDropdown = computed(
  () => parsed.value.isMentioning && !dropdownDismissed.value && props.projects.length > 0
);

const effectiveTargetProject = computed<Project | null>(() => {
  if (rawText.value.trimStart().startsWith('@') && parsed.value.matchedProject) {
    return parsed.value.matchedProject;
  }
  return props.defaultProject ?? props.projects[0] ?? null;
});

function resizeTextarea() {
  const el = textareaRef.value;
  if (!el) return;
  el.style.height = 'auto';
  const nextHeight = Math.min(el.scrollHeight, MAX_TEXTAREA_HEIGHT);
  el.style.height = `${Math.max(20, nextHeight)}px`;
}

watch(rawText, () => {
  dropdownDismissed.value = false;
  activeDropdownIdx.value = 0;
  void nextTick(resizeTextarea);
});

watch(mentionCandidates, (list) => {
  if (activeDropdownIdx.value >= list.length) {
    activeDropdownIdx.value = 0;
  }
});

function openTagPicker(event: MouseEvent) {
  const el = event.currentTarget as HTMLElement | null;
  if (!el) return;
  const r = el.getBoundingClientRect();
  emit('open-status-picker', {
    left: r.left,
    right: r.right,
    top: r.top,
    bottom: r.bottom,
  });
}

function applyMentionCandidate(project: Project) {
  rawText.value = `@${project.name} `;
  dropdownDismissed.value = true;
  void nextTick(() => {
    resizeTextarea();
    textareaRef.value?.focus();
  });
}

function handleKeydown(event: KeyboardEvent) {
  if (event.isComposing) return;

  if (showMentionDropdown.value && mentionCandidates.value.length > 0) {
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      activeDropdownIdx.value =
        (activeDropdownIdx.value + 1) % mentionCandidates.value.length;
      return;
    }
    if (event.key === 'ArrowUp') {
      event.preventDefault();
      activeDropdownIdx.value =
        (activeDropdownIdx.value - 1 + mentionCandidates.value.length) %
        mentionCandidates.value.length;
      return;
    }
    if (event.key === 'Tab' || (event.key === 'Enter' && !event.shiftKey)) {
      event.preventDefault();
      const target = mentionCandidates.value[activeDropdownIdx.value];
      if (target) applyMentionCandidate(target);
      return;
    }
    if (event.key === 'Escape') {
      event.preventDefault();
      dropdownDismissed.value = true;
      return;
    }
  }

  // Enter submits; Shift+Enter inserts a newline for multiline notes/caveats
  if (event.key === 'Enter' && !event.shiftKey) {
    event.preventDefault();
    submitTask();
  } else if (event.key === 'Escape') {
    rawText.value = '';
    showDefaultPicker.value = false;
  }
}

function submitTask() {
  const info = parsed.value;
  if (info.isMentioning) {
    const first = mentionCandidates.value[activeDropdownIdx.value];
    if (first) applyMentionCandidate(first);
    return;
  }
  const cleanTitle = info.cleanTitle.trim();
  if (!cleanTitle) return;

  const targetProjectId = info.matchedProject?.id ?? props.defaultProject?.id ?? null;
  emit('submit', {
    title: cleanTitle,
    note: info.cleanNote,
    projectId: targetProjectId,
    tag: activeStatus.value ? activeStatus.value.id : 'none',
  });

  rawText.value = '';
  emit('reset-tag');
  dropdownDismissed.value = false;
  showDefaultPicker.value = false;
  void nextTick(resizeTextarea);
}

function focusInput() {
  void nextTick(() => {
    resizeTextarea();
    textareaRef.value?.focus();
  });
}

defineExpose({ focusInput });
</script>

<template>
  <div class="relative px-3 py-2.5 border-b border-white/[0.07] shrink-0">
    <!-- Auto-Growing Multiline Input Container -->
    <div class="relative">
      <div
        class="flex items-start gap-1.5 px-2.5 py-1.5 rounded-lg bg-black/30 border border-white/10 focus-within:border-indigo-400/55 focus-within:bg-black/40 transition-colors"
      >
        <Plus class="w-3.5 h-3.5 text-amber-300/85 shrink-0 mt-[3px]" />
        <textarea
          ref="textareaRef"
          v-model="rawText"
          rows="1"
          placeholder="新任务… @项目名 归类，Shift+Enter 换行写注意事项"
          class="flex-1 min-w-0 bg-transparent text-xs leading-[1.5] text-slate-100 placeholder:text-slate-500 outline-none select-text resize-none overflow-y-auto quest-scroll max-h-[112px] py-[1px]"
          @keydown="handleKeydown"
          @input="resizeTextarea"
          @focus="showDefaultPicker = false"
        />

        <!-- Direct Popover Status Tag Picker Button -->
        <button
          type="button"
          :title="activeStatus ? `状态：${activeStatus.label}（点击选择）` : '选择任务状态'"
          class="h-6 px-1.5 rounded-md border text-[10px] font-medium flex items-center gap-1 shrink-0 transition-colors cursor-pointer"
          :class="
            activeStatus
              ? 'hover:brightness-110'
              : 'text-slate-400/80 border-white/10 bg-white/[0.03] hover:bg-white/[0.08] hover:text-slate-200'
          "
          :style="activeStatus ? getStatusBadgeStyle(activeStatus.color) : undefined"
          @click.stop="openTagPicker"
        >
          <template v-if="!activeStatus">
            <Tag class="w-3 h-3 opacity-80" />
            <ChevronDown class="w-2.5 h-2.5 opacity-60" />
          </template>
          <template v-else>
            <span
              class="w-1.5 h-1.5 rounded-full shrink-0"
              :class="activeStatus.pulse ? 'ai-pulse-dot' : ''"
              :style="{ backgroundColor: activeStatus.color, color: activeStatus.color }"
            />
            <span class="max-w-[54px] truncate">{{ activeStatus.label }}</span>
            <ChevronDown class="w-2.5 h-2.5 opacity-75 shrink-0" />
          </template>
        </button>

        <!-- Submit Enter Button -->
        <button
          v-if="parsed.cleanTitle.length > 0"
          type="button"
          title="回车添加任务（Shift+Enter 换行）"
          class="w-6 h-6 rounded-md bg-indigo-500/30 hover:bg-indigo-500/45 border border-indigo-400/35 text-indigo-200 flex items-center justify-center shrink-0 transition-colors cursor-pointer"
          @click="submitTask"
        >
          <CornerDownLeft class="w-3 h-3" />
        </button>
      </div>

      <!-- `@` Fuzzy Mention Dropdown (anchored cleanly below dynamic textarea height) -->
      <div
        v-if="showMentionDropdown"
        class="absolute left-0 right-0 top-full mt-1 z-40 rounded-lg bg-[#151822]/96 border border-indigo-400/35 shadow-2xl p-1 backdrop-blur-md"
      >
        <div
          class="px-2 py-1 flex items-center justify-between text-[10px] text-slate-400 border-b border-white/[0.06] mb-0.5"
        >
          <span>匹配项目（↑↓ 选择，Enter/Tab 确认）</span>
          <span class="text-indigo-300">@{{ parsed.mentionQuery }}</span>
        </div>
        <div v-if="mentionCandidates.length === 0" class="px-2.5 py-2 text-xs text-slate-500">
          未找到匹配项目，按空格后将归入默认项目
        </div>
        <button
          v-for="(proj, idx) in mentionCandidates"
          :key="proj.id"
          type="button"
          class="w-full px-2.5 py-1.5 rounded-md text-left text-xs flex items-center gap-2 transition-colors cursor-pointer"
          :class="
            idx === activeDropdownIdx
              ? 'bg-indigo-500/25 text-white'
              : 'text-slate-300 hover:bg-white/[0.07]'
          "
          @mousedown.prevent="applyMentionCandidate(proj)"
        >
          <span
            class="w-2 h-2 rounded-full shrink-0"
            :style="{
              backgroundColor: proj.color,
              boxShadow: `0 0 6px ${proj.color}`,
            }"
          />
          <span class="truncate flex-1 font-medium">{{ proj.name }}</span>
          <span v-if="idx === activeDropdownIdx" class="text-[10px] text-indigo-300 shrink-0">
            Tab
          </span>
        </button>
      </div>
    </div>

    <!-- Target Project Indicator Strip -->
    <div class="mt-1.5 flex items-center justify-between gap-2 text-[10px] text-slate-400 px-0.5">
      <div class="relative flex items-center gap-1.5 min-w-0">
        <span class="text-slate-500 shrink-0">归入:</span>
        <button
          type="button"
          class="inline-flex items-center gap-1.5 px-1.5 py-0.5 rounded bg-white/[0.05] hover:bg-white/[0.1] border border-white/[0.07] text-slate-200 max-w-[140px] transition-colors cursor-pointer"
          :title="rawText.trimStart().startsWith('@') ? '@ 语法已匹配目标项目' : '点击切换默认归入项目'"
          @click="showDefaultPicker = !showDefaultPicker"
        >
          <span
            class="w-1.5 h-1.5 rounded-full shrink-0"
            :style="{
              backgroundColor: effectiveTargetProject?.color ?? '#6366F1',
              boxShadow: `0 0 6px ${effectiveTargetProject?.color ?? '#6366F1'}`,
            }"
          />
          <span class="truncate">{{ effectiveTargetProject?.name ?? '主线任务' }}</span>
        </button>

        <span
          v-if="parsed.cleanNote.length > 0"
          class="px-1.5 py-0.5 rounded bg-indigo-500/20 border border-indigo-400/30 text-[9.5px] text-indigo-200 shrink-0"
          title="首行将存为任务标题，其余行存为任务备注"
        >
          含备注
        </span>

        <!-- Compact Default Project Switcher Popover -->
        <div
          v-if="showDefaultPicker && projects.length > 0"
          class="absolute left-0 top-6 z-30 min-w-[160px] max-w-[230px] rounded-lg bg-[#161922]/95 border border-white/15 shadow-xl p-1 backdrop-blur-md"
        >
          <div class="px-2 py-1 text-[10px] text-slate-500 border-b border-white/[0.06] mb-1">
            选择默认归入项目
          </div>
          <button
            v-for="proj in projects"
            :key="proj.id"
            type="button"
            class="w-full px-2 py-1.5 rounded-md text-left text-xs flex items-center gap-2 hover:bg-white/[0.08] transition-colors cursor-pointer"
            :class="proj.id === defaultProject?.id ? 'bg-indigo-500/20 text-white' : 'text-slate-300'"
            @click="
              emit('select-default-project', proj.id);
              showDefaultPicker = false;
            "
          >
            <span
              class="w-2 h-2 rounded-full shrink-0"
              :style="{ backgroundColor: proj.color }"
            />
            <span class="truncate flex-1">{{ proj.name }}</span>
          </button>
        </div>
      </div>

      <span class="text-slate-500/90 shrink-0">Shift+Enter 换行</span>
    </div>
  </div>
</template>
