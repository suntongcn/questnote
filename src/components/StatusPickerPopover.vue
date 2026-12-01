<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted } from 'vue';
import { Check, CircleOff, SlidersHorizontal } from 'lucide-vue-next';
import type { StatusTagDefinition, TaskStatusTag } from '../types/quest';

export interface PopoverAnchorRect {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

const props = defineProps<{
  statuses: StatusTagDefinition[];
  currentTag: TaskStatusTag;
  anchor: PopoverAnchorRect;
}>();

const emit = defineEmits<{
  (e: 'select', tag: TaskStatusTag): void;
  (e: 'manage'): void;
  (e: 'close'): void;
}>();

const popoverStyle = computed(() => {
  const width = 168;
  const estHeight = Math.min(280, 86 + props.statuses.length * 30);
  const margin = 8;

  // Align right edge to anchor button right edge when possible (compact HUD friendly)
  let left = props.anchor.right - width;
  if (left < margin) left = props.anchor.left;
  left = Math.max(margin, Math.min(left, window.innerWidth - width - margin));

  // Prefer opening below; flip above if near window bottom
  let top = props.anchor.bottom + 5;
  if (top + estHeight > window.innerHeight - margin) {
    top = Math.max(margin, props.anchor.top - estHeight - 5);
  }

  return {
    left: `${Math.round(left)}px`,
    top: `${Math.round(top)}px`,
    width: `${width}px`,
  };
});

function handleOutsideClick() {
  emit('close');
}

function handleKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') emit('close');
}

onMounted(() => {
  // Defer binding so the opening click itself doesn't immediately close the popover
  requestAnimationFrame(() => {
    window.addEventListener('click', handleOutsideClick);
    window.addEventListener('keydown', handleKeydown);
  });
});

onBeforeUnmount(() => {
  window.removeEventListener('click', handleOutsideClick);
  window.removeEventListener('keydown', handleKeydown);
});
</script>

<template>
  <div
    class="fixed z-50 rounded-xl bg-[#161923]/97 border border-white/15 shadow-2xl p-1.5 backdrop-blur-md text-xs text-slate-200"
    :style="popoverStyle"
    @click.stop
  >
    <div class="px-2 py-1 text-[10px] text-slate-500 border-b border-white/[0.07] mb-1">
      选择任务状态
    </div>

    <div class="max-h-[192px] overflow-y-auto quest-scroll space-y-0.5">
      <!-- Clear / None -->
      <button
        type="button"
        class="w-full px-2 py-1.5 rounded-lg text-left text-[11.5px] flex items-center justify-between gap-2 transition-colors cursor-pointer"
        :class="
          currentTag === 'none'
            ? 'bg-white/[0.1] text-white font-medium'
            : 'text-slate-400 hover:text-slate-100 hover:bg-white/[0.06]'
        "
        @click="
          emit('select', 'none');
          emit('close');
        "
      >
        <span class="flex items-center gap-2 min-w-0">
          <CircleOff class="w-3 h-3 text-slate-500 shrink-0" />
          <span class="truncate">无标签</span>
        </span>
        <Check v-if="currentTag === 'none'" class="w-3.5 h-3.5 text-amber-300 shrink-0" />
      </button>

      <!-- Custom Status Options -->
      <button
        v-for="item in statuses"
        :key="item.id"
        type="button"
        class="w-full px-2 py-1.5 rounded-lg text-left text-[11.5px] flex items-center justify-between gap-2 transition-colors cursor-pointer"
        :class="
          currentTag === item.id
            ? 'bg-white/[0.1] text-white font-medium'
            : 'text-slate-200 hover:bg-white/[0.07]'
        "
        @click="
          emit('select', item.id);
          emit('close');
        "
      >
        <span class="flex items-center gap-2 min-w-0">
          <span
            class="w-2 h-2 rounded-full shrink-0"
            :class="item.pulse ? 'ai-pulse-dot' : ''"
            :style="{
              backgroundColor: item.color,
              color: item.color,
              boxShadow: `0 0 6px ${item.color}88`,
            }"
          />
          <span class="truncate">{{ item.label }}</span>
        </span>
        <Check
          v-if="currentTag === item.id"
          class="w-3.5 h-3.5 shrink-0"
          :style="{ color: item.color }"
        />
      </button>
    </div>

    <!-- Quick Jump to Manage Custom Statuses -->
    <div class="pt-1 mt-1 border-t border-white/[0.07]">
      <button
        type="button"
        class="w-full px-2 py-1.5 rounded-lg text-left text-[11px] text-indigo-300 hover:text-indigo-200 hover:bg-indigo-500/15 flex items-center gap-1.5 transition-colors cursor-pointer"
        @click="
          emit('close');
          emit('manage');
        "
      >
        <SlidersHorizontal class="w-3 h-3 shrink-0" />
        <span>管理自定义状态…</span>
      </button>
    </div>
  </div>
</template>
