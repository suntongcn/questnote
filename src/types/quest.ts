// `'none'` means untagged; otherwise matches a `StatusTagDefinition.id`
export type TaskStatusTag = string;

export interface StatusTagDefinition {
  id: string;
  label: string;
  color: string; // Hex color, e.g. "#38BDF8"
  pulse?: boolean; // Optional animated pulse beacon (e.g. for "AI跑中")
}

export interface Project {
  id: string;
  name: string;
  color: string; // Hex 色值，如 "#6366F1"
  collapsed: boolean; // 项目整体是否折叠
  doneCollapsed: boolean; // 该项目下已完成区域是否折叠
  order: number;
}

export interface Task {
  id: string;
  projectId: string;
  title: string;
  note: string; // 可选多行备注/注意事项（Shift+Enter 录入）
  tag: TaskStatusTag;
  done: boolean;
  order: number; // 待办任务在项目内的优先级顺序（越小越靠前）
  createdAt: string; // "YYYY-MM-DD"
  createdAtTime: string | null; // ISO 时间戳（精确记录添加时间）
  completedAt: string | null; // ISO 时间戳
}

export interface DailyArchive {
  date: string; // "YYYY-MM-DD"
  tasks: Array<{
    projectName: string;
    projectColor: string;
    title: string;
    completedAt: string;
  }>;
}

export type AgentRunStatus = 'running' | 'needs_input' | 'done' | 'error';

export interface AgentSession {
  id: string;
  agent: string;
  workspace: string;
  cwd: string;
  title: string;
  summary: string;
  status: AgentRunStatus;
  taskId: string | null;
  startedAt: string;
  updatedAt: string;
  finishedAt: string | null;
}

export interface AgentBoardData {
  version: number;
  sessions: AgentSession[];
}

export interface AppSettings {
  alwaysOnTop: boolean;
  unfocusedOpacity: number; // 0.3 - 1.0
  globalShortcut: string; // 默认 "CommandOrControl+Shift+Space"
  customDataDir: string | null;
  agentSoundEnabled: boolean; // Agent 完成/待确认轻提示音
  agentNotificationEnabled: boolean; // Agent 完成/待确认系统通知弹窗
}

export interface AppData {
  version: number;
  lastActiveDate: string; // "YYYY-MM-DD"
  statuses: StatusTagDefinition[];
  projects: Project[];
  tasks: Task[];
  archives: DailyArchive[];
  settings: AppSettings;
}

export const PROJECT_COLORS: ReadonlyArray<{ name: string; hex: string }> = [
  { name: '秘银靛蓝', hex: '#6366F1' },
  { name: '翡翠巡林', hex: '#10B981' },
  { name: '琥珀圣光', hex: '#F59E0B' },
  { name: '绯红战意', hex: '#F43F5E' },
  { name: '霜蓝奥术', hex: '#06B6D4' },
  { name: '暗影紫罗兰', hex: '#A855F7' },
  { name: '烈焰余烬', hex: '#F97316' },
  { name: '苍穹冰晶', hex: '#38BDF8' },
];

export const DEFAULT_STATUS_TAGS: ReadonlyArray<StatusTagDefinition> = [
  { id: 'ai_running', label: 'AI跑中', color: '#38BDF8', pulse: true },
  { id: 'review', label: '待验收', color: '#F59E0B', pulse: false },
  { id: 'blocked', label: '阻塞', color: '#F43F5E', pulse: false },
];

export function cloneDefaultStatuses(): StatusTagDefinition[] {
  return DEFAULT_STATUS_TAGS.map((s) => ({ ...s }));
}

export function getStatusBadgeStyle(color: string): Record<string, string> {
  return {
    color,
    borderColor: `${color}59`,
    backgroundColor: `${color}22`,
  };
}
