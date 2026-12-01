<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { ArrowLeft, Calendar, Check, Copy, FileText, History } from 'lucide-vue-next';
import type { DailyArchive } from '../types/quest';
import { copyToClipboard } from '../services/desktop';
import { formatTimeHHMM } from '../utils/date';
import { generateMarkdownReport, type ReportTaskItem } from '../utils/report';

const props = defineProps<{
  open: boolean;
  todayDate: string;
  todayCompleted: ReportTaskItem[];
  archives: DailyArchive[];
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'copied', message: string): void;
}>();

interface DayEntry {
  key: string;
  date: string;
  label: string;
  isToday: boolean;
  tasks: Array<{
    projectName: string;
    projectColor: string;
    title: string;
    completedAt: string;
  }>;
}

const dayEntries = computed<DayEntry[]>(() => {
  const entries: DayEntry[] = [
    {
      key: `today:${props.todayDate}`,
      date: props.todayDate,
      label: `今日 · ${props.todayDate}`,
      isToday: true,
      tasks: props.todayCompleted.map((item) => ({
        projectName: item.projectName,
        projectColor: item.projectColor || '#6366F1',
        title: item.title,
        completedAt: item.completedAt || '',
      })),
    },
  ];

  for (const arc of props.archives) {
    entries.push({
      key: `archive:${arc.date}`,
      date: arc.date,
      label: arc.date,
      isToday: false,
      tasks: arc.tasks,
    });
  }
  return entries;
});

const selectedKey = ref('');
const copiedJustNow = ref(false);
const showRawPreview = ref(false);

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      const hasToday = props.todayCompleted.length > 0;
      if (hasToday || props.archives.length === 0) {
        selectedKey.value = dayEntries.value[0]?.key ?? '';
      } else {
        selectedKey.value = dayEntries.value[1]?.key ?? dayEntries.value[0]?.key ?? '';
      }
      copiedJustNow.value = false;
    }
  }
);

const activeEntry = computed<DayEntry | null>(() => {
  return (
    dayEntries.value.find((e) => e.key === selectedKey.value) ??
    dayEntries.value[0] ??
    null
  );
});

const groupedTasks = computed(() => {
  const entry = activeEntry.value;
  if (!entry) return [];
  const map = new Map<
    string,
    {
      projectName: string;
      projectColor: string;
      items: Array<{ title: string; completedAt: string }>;
    }
  >();

  for (const t of entry.tasks) {
    const existing = map.get(t.projectName);
    if (existing) {
      existing.items.push({ title: t.title, completedAt: t.completedAt });
    } else {
      map.set(t.projectName, {
        projectName: t.projectName,
        projectColor: t.projectColor || '#6366F1',
        items: [{ title: t.title, completedAt: t.completedAt }],
      });
    }
  }
  return Array.from(map.values());
});

const markdownReport = computed(() => {
  const entry = activeEntry.value;
  if (!entry) return '';
  return generateMarkdownReport(entry.date, entry.tasks);
});

async function handleCopyReport() {
  if (!activeEntry.value) return;
  try {
    await copyToClipboard(markdownReport.value);
    copiedJustNow.value = true;
    emit('copied', `已复制 ${activeEntry.value.date} Markdown 日报`);
    setTimeout(() => {
      copiedJustNow.value = false;
    }, 2000);
  } catch (err) {
    console.error('Copy report failed:', err);
    emit('copied', '复制失败，请手动复制预览内容');
  }
}
</script>

<template>
  <Transition name="drawer-slide">
    <div
      v-if="open"
      class="absolute inset-0 z-30 flex flex-col bg-[#12141c]/96 backdrop-blur-xl"
    >
      <!-- Drawer Header -->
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
          <History class="w-3.5 h-3.5 text-amber-300 pointer-events-none shrink-0" />
          <span
            data-tauri-drag-region
            class="text-xs font-semibold text-slate-100 truncate"
          >
            历史归档 & 工作日报
          </span>
        </div>

        <div data-tauri-drag-region class="w-12 shrink-0" />
      </div>

      <!-- Date Chips Strip -->
      <div
        class="px-3 py-2 border-b border-white/[0.07] flex items-center gap-1.5 overflow-x-auto quest-scroll shrink-0"
      >
        <button
          v-for="entry in dayEntries"
          :key="entry.key"
          type="button"
          class="px-2.5 py-1 rounded-lg border text-[11px] font-medium flex items-center gap-1.5 shrink-0 transition-colors cursor-pointer"
          :class="
            activeEntry?.key === entry.key
              ? 'bg-indigo-500/25 border-indigo-400/50 text-white'
              : 'bg-white/[0.03] border-white/[0.08] text-slate-400 hover:text-slate-200 hover:bg-white/[0.06]'
          "
          @click="selectedKey = entry.key"
        >
          <Calendar class="w-3 h-3 opacity-75" />
          <span>{{ entry.isToday ? '今日' : entry.date }}</span>
          <span class="font-mono text-[10px] opacity-75">({{ entry.tasks.length }})</span>
        </button>
      </div>

      <!-- Active Date Action Bar -->
      <div
        v-if="activeEntry"
        class="px-3 py-2 border-b border-white/[0.06] flex items-center justify-between gap-2 shrink-0"
      >
        <div class="text-[11px] text-slate-400 truncate">
          <span class="text-slate-200 font-semibold">{{ activeEntry.date }}</span>
          <span class="ml-1.5">完成 {{ activeEntry.tasks.length }} 项</span>
        </div>

        <div class="flex items-center gap-1.5 shrink-0">
          <button
            type="button"
            class="px-2 py-1 rounded-md border border-white/10 bg-white/[0.04] hover:bg-white/[0.09] text-[10.5px] text-slate-300 flex items-center gap-1 transition-colors cursor-pointer"
            :class="showRawPreview ? 'border-indigo-400/45 text-indigo-200' : ''"
            @click="showRawPreview = !showRawPreview"
          >
            <FileText class="w-3 h-3" />
            <span>{{ showRawPreview ? '视图' : 'MD预览' }}</span>
          </button>

          <button
            type="button"
            :disabled="activeEntry.tasks.length === 0"
            class="px-2.5 py-1 rounded-md text-[11px] font-medium flex items-center gap-1 transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
            :class="
              copiedJustNow
                ? 'bg-emerald-500/25 border border-emerald-400/50 text-emerald-200'
                : 'bg-amber-400/20 hover:bg-amber-400/30 border border-amber-300/45 text-amber-200'
            "
            @click="handleCopyReport"
          >
            <Check v-if="copiedJustNow" class="w-3.5 h-3.5" />
            <Copy v-else class="w-3 h-3" />
            <span>{{ copiedJustNow ? '已复制' : '一键复制 Markdown 日报' }}</span>
          </button>
        </div>
      </div>

      <!-- Content Area -->
      <div class="flex-1 overflow-y-auto quest-scroll p-3">
        <!-- Raw Markdown Preview -->
        <pre
          v-if="showRawPreview"
          class="p-3 rounded-xl bg-black/45 border border-white/10 text-[11.5px] leading-relaxed text-slate-200 font-mono whitespace-pre-wrap select-text"
        >{{ markdownReport }}</pre>

        <!-- Empty State -->
        <div
          v-else-if="!activeEntry || activeEntry.tasks.length === 0"
          class="h-full flex flex-col items-center justify-center text-center px-4 text-slate-500 space-y-2"
        >
          <History class="w-7 h-7 opacity-35" />
          <p class="text-xs text-slate-400">该日期暂无已完成任务</p>
          <p class="text-[10.5px] leading-relaxed">
            每日跨天后，前一天已勾选的任务会自动归档至此，随时可按项目一键导出 Markdown 日报。
          </p>
        </div>

        <!-- Grouped Completed Tasks -->
        <div v-else class="space-y-3">
          <div
            v-for="group in groupedTasks"
            :key="group.projectName"
            class="rounded-xl bg-white/[0.03] border border-white/[0.07] p-2.5 space-y-1.5"
          >
            <div class="flex items-center gap-2">
              <span
                class="w-2 h-2 rounded-full shrink-0"
                :style="{
                  backgroundColor: group.projectColor,
                  boxShadow: `0 0 6px ${group.projectColor}`,
                }"
              />
              <span class="text-xs font-semibold text-slate-100">
                {{ group.projectName }}
              </span>
              <span class="text-[10px] font-mono text-slate-500">
                ({{ group.items.length }})
              </span>
            </div>

            <ul class="space-y-1 pl-1">
              <li
                v-for="(item, idx) in group.items"
                :key="`${group.projectName}_${idx}`"
                class="flex items-start justify-between gap-2 text-xs text-slate-300"
              >
                <span class="flex items-start gap-1.5 min-w-0">
                  <Check class="w-3.5 h-3.5 text-emerald-400/80 shrink-0 mt-0.5" />
                  <span class="break-words select-text">{{ item.title }}</span>
                </span>
                <span
                  v-if="item.completedAt"
                  class="text-[10px] font-mono text-slate-500 shrink-0 mt-0.5"
                >
                  {{ formatTimeHHMM(item.completedAt) }}
                </span>
              </li>
            </ul>
          </div>
        </div>
      </div>
    </div>
  </Transition>
</template>
