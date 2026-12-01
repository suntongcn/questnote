<script setup lang="ts">
import {
  AlertCircle,
  Bot,
  Check,
  CheckCheck,
  ChevronDown,
  HelpCircle,
  Sparkles,
  Trash2,
  X,
} from 'lucide-vue-next';
import type { AgentRunStatus, AgentSession, Task } from '../types/quest';

const props = defineProps<{
  sessions: AgentSession[];
  counts: {
    needsInput: number;
    done: number;
    running: number;
    error: number;
    total: number;
    clearable: number;
  };
  collapsed: boolean;
  nowMs: number;
  flashingIds: Record<string, boolean>;
  tasks: Task[];
}>();

const emit = defineEmits<{
  (e: 'toggle-collapse'): void;
  (e: 'dismiss', sessionId: string): void;
  (e: 'clear-done'): void;
  (e: 'mark-status', payload: { sessionId: string; status: AgentRunStatus }): void;
  (e: 'complete-linked-task', taskId: string): void;
}>();

const STALE_RUNNING_MS = 20 * 60 * 1000;

function getAgentBadgeClass(agent: string): string {
  const lower = agent.toLowerCase();
  if (lower.includes('codex') || lower.includes('chatgpt')) {
    return 'bg-emerald-500/18 text-emerald-300 border-emerald-400/30';
  }
  if (lower.includes('claude')) {
    return 'bg-orange-500/18 text-orange-300 border-orange-400/30';
  }
  if (lower.includes('antigravity') || lower.includes('agy')) {
    return 'bg-indigo-500/22 text-indigo-200 border-indigo-400/35';
  }
  return 'bg-sky-500/15 text-sky-200 border-sky-400/30';
}

function getCardFrameClass(session: AgentSession): string {
  const flashing = Boolean(props.flashingIds[session.id]);
  if (session.status === 'needs_input') {
    return flashing
      ? 'bg-amber-500/16 border-amber-300/75 shadow-[0_0_14px_rgba(245,158,11,0.3)]'
      : 'bg-amber-500/[0.09] border-amber-400/40';
  }
  if (session.status === 'done') {
    return flashing
      ? 'bg-emerald-500/16 border-emerald-300/75 shadow-[0_0_14px_rgba(16,185,129,0.28)]'
      : 'bg-emerald-500/[0.07] border-emerald-400/30';
  }
  if (session.status === 'error') {
    return 'bg-rose-500/[0.09] border-rose-400/35';
  }
  return 'bg-white/[0.035] border-white/[0.09]';
}

function isStaleRunning(session: AgentSession): boolean {
  if (session.status !== 'running') return false;
  const updated = new Date(session.updatedAt).getTime();
  if (Number.isNaN(updated)) return false;
  return props.nowMs - updated > STALE_RUNNING_MS;
}

function formatSessionTime(session: AgentSession): string {
  if (session.status === 'running') {
    const start = new Date(session.startedAt).getTime();
    if (Number.isNaN(start)) return '00:00';
    const sec = Math.max(0, Math.floor((props.nowMs - start) / 1000));
    const mins = Math.floor(sec / 60);
    const remSec = sec % 60;
    if (mins < 60) {
      return `${String(mins).padStart(2, '0')}:${String(remSec).padStart(2, '0')}`;
    }
    const hrs = Math.floor(mins / 60);
    return `${hrs}h${String(mins % 60).padStart(2, '0')}m`;
  }

  const refTime = new Date(session.finishedAt || session.updatedAt).getTime();
  if (Number.isNaN(refTime)) return '';
  const diffSec = Math.max(0, Math.floor((props.nowMs - refTime) / 1000));
  if (diffSec < 45) return '刚刚';
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m前`;
  const hrs = Math.floor(diffSec / 3600);
  if (hrs < 24) return `${hrs}h前`;
  return `${Math.floor(hrs / 24)}d前`;
}

function findPendingLinkedTask(taskId: string | null): Task | null {
  if (!taskId) return null;
  const task = props.tasks.find((t) => t.id === taskId);
  return task && !task.done ? task : null;
}
</script>

<template>
  <section
    v-if="counts.total > 0"
    class="border-b border-white/[0.08] bg-gradient-to-b from-indigo-950/35 to-black/20 shrink-0"
  >
    <!-- Compact Party Bar Header -->
    <div
      class="px-3 py-1.5 flex items-center justify-between gap-2 cursor-pointer hover:bg-white/[0.03] transition-colors"
      @click="emit('toggle-collapse')"
    >
      <div class="flex items-center gap-1.5 min-w-0 flex-wrap">
        <Bot class="w-3.5 h-3.5 text-sky-300 shrink-0" />
        <span class="text-[11px] font-semibold text-slate-200 shrink-0">
          AI 实况
        </span>

        <!-- Status Summary Chips -->
        <span
          v-if="counts.needsInput > 0"
          class="inline-flex items-center gap-1 px-1.5 py-0.2 rounded bg-amber-500/20 border border-amber-400/40 text-[9.5px] font-medium text-amber-200"
        >
          <span class="w-1.5 h-1.5 rounded-full bg-amber-400 text-amber-400 ai-pulse-dot" />
          {{ counts.needsInput }} 等确认
        </span>
        <span
          v-if="counts.done > 0"
          class="inline-flex items-center gap-1 px-1.5 py-0.2 rounded bg-emerald-500/20 border border-emerald-400/35 text-[9.5px] font-medium text-emerald-200"
        >
          {{ counts.done }} 待验收
        </span>
        <span
          v-if="counts.running > 0"
          class="inline-flex items-center gap-1 px-1.5 py-0.2 rounded bg-sky-500/15 border border-sky-400/30 text-[9.5px] text-sky-200"
        >
          {{ counts.running }} 运行中
        </span>
      </div>

      <div class="flex items-center gap-1 shrink-0" @click.stop>
        <button
          v-if="counts.clearable > 0"
          type="button"
          class="px-1.5 py-0.5 rounded bg-white/[0.05] hover:bg-white/[0.12] text-[10px] text-slate-400 hover:text-slate-100 flex items-center gap-1 transition-colors cursor-pointer"
          title="清除所有已完成 / 异常会话卡片"
          @click="emit('clear-done')"
        >
          <Trash2 class="w-2.5 h-2.5" />
          <span>清已完成</span>
        </button>

        <button
          type="button"
          class="w-5 h-5 rounded flex items-center justify-center text-slate-400 hover:text-slate-100 cursor-pointer"
          @click="emit('toggle-collapse')"
        >
          <ChevronDown
            class="w-3.5 h-3.5 transition-transform duration-200"
            :class="collapsed ? '-rotate-90' : ''"
          />
        </button>
      </div>
    </div>

    <!-- Active Agent Session Cards -->
    <div
      v-show="!collapsed"
      class="px-3 pb-2 space-y-1.5 max-h-[208px] overflow-y-auto quest-scroll"
    >
      <div
        v-for="session in sessions"
        :key="session.id"
        class="group relative rounded-lg border px-2 py-1.5 transition-all duration-300"
        :class="getCardFrameClass(session)"
        :title="session.cwd ? `目录：${session.cwd}\n会话 ID：${session.id}` : `会话 ID：${session.id}`"
      >
        <!-- Row 1: Status + Agent Pill + Workspace + Timer + Actions -->
        <div class="flex items-center justify-between gap-1.5">
          <div class="flex items-center gap-1.5 min-w-0">
            <!-- Status Beacon -->
            <span
              v-if="session.status === 'running'"
              class="w-2 h-2 rounded-full bg-sky-400 text-sky-400 shrink-0"
              :class="isStaleRunning(session) ? 'opacity-45' : 'ai-pulse-dot'"
            />
            <HelpCircle
              v-else-if="session.status === 'needs_input'"
              class="w-3.5 h-3.5 text-amber-300 shrink-0 animate-pulse"
            />
            <CheckCheck
              v-else-if="session.status === 'done'"
              class="w-3.5 h-3.5 text-emerald-300 shrink-0"
            />
            <AlertCircle
              v-else
              class="w-3.5 h-3.5 text-rose-300 shrink-0"
            />

            <!-- Agent Brand Pill -->
            <span
              class="px-1.5 py-0.2 rounded border text-[9.5px] font-semibold shrink-0"
              :class="getAgentBadgeClass(session.agent)"
            >
              {{ session.agent }}
            </span>

            <!-- Workspace Folder Pill -->
            <span
              v-if="session.workspace"
              class="text-[10px] text-slate-400 truncate max-w-[90px]"
            >
              · {{ session.workspace }}
            </span>
          </div>

          <div class="flex items-center gap-1 shrink-0">
            <span
              v-if="isStaleRunning(session)"
              class="text-[9px] px-1 rounded bg-white/[0.06] text-slate-400"
              title="超过 20 分钟未更新，可能终端已关闭"
            >
              已静默
            </span>
            <span class="font-mono text-[10px] text-slate-400/90 tabular-nums">
              {{ formatSessionTime(session) }}
            </span>

            <!-- Quick Mark Done if running/stale -->
            <button
              v-if="session.status === 'running' || session.status === 'needs_input'"
              type="button"
              class="opacity-0 group-hover:opacity-100 w-4 h-4 rounded flex items-center justify-center text-slate-400 hover:text-emerald-300 hover:bg-emerald-500/15 transition-all cursor-pointer"
              title="手动标为已完成"
              @click.stop="emit('mark-status', { sessionId: session.id, status: 'done' })"
            >
              <Check class="w-3 h-3" />
            </button>

            <!-- Complete Linked QuestNote Task -->
            <button
              v-if="findPendingLinkedTask(session.taskId)"
              type="button"
              class="px-1 py-0.5 rounded bg-amber-400/15 hover:bg-amber-400/30 border border-amber-300/35 text-[9.5px] text-amber-200 flex items-center gap-0.5 transition-colors cursor-pointer"
              :title="`顺手划掉关联任务：${findPendingLinkedTask(session.taskId)?.title}`"
              @click.stop="emit('complete-linked-task', session.taskId!)"
            >
              <Sparkles class="w-2.5 h-2.5" />
              <span>划任务</span>
            </button>

            <!-- Manual Dismiss [×] -->
            <button
              type="button"
              class="w-4.5 h-4.5 rounded flex items-center justify-center text-slate-400 hover:text-white hover:bg-white/[0.12] transition-colors cursor-pointer"
              title="验收完毕，关闭此会话卡片"
              @click.stop="emit('dismiss', session.id)"
            >
              <X class="w-3 h-3" />
            </button>
          </div>
        </div>

        <!-- Row 2: Title & Progress/Conclusion Summary -->
        <div class="mt-1 pl-0.5 space-y-0.5">
          <div class="text-[11.5px] font-medium text-slate-100 leading-snug truncate">
            {{ session.title }}
          </div>
          <div
            v-if="session.summary"
            class="text-[10.5px] leading-snug line-clamp-2 break-words"
            :class="
              session.status === 'needs_input'
                ? 'text-amber-200/95'
                : session.status === 'done'
                  ? 'text-emerald-200/85'
                  : session.status === 'error'
                    ? 'text-rose-200/90'
                    : 'text-slate-400'
            "
          >
            {{ session.summary }}
          </div>
        </div>
      </div>
    </div>
  </section>
</template>
