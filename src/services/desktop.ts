import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { writeText as writeClipboardText } from '@tauri-apps/plugin-clipboard-manager';
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog';
import {
  isRegistered,
  register,
  unregister,
} from '@tauri-apps/plugin-global-shortcut';
import { isTauriRuntime } from './storage';

export interface LogicalRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface AgentBridgePaths {
  exePath: string;
  mcpScriptPath: string;
  cliScriptPath: string;
}

export const UNLOCK_FALLBACK_SHORTCUT = 'CommandOrControl+Shift+L';

let activeSummonShortcut: string | null = null;
let unlockShortcutRegistered = false;

export async function setWindowAlwaysOnTop(alwaysOnTop: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  await getCurrentWindow().setAlwaysOnTop(alwaysOnTop);
}

export async function hideWindowToTray(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('hide_to_tray');
}

export async function summonMainWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('summon_main_window');
}

export async function quitApplication(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('quit_app');
}

export async function setClickThroughLock(
  locked: boolean,
  unlockRect: LogicalRect | null
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('set_click_through_lock', {
    locked,
    unlockRect,
  });
}

export async function updateUnlockButtonRect(rect: LogicalRect): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('update_unlock_button_rect', { rect });
}

export async function registerSummonShortcut(
  shortcut: string,
  onTrigger: () => void
): Promise<{ ok: boolean; error?: string }> {
  if (!isTauriRuntime()) return { ok: true };

  const previous = activeSummonShortcut;
  try {
    if (previous && (await isRegistered(previous))) {
      await unregister(previous);
    }
  } catch (err) {
    console.warn('Failed to unregister previous shortcut:', err);
  }

  try {
    if (await isRegistered(shortcut)) {
      await unregister(shortcut);
    }
    await register(shortcut, (event) => {
      if (event.state === 'Pressed') {
        onTrigger();
      }
    });
    activeSummonShortcut = shortcut;
    return { ok: true };
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    // Restore previous working shortcut if rebinding failed
    if (previous && previous !== shortcut) {
      try {
        await register(previous, (event) => {
          if (event.state === 'Pressed') {
            onTrigger();
          }
        });
        activeSummonShortcut = previous;
      } catch {
        activeSummonShortcut = null;
      }
    }
    return { ok: false, error: message };
  }
}

export async function setUnlockShortcutActive(
  active: boolean,
  onUnlock: () => void
): Promise<void> {
  if (!isTauriRuntime()) return;
  // Avoid colliding if user happened to pick the exact same shortcut for summon
  if (activeSummonShortcut?.toLowerCase() === UNLOCK_FALLBACK_SHORTCUT.toLowerCase()) {
    return;
  }

  try {
    if (active && !unlockShortcutRegistered) {
      if (await isRegistered(UNLOCK_FALLBACK_SHORTCUT)) {
        await unregister(UNLOCK_FALLBACK_SHORTCUT);
      }
      await register(UNLOCK_FALLBACK_SHORTCUT, (event) => {
        if (event.state === 'Pressed') {
          onUnlock();
        }
      });
      unlockShortcutRegistered = true;
    } else if (!active && unlockShortcutRegistered) {
      if (await isRegistered(UNLOCK_FALLBACK_SHORTCUT)) {
        await unregister(UNLOCK_FALLBACK_SHORTCUT);
      }
      unlockShortcutRegistered = false;
    }
  } catch (err) {
    console.warn('Failed to toggle unlock shortcut:', err);
  }
}

export async function cleanupShortcuts(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    if (activeSummonShortcut && (await isRegistered(activeSummonShortcut))) {
      await unregister(activeSummonShortcut);
    }
    activeSummonShortcut = null;
    if (unlockShortcutRegistered && (await isRegistered(UNLOCK_FALLBACK_SHORTCUT))) {
      await unregister(UNLOCK_FALLBACK_SHORTCUT);
    }
    unlockShortcutRegistered = false;
  } catch (err) {
    console.warn('Shortcut cleanup error:', err);
  }
}

export async function subscribeWindowFocus(
  onFocusChange: (focused: boolean) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    const handleFocus = () => onFocusChange(true);
    const handleBlur = () => onFocusChange(false);
    window.addEventListener('focus', handleFocus);
    window.addEventListener('blur', handleBlur);
    return () => {
      window.removeEventListener('focus', handleFocus);
      window.removeEventListener('blur', handleBlur);
    };
  }
  return getCurrentWindow().onFocusChanged(({ payload }) => {
    onFocusChange(payload);
  });
}

export async function watchDataFile(filePath: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke('watch_data_file', { path: filePath });
}

export async function getAgentBridgePaths(): Promise<AgentBridgePaths> {
  if (!isTauriRuntime()) {
    return {
      exePath: 'questnote.exe',
      mcpScriptPath: 'agent/questnote-mcp.mjs',
      cliScriptPath: 'agent/questnote-cli.mjs',
    };
  }
  return invoke<AgentBridgePaths>('get_agent_bridge_paths');
}

export async function loadAgentSessionsJson(): Promise<string> {
  if (!isTauriRuntime()) return JSON.stringify({ version: 1, sessions: [] });
  return invoke<string>('load_agent_sessions');
}

export async function dismissAgentSessionCmd(sessionId: string): Promise<string> {
  if (!isTauriRuntime()) return JSON.stringify({ version: 1, sessions: [] });
  return invoke<string>('dismiss_agent_session', { sessionId });
}

export async function clearDoneAgentSessionsCmd(): Promise<string> {
  if (!isTauriRuntime()) return JSON.stringify({ version: 1, sessions: [] });
  return invoke<string>('clear_done_agent_sessions');
}

export async function setAgentSessionStatusCmd(
  sessionId: string,
  status: string
): Promise<string> {
  if (!isTauriRuntime()) return JSON.stringify({ version: 1, sessions: [] });
  return invoke<string>('set_agent_session_status', { sessionId, status });
}

export async function subscribeAppEvents(handlers: {
  onFocusQuickInput: () => void;
  onLockChanged: (locked: boolean) => void;
  onExternalDataChanged?: (rawJson: string) => void;
  onAgentsChanged?: (rawJson: string) => void;
}): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  const unlisteners: UnlistenFn[] = [];
  unlisteners.push(
    await listen('questnote://focus-quick-input', () => {
      handlers.onFocusQuickInput();
    })
  );
  unlisteners.push(
    await listen<boolean>('questnote://lock-changed', (event) => {
      handlers.onLockChanged(Boolean(event.payload));
    })
  );
  if (handlers.onExternalDataChanged) {
    const handler = handlers.onExternalDataChanged;
    unlisteners.push(
      await listen<string>('questnote://external-data-changed', (event) => {
        if (typeof event.payload === 'string') {
          handler(event.payload);
        }
      })
    );
  }
  if (handlers.onAgentsChanged) {
    const handler = handlers.onAgentsChanged;
    unlisteners.push(
      await listen<string>('questnote://agents-changed', (event) => {
        if (typeof event.payload === 'string') {
          handler(event.payload);
        }
      })
    );
  }
  return () => {
    for (const unlisten of unlisteners) {
      unlisten();
    }
  };
}

export async function pickDirectoryDialog(
  defaultPath?: string | null
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openDialog({
    directory: true,
    multiple: false,
    title: '选择 QuestNote 数据同步目录',
    defaultPath: defaultPath || undefined,
  });
  if (typeof selected === 'string' && selected.trim()) {
    return selected.trim();
  }
  return null;
}

export async function pickImportJsonFile(): Promise<{
  filePath: string;
  content: string;
} | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openDialog({
    directory: false,
    multiple: false,
    title: '选择要导入的 QuestNote JSON 数据文件',
    filters: [{ name: 'QuestNote JSON', extensions: ['json'] }],
  });
  if (typeof selected !== 'string' || !selected.trim()) {
    return null;
  }
  const content = await invoke<string>('read_backup_file', { path: selected.trim() });
  return { filePath: selected.trim(), content };
}

export async function saveExportJsonFile(
  defaultFilename: string,
  content: string
): Promise<string | null> {
  if (!isTauriRuntime()) {
    const blob = new Blob([content], { type: 'application/json;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = defaultFilename;
    a.click();
    URL.revokeObjectURL(url);
    return defaultFilename;
  }
  const selected = await saveDialog({
    title: '导出 QuestNote JSON 备份',
    defaultPath: defaultFilename,
    filters: [{ name: 'QuestNote JSON', extensions: ['json'] }],
  });
  if (typeof selected !== 'string' || !selected.trim()) {
    return null;
  }
  await invoke('write_backup_file', { path: selected.trim(), content });
  return selected.trim();
}

export async function copyToClipboard(text: string): Promise<void> {
  if (isTauriRuntime()) {
    try {
      await writeClipboardText(text);
      return;
    } catch (err) {
      console.warn('Tauri clipboard plugin failed, trying navigator fallback:', err);
    }
  }
  await navigator.clipboard.writeText(text);
}
