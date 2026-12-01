import { computed, onBeforeUnmount, reactive, ref, watch } from 'vue';
import type { AgentBoardData, AgentRunStatus, AgentSession, AppSettings } from '../types/quest';
import {
  clearDoneAgentSessionsCmd,
  dismissAgentSessionCmd,
  loadAgentSessionsJson,
  setAgentSessionStatusCmd,
} from '../services/desktop';
import { playAgentAlertChime, sendAgentOsNotification } from '../utils/alerts';

const STATUS_PRIORITY: Record<AgentRunStatus, number> = {
  needs_input: 0,
  done: 1,
  error: 2,
  running: 3,
};

const VALID_STATUSES = new Set<AgentRunStatus>(['running', 'needs_input', 'done', 'error']);

function parseBoard(rawJson: string): AgentSession[] {
  try {
    const parsed = JSON.parse(rawJson) as Partial<AgentBoardData>;
    if (!parsed || !Array.isArray(parsed.sessions)) return [];
    return parsed.sessions
      .filter((s): s is AgentSession => Boolean(s && typeof s === 'object' && s.id))
      .map((s) => ({
        id: String(s.id),
        agent: typeof s.agent === 'string' && s.agent.trim() ? s.agent.trim() : 'AI Agent',
        workspace: typeof s.workspace === 'string' ? s.workspace : '',
        cwd: typeof s.cwd === 'string' ? s.cwd : '',
        title: typeof s.title === 'string' && s.title.trim() ? s.title.trim() : 'AI 会话任务',
        summary: typeof s.summary === 'string' ? s.summary : '',
        status: VALID_STATUSES.has(s.status as AgentRunStatus)
          ? (s.status as AgentRunStatus)
          : 'running',
        taskId: typeof s.taskId === 'string' && s.taskId ? s.taskId : null,
        startedAt: typeof s.startedAt === 'string' ? s.startedAt : new Date().toISOString(),
        updatedAt: typeof s.updatedAt === 'string' ? s.updatedAt : new Date().toISOString(),
        finishedAt: typeof s.finishedAt === 'string' ? s.finishedAt : null,
      }));
  } catch {
    return [];
  }
}

export function useAgentParty(
  getSettings: () => AppSettings,
  onToast?: (message: string, durationMs?: number) => void
) {
  const sessions = ref<AgentSession[]>([]);
  const collapsed = ref(false);
  const nowMs = ref(Date.now());
  const flashingIds = reactive<Record<string, boolean>>({});

  let tickTimer: ReturnType<typeof setInterval> | null = null;
  let initialized = false;
  const flashTimers = new Map<string, ReturnType<typeof setTimeout>>();

  function ensureTicker() {
    if (sessions.value.length > 0 && !tickTimer) {
      nowMs.value = Date.now();
      tickTimer = setInterval(() => {
        nowMs.value = Date.now();
      }, 1000);
    } else if (sessions.value.length === 0 && tickTimer) {
      clearInterval(tickTimer);
      tickTimer = null;
    }
  }

  watch(() => sessions.value.length, ensureTicker);

  function triggerFlash(sessionId: string) {
    const old = flashTimers.get(sessionId);
    if (old) clearTimeout(old);
    flashingIds[sessionId] = true;
    const t = setTimeout(() => {
      flashTimers.delete(sessionId);
      delete flashingIds[sessionId];
    }, 2800);
    flashTimers.set(sessionId, t);
  }

  function applyIncomingJson(rawJson: string, allowAlerts: boolean) {
    const incoming = parseBoard(rawJson);
    const prevById = new Map(sessions.value.map((s) => [s.id, s]));
    sessions.value = incoming;
    ensureTicker();

    if (!allowAlerts || !initialized) return;

    const settings = getSettings();
    let playedSound = false;

    for (const next of incoming) {
      const prev = prevById.get(next.id);
      const enteredAlertState =
        (next.status === 'done' || next.status === 'needs_input' || next.status === 'error') &&
        (!prev || prev.status !== next.status || prev.updatedAt !== next.updatedAt);

      if (enteredAlertState) {
        triggerFlash(next.id);
        // Auto-expand collapsed party bar when an agent finishes or asks for input
        if (collapsed.value && (next.status === 'done' || next.status === 'needs_input')) {
          collapsed.value = false;
        }
        if (settings.agentSoundEnabled && !playedSound) {
          playAgentAlertChime(next.status);
          playedSound = true;
        }
        if (settings.agentNotificationEnabled) {
          void sendAgentOsNotification(next);
        }
        if (onToast) {
          const verb =
            next.status === 'done'
              ? '已完成'
              : next.status === 'needs_input'
                ? '等待确认'
                : '遇到异常';
          const ws = next.workspace ? `·${next.workspace}` : '';
          onToast(`🤖 ${next.agent}${ws} ${verb}：${next.title}`, 3200);
        }
      }
    }
  }

  async function initAgentParty() {
    try {
      const raw = await loadAgentSessionsJson();
      applyIncomingJson(raw, false);
    } catch (err) {
      console.warn('Failed to load agent sessions:', err);
    } finally {
      initialized = true;
    }
  }

  function handleExternalAgentsChanged(rawJson: string) {
    applyIncomingJson(rawJson, true);
  }

  async function dismissSession(sessionId: string) {
    try {
      const raw = await dismissAgentSessionCmd(sessionId);
      applyIncomingJson(raw, false);
    } catch (err) {
      console.error('Dismiss agent session failed:', err);
    }
  }

  async function clearDoneSessions() {
    try {
      const raw = await clearDoneAgentSessionsCmd();
      applyIncomingJson(raw, false);
    } catch (err) {
      console.error('Clear done agent sessions failed:', err);
    }
  }

  async function markSessionStatus(sessionId: string, status: AgentRunStatus) {
    try {
      const raw = await setAgentSessionStatusCmd(sessionId, status);
      applyIncomingJson(raw, false);
    } catch (err) {
      console.error('Update agent session status failed:', err);
    }
  }

  const sortedSessions = computed(() =>
    [...sessions.value].sort((a, b) => {
      const pa = STATUS_PRIORITY[a.status] ?? 9;
      const pb = STATUS_PRIORITY[b.status] ?? 9;
      if (pa !== pb) return pa - pb;
      return b.updatedAt.localeCompare(a.updatedAt);
    })
  );

  const counts = computed(() => {
    let needsInput = 0;
    let done = 0;
    let running = 0;
    let error = 0;
    for (const s of sessions.value) {
      if (s.status === 'needs_input') needsInput++;
      else if (s.status === 'done') done++;
      else if (s.status === 'error') error++;
      else running++;
    }
    return {
      needsInput,
      done,
      running,
      error,
      total: sessions.value.length,
      clearable: done + error,
    };
  });

  onBeforeUnmount(() => {
    if (tickTimer) clearInterval(tickTimer);
    for (const timer of flashTimers.values()) clearTimeout(timer);
    flashTimers.clear();
  });

  return {
    sessions,
    sortedSessions,
    counts,
    collapsed,
    nowMs,
    flashingIds,
    initAgentParty,
    handleExternalAgentsChanged,
    dismissSession,
    clearDoneSessions,
    markSessionStatus,
  };
}
