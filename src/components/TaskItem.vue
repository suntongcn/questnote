<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { Check, Clock, GripVertical, Tag } from 'lucide-vue-next';
import {
  getStatusBadgeStyle,
  type StatusTagDefinition,
  type Task,
} from '../types/quest';
import { diffLocalDays, formatShortCompletionStamp } from '../utils/date';
import { splitTitleAndNote } from '../utils/fuzzy';
import type { PopoverAnchorRect } from './StatusPickerPopover.vue';
import type { DragPosition } from '../composables/usePointerDrag';

const props = defineProps<{
  task: Task;
  projectColor: string;
  todayDate: string;
  isStriking: boolean;
  statuses: StatusTagDefinition[];
  isDraggingSelf: boolean;
  dropIndicator: DragPosition | null;
  forceEditTrigger: number;
}>();

const emit = defineEmits<{
  (e: 'toggle', taskId: string): void;
  (e: 'edit', taskId: string, title: string, note: string): void;
  (
    e: 'open-status-picker',
    payload: { taskId: string; currentTag: string; anchor: PopoverAnchorRect }
  ): void;
  (e: 'contextmenu', payload: { task: Task; x: number; y: number }): void;
  (
    e: 'task-pointerdown',
    payload: { event: PointerEvent; task: Task; color: string }
  ): void;
  (
    e: 'hover-time-enter',
    payload: { task: Task; anchor: PopoverAnchorRect }
  ): void;
  (e: 'hover-time-leave', taskId: string): void;
}>();

const isEditing = ref(false);
const editText = ref('');
const editTextareaRef = ref<HTMLTextAreaElement | null>(null);
const noteExpanded = ref(false);

const activeStatus = computed<StatusTagDefinition | null>(() => {
  if (!props.task.tag || props.task.tag === 'none') return null;
  return props.statuses.find((s) => s.id === props.task.tag) ?? null;
});

const overdueDays = computed(() => {
  if (props.task.done) return 0;
  const diff = diffLocalDays(props.task.createdAt, props.todayDate);
  return diff > 0 ? diff : 0;
});

const completedStamp = computed(() => {
  if (!props.task.done || !props.task.completedAt) return '';
  return formatShortCompletionStamp(props.task.completedAt, props.todayDate);
});

const hasLongNote = computed(() => {
  const n = props.task.note || '';
  if (!n) return false;
  return n.split('\n').length > 3 || n.length > 95;
});

const isVisuallyChecked = computed(() => props.task.done || props.isStriking);

function resizeEditTextarea() {
  const el = editTextareaRef.value;
  if (!el) return;
  el.style.height = 'auto';
  el.style.height = `${Math.min(Math.max(el.scrollHeight, 26), 160)}px`;
}

function startEdit() {
  if (props.isStriking) return;
  emit('hover-time-leave', props.task.id);
  editText.value = props.task.note
    ? `${props.task.title}\n${props.task.note}`
    : props.task.title;
  isEditing.value = true;
  void nextTick(() => {
    resizeEditTextarea();
    editTextareaRef.value?.focus();
    const len = editText.value.length;
    editTextareaRef.value?.setSelectionRange(len, len);
  });
}

watch(
  () => props.forceEditTrigger,
  (val) => {
    if (val > 0) startEdit();
  }
);

function handleEditKeydown(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === 'Enter' && !event.shiftKey) {
    event.preventDefault();
    commitEdit();
  } else if (event.key === 'Escape') {
    event.preventDefault();
    cancelEdit();
  }
}

function commitEdit() {
  if (!isEditing.value) return;
  const { title, note } = splitTitleAndNote(editText.value);
  isEditing.value = false;
  if (title && (title !== props.task.title || note !== (props.task.note || ''))) {
    emit('edit', props.task.id, title, note);
  }
}

function cancelEdit() {
  isEditing.value = false;
}

function openStatusPicker(event: MouseEvent) {
  emit('hover-time-leave', props.task.id);
  const el = event.currentTarget as HTMLElement | null;
  if (!el) return;
  const r = el.getBoundingClientRect();
  emit('open-status-picker', {
    taskId: props.task.id,
    currentTag: props.task.tag,
    anchor: { left: r.left, right: r.right, top: r.top, bottom: r.bottom },
  });
}

function handleContextMenu(event: MouseEvent) {
  event.preventDefault();
  emit('hover-time-leave', props.task.id);
  emit('contextmenu', {
    task: props.task,
    x: event.clientX,
    y: event.clientY,
  });
}

function handlePointerDown(event: PointerEvent) {
  if (props.task.done || props.isStriking || isEditing.value) return;
  const target = event.target as HTMLElement | null;
  if (target?.closest('button, input, textarea')) return;
  emit('hover-time-leave', props.task.id);
  emit('task-pointerdown', {
    event,
    task: props.task,
    color: props.projectColor,
  });
}

function handleMouseEnter(event: MouseEvent) {
  if (isEditing.value) return;
  const el = event.currentTarget as HTMLElement | null;
  if (!el) return;
  const r = el.getBoundingClientRect();
  emit('hover-time-enter', {
    task: props.task,
    anchor: { left: r.left, right: r.right, top: r.top, bottom: r.bottom },
  });
}

function handleMouseLeave() {
  emit('hover-time-leave', props.task.id);
}
</script>

<template>
  <div
    :data-qn-pending-task="!task.done ? task.id : undefined"
    class="group relative flex items-start gap-2 px-1.5 py-1.5 rounded-lg transition-all"
    :class="[
      task.done
        ? 'hover:bg-white/[0.03]'
        : 'hover:bg-white/[0.05] cursor-grab active:cursor-grabbing',
      isDraggingSelf ? 'opacity-30 scale-[0.99]' : '',
    ]"
    @pointerdown="handlePointerDown"
    @contextmenu="handleContextMenu"
    @mouseenter="handleMouseEnter"
    @mouseleave="handleMouseLeave"
  >
    <!-- Glowing Insertion Line (Top) -->
    <div
      v-if="dropIndicator === 'before'"
      class="pointer-events-none absolute left-1.5 right-1.5 -top-[2px] h-[2px] rounded-full bg-amber-300 shadow-[0_0_8px_rgba(252,211,77,0.9)] z-20"
    >
      <span
        class="absolute -left-1 -top-[3px] w-2 h-2 rotate-45 rounded-[1px] bg-amber-300"
      />
    </div>

    <!-- Glowing Insertion Line (Bottom) -->
    <div
      v-if="dropIndicator === 'after'"
      class="pointer-events-none absolute left-1.5 right-1.5 -bottom-[2px] h-[2px] rounded-full bg-amber-300 shadow-[0_0_8px_rgba(252,211,77,0.9)] z-20"
    >
      <span
        class="absolute -left-1 -top-[3px] w-2 h-2 rotate-45 rounded-[1px] bg-amber-300"
      />
    </div>

    <!-- Subtle Hover Grip Hint for Pending Tasks -->
    <span
      v-if="!task.done"
      class="mt-[4px] -mr-1 w-3 flex items-center justify-center text-slate-600 opacity-0 group-hover:opacity-100 transition-opacity shrink-0"
    >
      <GripVertical class="w-3 h-3" />
    </span>

    <!-- RPG Diamond Quest Checkbox -->
    <button
      type="button"
      class="mt-[3px] w-4 h-4 flex items-center justify-center shrink-0 cursor-pointer focus:outline-none"
      :title="task.done ? '取消完成' : '完成任务'"
      @click.stop="emit('toggle', task.id)"
    >
      <span
        class="quest-diamond-box flex items-center justify-center border"
        :class="
          isVisuallyChecked
            ? 'is-checked bg-amber-400 border-amber-300'
            : 'bg-transparent border-slate-400/60 group-hover:border-amber-300/80'
        "
        :style="!isVisuallyChecked ? { borderColor: `${projectColor}99` } : undefined"
      >
        <Check
          v-if="isVisuallyChecked"
          class="w-2.5 h-2.5 text-slate-950 -rotate-45 stroke-[3]"
        />
      </span>
    </button>

    <!-- Task Content -->
    <div class="flex-1 min-w-0">
      <div v-if="isEditing" class="pr-0.5 space-y-1">
        <textarea
          ref="editTextareaRef"
          v-model="editText"
          rows="2"
          placeholder="首行为任务标题，Shift+Enter 换行写备注/注意事项"
          class="w-full px-2 py-1 rounded-md bg-black/55 border border-indigo-400/65 text-xs leading-[1.45] text-white outline-none select-text resize-none overflow-y-auto quest-scroll max-h-[160px]"
          @keydown="handleEditKeydown"
          @input="resizeEditTextarea"
          @blur="commitEdit"
        />
        <div class="text-[9.5px] text-slate-500 flex items-center justify-between px-0.5">
          <span>Enter 保存 · Shift+Enter 换行备注</span>
          <span>Esc 取消</span>
        </div>
      </div>

      <div v-else>
        <div class="flex items-start justify-between gap-1.5">
          <div
            class="text-[12.5px] leading-[1.45] break-words flex-1 min-w-0"
            :class="task.done ? 'text-slate-400/60' : 'text-slate-100'"
            @dblclick.stop="startEdit"
          >
            <span
              class="quest-title-wrap"
              :class="{
                'is-striking': isStriking,
                'is-done': task.done,
              }"
            >
              {{ task.title }}
            </span>
          </div>

          <!-- Right side micro-badges / completion stamp -->
          <div class="flex items-center gap-1 shrink-0 pt-[1px]">
            <!-- Completed Task Timestamp -->
            <span
              v-if="task.done && completedStamp"
              class="font-mono text-[10px] text-slate-500/85 tabular-nums px-1"
            >
              {{ completedStamp }}
            </span>

            <!-- Overdue Days Badge -->
            <span
              v-if="overdueDays > 0"
              class="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded text-[9.5px] font-medium text-amber-300/80 bg-amber-500/10 border border-amber-400/20"
            >
              <Clock class="w-2.5 h-2.5" />
              <span>已延期 {{ overdueDays }} 天</span>
            </span>

            <!-- Direct Status Popover Trigger Pill -->
            <button
              v-if="!task.done && activeStatus"
              type="button"
              class="inline-flex items-center gap-1 px-1.5 py-0.5 rounded border text-[10px] font-medium hover:brightness-115 transition-all cursor-pointer"
              :style="getStatusBadgeStyle(activeStatus.color)"
              :title="`状态：${activeStatus.label}（点击直接选择切换）`"
              @click.stop="openStatusPicker"
            >
              <span
                class="w-1.5 h-1.5 rounded-full shrink-0"
                :class="activeStatus.pulse ? 'ai-pulse-dot' : ''"
                :style="{ backgroundColor: activeStatus.color, color: activeStatus.color }"
              />
              <span class="max-w-[68px] truncate">{{ activeStatus.label }}</span>
            </button>

            <button
              v-else-if="!task.done"
              type="button"
              class="opacity-0 group-hover:opacity-100 focus:opacity-100 w-5 h-5 rounded flex items-center justify-center text-slate-500 hover:text-sky-300 hover:bg-white/[0.08] transition-all cursor-pointer"
              title="选择任务状态"
              @click.stop="openStatusPicker"
            >
              <Tag class="w-3 h-3" />
            </button>
          </div>
        </div>

        <!-- Multiline Notes / Caveats Block -->
        <div
          v-if="task.note"
          class="mt-1 pl-2 border-l-2 border-white/[0.12] text-[11px] leading-[1.45] whitespace-pre-wrap break-words"
          :class="task.done ? 'text-slate-500/65' : 'text-slate-400/95'"
          @dblclick.stop="startEdit"
        >
          <div :class="hasLongNote && !noteExpanded ? 'line-clamp-3' : ''">
            {{ task.note }}
          </div>
          <button
            v-if="hasLongNote"
            type="button"
            class="mt-0.5 text-[10px] text-indigo-300/85 hover:text-indigo-200 cursor-pointer"
            @click.stop="noteExpanded = !noteExpanded"
          >
            {{ noteExpanded ? '收起备注' : '展开全部备注' }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
