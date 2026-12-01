<script setup lang="ts">
import { computed, nextTick, ref } from 'vue';
import {
  Check,
  ChevronDown,
  GripVertical,
  Pencil,
  Target,
  Trash2,
  X,
} from 'lucide-vue-next';
import {
  PROJECT_COLORS,
  type Project,
  type StatusTagDefinition,
  type Task,
} from '../types/quest';
import TaskItem from './TaskItem.vue';
import type { PopoverAnchorRect } from './StatusPickerPopover.vue';
import type { DragPosition, TaskDropTarget } from '../composables/usePointerDrag';

const props = defineProps<{
  project: Project;
  pendingTasks: Task[];
  doneTasks: Task[];
  statuses: StatusTagDefinition[];
  isDefault: boolean;
  todayDate: string;
  strikingTaskIds: Record<string, boolean>;
  isDraggingProjectSelf: boolean;
  projectDropIndicator: DragPosition | null;
  draggingTaskId: string | null;
  taskDropTarget: TaskDropTarget | null;
  justDragged: boolean;
  editTriggerMap: Record<string, number>;
}>();

const emit = defineEmits<{
  (e: 'toggle-collapse', projectId: string): void;
  (e: 'toggle-done-collapse', projectId: string): void;
  (e: 'set-default', projectId: string): void;
  (e: 'update-project', payload: { projectId: string; name: string; color: string }): void;
  (e: 'delete-project', projectId: string): void;
  (e: 'toggle-task', taskId: string): void;
  (e: 'edit-task', taskId: string, title: string, note: string): void;
  (
    e: 'open-task-status-picker',
    payload: { taskId: string; currentTag: string; anchor: PopoverAnchorRect }
  ): void;
  (e: 'task-contextmenu', payload: { task: Task; x: number; y: number }): void;
  (e: 'project-pointerdown', payload: { event: PointerEvent; project: Project }): void;
  (
    e: 'task-pointerdown',
    payload: { event: PointerEvent; task: Task; color: string }
  ): void;
  (e: 'hover-time-enter', payload: { task: Task; anchor: PopoverAnchorRect }): void;
  (e: 'hover-time-leave', taskId: string): void;
}>();

const isEditingProject = ref(false);
const editName = ref('');
const editColor = ref('');
const editNameRef = ref<HTMLInputElement | null>(null);
const confirmingDelete = ref(false);

const totalCount = computed(() => props.pendingTasks.length + props.doneTasks.length);
const doneCount = computed(() => props.doneTasks.length);
const progressPct = computed(() => {
  if (totalCount.value === 0) return 0;
  return Math.round((doneCount.value / totalCount.value) * 100);
});

const isEmptyProjectDropTarget = computed(
  () =>
    props.taskDropTarget !== null &&
    props.taskDropTarget.projectId === props.project.id &&
    props.taskDropTarget.taskId === null
);

function getTaskDropIndicator(taskId: string): DragPosition | null {
  if (
    props.taskDropTarget &&
    props.taskDropTarget.projectId === props.project.id &&
    props.taskDropTarget.taskId === taskId
  ) {
    return props.taskDropTarget.position;
  }
  return null;
}

function handleHeaderPointerDown(event: PointerEvent) {
  const target = event.target as HTMLElement | null;
  if (target?.closest('button, input')) return;
  emit('project-pointerdown', { event, project: props.project });
}

function handleHeaderClick() {
  if (props.justDragged) return;
  emit('toggle-collapse', props.project.id);
}

function openProjectEdit() {
  confirmingDelete.value = false;
  editName.value = props.project.name;
  editColor.value = props.project.color;
  isEditingProject.value = true;
  void nextTick(() => {
    editNameRef.value?.focus();
    editNameRef.value?.select();
  });
}

function saveProjectEdit() {
  const clean = editName.value.trim();
  if (!clean) return;
  emit('update-project', {
    projectId: props.project.id,
    name: clean,
    color: editColor.value || props.project.color,
  });
  isEditingProject.value = false;
}

function cancelProjectEdit() {
  isEditingProject.value = false;
}

function requestDelete() {
  isEditingProject.value = false;
  if (totalCount.value === 0) {
    emit('delete-project', props.project.id);
  } else {
    confirmingDelete.value = true;
  }
}
</script>

<template>
  <div class="relative" :data-qn-project="project.id">
    <!-- Project Drop Indicator (Before) -->
    <div
      v-if="projectDropIndicator === 'before'"
      class="pointer-events-none absolute left-1 right-1 -top-[6px] h-[2.5px] rounded-full bg-indigo-400 shadow-[0_0_10px_rgba(129,140,248,0.95)] z-20"
    >
      <span class="absolute -left-1 -top-[3px] w-2 h-2 rotate-45 bg-indigo-300" />
    </div>

    <!-- Project Drop Indicator (After) -->
    <div
      v-if="projectDropIndicator === 'after'"
      class="pointer-events-none absolute left-1 right-1 -bottom-[6px] h-[2.5px] rounded-full bg-indigo-400 shadow-[0_0_10px_rgba(129,140,248,0.95)] z-20"
    >
      <span class="absolute -left-1 -top-[3px] w-2 h-2 rotate-45 bg-indigo-300" />
    </div>

    <section
      class="relative rounded-xl bg-white/[0.03] border transition-all overflow-hidden"
      :class="[
        isDraggingProjectSelf ? 'opacity-35 scale-[0.985]' : '',
        isEmptyProjectDropTarget
          ? 'border-amber-300/80 shadow-[0_0_16px_rgba(245,182,66,0.28)] bg-amber-400/[0.05]'
          : isDefault
            ? 'border-white/[0.13]'
            : 'border-white/[0.07]',
      ]"
    >
      <!-- RPG Left Quest Accent Bar -->
      <div
        class="absolute left-0 top-0 bottom-0 w-[3px] opacity-90"
        :style="{ backgroundColor: project.color }"
      />

      <!-- Project Header (Entire bar draggable >6px, click to collapse) -->
      <div
        class="group pl-2.5 pr-2 py-2 flex items-center gap-1.5 cursor-grab active:cursor-grabbing hover:bg-white/[0.03] transition-colors"
        title="按住拖动排序 · 点击折叠/展开"
        @pointerdown="handleHeaderPointerDown"
        @click="handleHeaderClick"
      >
        <!-- Drag Handle Indicator -->
        <span class="p-0.5 -ml-0.5 text-slate-600 group-hover:text-slate-300 shrink-0">
          <GripVertical class="w-3.5 h-3.5" />
        </span>

        <!-- Glowing Color Dot -->
        <span
          class="w-2 h-2 rounded-full shrink-0"
          :style="{
            backgroundColor: project.color,
            boxShadow: `0 0 8px ${project.color}`,
          }"
        />

        <!-- Project Title -->
        <span class="text-xs font-semibold text-slate-100 truncate">
          {{ project.name }}
        </span>

        <!-- Progress Counter -->
        <span
          class="text-[10.5px] font-mono px-1.5 py-0.2 rounded bg-white/[0.05] text-slate-400 shrink-0"
        >
          {{ doneCount }}/{{ totalCount }}
        </span>

        <div class="flex-1" />

        <!-- Hover Action Icons -->
        <div
          class="flex items-center gap-0.5 opacity-0 group-hover:opacity-100 focus-within:opacity-100 transition-opacity shrink-0"
          :class="isDefault ? 'opacity-100' : ''"
          @click.stop
        >
          <button
            type="button"
            class="w-5 h-5 rounded flex items-center justify-center transition-colors cursor-pointer"
            :class="
              isDefault
                ? 'text-amber-300 bg-amber-400/15'
                : 'text-slate-500 hover:text-amber-300 hover:bg-white/[0.08]'
            "
            :title="isDefault ? '当前默认录入项目' : '设为默认录入项目'"
            @click="emit('set-default', project.id)"
          >
            <Target class="w-3 h-3" />
          </button>
          <button
            type="button"
            class="w-5 h-5 rounded flex items-center justify-center text-slate-500 hover:text-slate-100 hover:bg-white/[0.08] transition-colors cursor-pointer"
            title="重命名或更改色条"
            @click="openProjectEdit"
          >
            <Pencil class="w-3 h-3" />
          </button>
          <button
            type="button"
            class="w-5 h-5 rounded flex items-center justify-center text-slate-500 hover:text-rose-300 hover:bg-rose-500/15 transition-colors cursor-pointer"
            title="删除项目"
            @click="requestDelete"
          >
            <Trash2 class="w-3 h-3" />
          </button>
        </div>

        <!-- Collapse Arrow -->
        <ChevronDown
          class="w-3.5 h-3.5 text-slate-400 shrink-0 transition-transform duration-200"
          :class="project.collapsed ? '-rotate-90' : ''"
        />
      </div>

      <!-- Slim RPG Quest Progress Line -->
      <div v-if="totalCount > 0" class="h-[2px] w-full bg-white/[0.04] pl-[3px]">
        <div
          class="h-full transition-all duration-300"
          :style="{
            width: `${progressPct}%`,
            backgroundColor: project.color,
            opacity: 0.75,
          }"
        />
      </div>

      <!-- Inline Edit Panel (Rename + Theme Color Picker) -->
      <div
        v-if="isEditingProject"
        class="px-3 py-2.5 bg-black/35 border-t border-white/[0.07] space-y-2"
        @click.stop
      >
        <div class="flex items-center gap-1.5">
          <input
            ref="editNameRef"
            v-model="editName"
            type="text"
            placeholder="项目名称"
            class="flex-1 min-w-0 px-2 py-1 rounded bg-black/45 border border-indigo-400/50 text-xs text-white outline-none select-text"
            @keydown.enter.prevent="saveProjectEdit"
            @keydown.esc.prevent="cancelProjectEdit"
          />
          <button
            type="button"
            class="w-6 h-6 rounded bg-indigo-500/30 hover:bg-indigo-500/50 text-indigo-200 flex items-center justify-center cursor-pointer"
            title="保存"
            @click="saveProjectEdit"
          >
            <Check class="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            class="w-6 h-6 rounded bg-white/[0.06] hover:bg-white/[0.12] text-slate-300 flex items-center justify-center cursor-pointer"
            title="取消"
            @click="cancelProjectEdit"
          >
            <X class="w-3.5 h-3.5" />
          </button>
        </div>
        <div class="flex items-center gap-1.5 flex-wrap">
          <button
            v-for="swatch in PROJECT_COLORS"
            :key="swatch.hex"
            type="button"
            :title="swatch.name"
            class="w-4 h-4 rounded-full transition-transform cursor-pointer"
            :class="
              editColor === swatch.hex
                ? 'ring-2 ring-white ring-offset-1 ring-offset-[#12141a] scale-110'
                : 'opacity-75 hover:opacity-100'
            "
            :style="{ backgroundColor: swatch.hex }"
            @click="editColor = swatch.hex"
          />
        </div>
      </div>

      <!-- Inline Delete Confirmation Bar -->
      <div
        v-if="confirmingDelete"
        class="px-3 py-2 bg-rose-950/50 border-t border-rose-500/30 flex items-center justify-between gap-2 text-[11px]"
        @click.stop
      >
        <span class="text-rose-200 truncate">删除项目及其中 {{ totalCount }} 条任务？</span>
        <div class="flex items-center gap-1 shrink-0">
          <button
            type="button"
            class="px-2 py-0.5 rounded bg-rose-500/80 hover:bg-rose-500 text-white font-medium cursor-pointer"
            @click="emit('delete-project', project.id)"
          >
            删除
          </button>
          <button
            type="button"
            class="px-2 py-0.5 rounded bg-white/10 hover:bg-white/20 text-slate-200 cursor-pointer"
            @click="confirmingDelete = false"
          >
            取消
          </button>
        </div>
      </div>

      <!-- Collapsible Body -->
      <div v-show="!project.collapsed" class="pl-1.5 pr-1.5 py-1.5 space-y-1">
        <!-- Pending Tasks (Draggable for Priority & Cross-Project Move) -->
        <TransitionGroup name="task-list" tag="div" class="relative space-y-0.5">
          <TaskItem
            v-for="task in pendingTasks"
            :key="task.id"
            :task="task"
            :project-color="project.color"
            :today-date="todayDate"
            :is-striking="Boolean(strikingTaskIds[task.id])"
            :statuses="statuses"
            :is-dragging-self="draggingTaskId === task.id"
            :drop-indicator="getTaskDropIndicator(task.id)"
            :force-edit-trigger="editTriggerMap[task.id] || 0"
            @toggle="emit('toggle-task', $event)"
            @edit="(id, title, note) => emit('edit-task', id, title, note)"
            @open-status-picker="emit('open-task-status-picker', $event)"
            @contextmenu="emit('task-contextmenu', $event)"
            @task-pointerdown="emit('task-pointerdown', $event)"
            @hover-time-enter="emit('hover-time-enter', $event)"
            @hover-time-leave="emit('hover-time-leave', $event)"
          />
        </TransitionGroup>

        <div
          v-if="pendingTasks.length === 0 && doneTasks.length === 0"
          class="px-2.5 py-2 text-[11px] text-slate-500/80 italic"
        >
          {{
            isEmptyProjectDropTarget
              ? '松手将任务放入此项目'
              : `暂无任务，使用上方输入框或 @${project.name} 添加`
          }}
        </div>

        <!-- Completed Tasks Sub-section (Sorted by completedAt desc, collapsible) -->
        <div
          v-if="doneTasks.length > 0"
          class="pt-1 mt-1 border-t border-white/[0.06]"
        >
          <button
            type="button"
            class="w-full px-2 py-1 rounded flex items-center justify-between text-[10.5px] text-slate-400/80 hover:text-slate-200 hover:bg-white/[0.03] transition-colors cursor-pointer"
            @click="emit('toggle-done-collapse', project.id)"
          >
            <span class="flex items-center gap-1.5">
              <ChevronDown
                class="w-3 h-3 transition-transform duration-200"
                :class="project.doneCollapsed ? '-rotate-90' : ''"
              />
              <span>已完成</span>
              <span class="font-mono text-slate-500">({{ doneTasks.length }})</span>
            </span>
            <span class="text-[9.5px] text-slate-500/80">按完成时间</span>
          </button>

          <TransitionGroup
            v-show="!project.doneCollapsed"
            name="task-list"
            tag="div"
            class="relative mt-0.5 space-y-0.5"
          >
            <TaskItem
              v-for="task in doneTasks"
              :key="task.id"
              :task="task"
              :project-color="project.color"
              :today-date="todayDate"
              :is-striking="false"
              :statuses="statuses"
              :is-dragging-self="false"
              :drop-indicator="null"
              :force-edit-trigger="editTriggerMap[task.id] || 0"
              @toggle="emit('toggle-task', $event)"
              @edit="(id, title, note) => emit('edit-task', id, title, note)"
              @open-status-picker="emit('open-task-status-picker', $event)"
              @contextmenu="emit('task-contextmenu', $event)"
              @hover-time-enter="emit('hover-time-enter', $event)"
              @hover-time-leave="emit('hover-time-leave', $event)"
            />
          </TransitionGroup>
        </div>
      </div>
    </section>
  </div>
</template>
