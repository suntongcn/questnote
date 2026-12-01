<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted } from 'vue';
import { CircleOff, FolderInput, Pencil, SlidersHorizontal, Trash2 } from 'lucide-vue-next';
import {
  getStatusBadgeStyle,
  type Project,
  type StatusTagDefinition,
  type Task,
  type TaskStatusTag,
} from '../types/quest';

const props = defineProps<{
  task: Task;
  projects: Project[];
  statuses: StatusTagDefinition[];
  x: number;
  y: number;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'edit-task', taskId: string): void;
  (e: 'set-tag', taskId: string, tag: TaskStatusTag): void;
  (e: 'move-project', taskId: string, projectId: string): void;
  (e: 'delete', taskId: string): void;
  (e: 'manage-statuses'): void;
}>();

const otherProjects = computed(() =>
  props.projects.filter((p) => p.id !== props.task.projectId)
);

const menuStyle = computed(() => {
  const menuWidth = 204;
  const menuHeight = Math.min(340, 170 + Math.ceil((props.statuses.length + 1) / 2) * 28);
  const maxX = Math.max(8, window.innerWidth - menuWidth - 8);
  const maxY = Math.max(8, window.innerHeight - menuHeight - 8);
  return {
    left: `${Math.min(props.x, maxX)}px`,
    top: `${Math.min(props.y, maxY)}px`,
  };
});

function handleWindowClick() {
  emit('close');
}

function handleKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') emit('close');
}

onMounted(() => {
  window.addEventListener('click', handleWindowClick);
  window.addEventListener('keydown', handleKeydown);
});

onBeforeUnmount(() => {
  window.removeEventListener('click', handleWindowClick);
  window.removeEventListener('keydown', handleKeydown);
});
</script>

<template>
  <div
    class="fixed z-50 w-[204px] rounded-xl bg-[#161923]/97 border border-white/15 shadow-2xl p-1.5 backdrop-blur-md text-xs text-slate-200"
    :style="menuStyle"
    @click.stop
  >
    <!-- Edit Task & Notes -->
    <div class="pb-1 mb-1 border-b border-white/[0.08]">
      <button
        type="button"
        class="w-full px-2 py-1.5 rounded-md text-left text-[11.5px] text-slate-200 hover:bg-white/[0.08] flex items-center gap-2 transition-colors cursor-pointer"
        @click="
          emit('edit-task', task.id);
          emit('close');
        "
      >
        <Pencil class="w-3.5 h-3.5 text-indigo-300" />
        <span>编辑任务与备注</span>
      </button>
    </div>

    <!-- Custom Status Tags -->
    <div class="px-1.5 pt-1 pb-1.5 border-b border-white/[0.08]">
      <div class="flex items-center justify-between text-[10px] text-slate-500 mb-1.5">
        <span>任务状态标签</span>
        <button
          type="button"
          class="text-indigo-300/90 hover:text-indigo-200 inline-flex items-center gap-0.5 cursor-pointer"
          @click="
            emit('close');
            emit('manage-statuses');
          "
        >
          <SlidersHorizontal class="w-2.5 h-2.5" />
          <span>管理</span>
        </button>
      </div>
      <div class="grid grid-cols-2 gap-1 max-h-32 overflow-y-auto quest-scroll">
        <button
          type="button"
          class="px-1.5 py-1 rounded-md border border-white/10 bg-white/[0.03] hover:bg-white/[0.08] text-slate-400 text-[10.5px] flex items-center gap-1.5 transition-colors cursor-pointer"
          :class="task.tag === 'none' ? 'ring-1 ring-white/50 text-white font-semibold' : ''"
          @click="
            emit('set-tag', task.id, 'none');
            emit('close');
          "
        >
          <CircleOff class="w-2.5 h-2.5 shrink-0" />
          <span class="truncate">无标签</span>
        </button>

        <button
          v-for="item in statuses"
          :key="item.id"
          type="button"
          class="px-1.5 py-1 rounded-md border text-[10.5px] flex items-center gap-1.5 transition-all cursor-pointer"
          :class="task.tag === item.id ? 'ring-1 ring-white/60 font-semibold' : 'opacity-85 hover:opacity-100'"
          :style="getStatusBadgeStyle(item.color)"
          @click="
            emit('set-tag', task.id, item.id);
            emit('close');
          "
        >
          <span
            class="w-1.5 h-1.5 rounded-full shrink-0"
            :style="{ backgroundColor: item.color }"
          />
          <span class="truncate">{{ item.label }}</span>
        </button>
      </div>
    </div>

    <!-- Move to Project -->
    <div
      v-if="otherProjects.length > 0"
      class="py-1 border-b border-white/[0.08] max-h-28 overflow-y-auto quest-scroll"
    >
      <div class="px-1.5 py-0.5 text-[10px] text-slate-500 flex items-center gap-1">
        <FolderInput class="w-3 h-3" />
        <span>移动到项目</span>
      </div>
      <button
        v-for="proj in otherProjects"
        :key="proj.id"
        type="button"
        class="w-full px-2 py-1 rounded-md text-left text-[11px] flex items-center gap-2 hover:bg-white/[0.08] transition-colors cursor-pointer"
        @click="
          emit('move-project', task.id, proj.id);
          emit('close');
        "
      >
        <span
          class="w-2 h-2 rounded-full shrink-0"
          :style="{ backgroundColor: proj.color }"
        />
        <span class="truncate">{{ proj.name }}</span>
      </button>
    </div>

    <!-- Delete Task -->
    <div class="pt-1">
      <button
        type="button"
        class="w-full px-2 py-1.5 rounded-md text-left text-[11.5px] text-rose-300 hover:bg-rose-500/20 flex items-center gap-2 transition-colors cursor-pointer"
        @click="
          emit('delete', task.id);
          emit('close');
        "
      >
        <Trash2 class="w-3.5 h-3.5" />
        <span>删除此任务</span>
      </button>
    </div>
  </div>
</template>
