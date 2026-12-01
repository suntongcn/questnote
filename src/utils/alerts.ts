import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from '@tauri-apps/plugin-notification';
import type { AgentRunStatus, AgentSession } from '../types/quest';
import { isTauriRuntime } from '../services/storage';

let sharedAudioCtx: AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  if (typeof window === 'undefined') return null;
  const AudioCtor =
    window.AudioContext ||
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!AudioCtor) return null;
  if (!sharedAudioCtx) {
    sharedAudioCtx = new AudioCtor();
  }
  if (sharedAudioCtx.state === 'suspended') {
    void sharedAudioCtx.resume().catch(() => {});
  }
  return sharedAudioCtx;
}

function scheduleTone(
  ctx: AudioContext,
  freq: number,
  startOffsetSec: number,
  durationSec: number,
  peakGain: number,
  type: OscillatorType = 'triangle'
) {
  const now = ctx.currentTime + startOffsetSec;
  const osc = ctx.createOscillator();
  const gain = ctx.createGain();
  osc.type = type;
  osc.frequency.setValueAtTime(freq, now);

  gain.gain.setValueAtTime(0.0001, now);
  gain.gain.exponentialRampToValueAtTime(peakGain, now + 0.015);
  gain.gain.exponentialRampToValueAtTime(0.0001, now + durationSec);

  osc.connect(gain);
  gain.connect(ctx.destination);
  osc.start(now);
  osc.stop(now + durationSec + 0.02);
}

/**
 * Pure Web Audio API gentle RPG notification chimes (zero external audio files).
 */
export function playAgentAlertChime(status: AgentRunStatus) {
  const ctx = getAudioContext();
  if (!ctx) return;

  if (status === 'done') {
    // Warm rising RPG "quest complete" two-note crystal chime (C6 -> G6)
    scheduleTone(ctx, 1046.5, 0, 0.2, 0.08, 'sine');
    scheduleTone(ctx, 1567.98, 0.11, 0.34, 0.075, 'triangle');
  } else if (status === 'needs_input') {
    // Gentle dual attention ping (A5 -> D6)
    scheduleTone(ctx, 880, 0, 0.14, 0.085, 'sine');
    scheduleTone(ctx, 1174.66, 0.14, 0.22, 0.085, 'sine');
  } else if (status === 'error') {
    // Soft muted descending alert (E4 -> C4)
    scheduleTone(ctx, 329.63, 0, 0.16, 0.07, 'triangle');
    scheduleTone(ctx, 261.63, 0.15, 0.24, 0.07, 'triangle');
  }
}

export async function sendAgentOsNotification(session: AgentSession): Promise<void> {
  const ws = session.workspace ? ` · ${session.workspace}` : '';
  const statusText =
    session.status === 'done'
      ? '已完成，待验收'
      : session.status === 'needs_input'
        ? '需要你确认'
        : session.status === 'error'
          ? '执行异常'
          : '状态更新';

  const title = `${session.agent}${ws} ${statusText}`;
  const body = session.summary
    ? `${session.title}\n${session.summary}`
    : session.title;

  if (isTauriRuntime()) {
    try {
      let granted = await isPermissionGranted();
      if (!granted) {
        const perm = await requestPermission();
        granted = perm === 'granted';
      }
      if (granted) {
        sendNotification({ title, body });
      }
    } catch (err) {
      console.warn('Tauri OS notification failed:', err);
    }
    return;
  }

  if (typeof Notification !== 'undefined' && Notification.permission === 'granted') {
    new Notification(title, { body });
  }
}
