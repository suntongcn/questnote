#!/usr/bin/env node
import readline from 'node:readline';
import {
  opAddTask,
  opBatchAddTasks,
  opCompleteTask,
  opCreateProject,
  opDeleteTask,
  opGetDailyReport,
  opListArchives,
  opListProjects,
  opListStatuses,
  opListTasks,
  opManageStatus,
  opUpdateTask,
} from './questnote-core.mjs';

const SERVER_INFO = {
  name: 'questnote-mcp',
  version: '0.1.0',
};

const SUPPORTED_PROTOCOL_VERSIONS = new Set(['2024-11-05', '2025-03-26', '2025-06-18']);
const DEFAULT_PROTOCOL_VERSION = '2025-03-26';

const TOOLS = [
  {
    name: 'list_projects',
    description:
      'List all QuestNote projects with their theme color, display order, and pending/completed task counts.',
    inputSchema: {
      type: 'object',
      properties: {},
      additionalProperties: false,
    },
  },
  {
    name: 'create_project',
    description: 'Create a new QuestNote project group (Main Quest / Side Quest category).',
    inputSchema: {
      type: 'object',
      properties: {
        name: { type: 'string', description: 'Project name (e.g. "后端重构" or "AI 协作支线").' },
        color: {
          type: 'string',
          description: 'Optional hex color string like "#6366F1". Auto-assigned if omitted.',
        },
      },
      required: ['name'],
      additionalProperties: false,
    },
  },
  {
    name: 'list_tasks',
    description:
      'List tasks in QuestNote. Supports filtering by project name/ID, completion status, AI collaboration status tag, or keyword.',
    inputSchema: {
      type: 'object',
      properties: {
        project: {
          type: 'string',
          description: 'Optional project name (fuzzy match) or project ID.',
        },
        status: {
          type: 'string',
          enum: ['pending', 'done', 'all'],
          description: 'Filter by completion status. Defaults to "pending".',
        },
        tag: {
          type: 'string',
          description:
            'Optional status tag ID or label (e.g. "ai_running", "待验收", or any user-defined custom status).',
        },
        query: {
          type: 'string',
          description: 'Optional keyword to search in task titles.',
        },
      },
      additionalProperties: false,
    },
  },
  {
    name: 'add_task',
    description:
      'Add a new task to QuestNote. Changes immediately appear in the desktop HUD panel.',
    inputSchema: {
      type: 'object',
      properties: {
        title: { type: 'string', description: 'Task title/content.' },
        project: {
          type: 'string',
          description: 'Optional target project name (fuzzy match) or ID. Defaults to the first project.',
        },
        tag: {
          type: 'string',
          description:
            'Optional status tag ID or label (e.g. "none", "ai_running", "待验收", or any custom status).',
        },
        createProjectIfMissing: {
          type: 'boolean',
          description: 'If true and `project` does not exist yet, create it automatically.',
        },
      },
      required: ['title'],
      additionalProperties: false,
    },
  },
  {
    name: 'batch_add_tasks',
    description:
      'Add multiple tasks at once (ideal when the user shares a whole todo list with the AI).',
    inputSchema: {
      type: 'object',
      properties: {
        tasks: {
          type: 'array',
          description: 'Array of tasks to create.',
          items: {
            type: 'object',
            properties: {
              title: { type: 'string' },
              project: { type: 'string' },
              tag: {
                type: 'string',
                description: 'Status tag ID or custom label.',
              },
            },
            required: ['title'],
            additionalProperties: false,
          },
        },
        createProjectIfMissing: {
          type: 'boolean',
          description: 'Whether to auto-create missing projects referenced in items (default true).',
        },
      },
      required: ['tasks'],
      additionalProperties: false,
    },
  },
  {
    name: 'update_task',
    description:
      'Update a task title, change its AI collaboration status tag (e.g. set to ai_running, review, blocked), or move it to another project.',
    inputSchema: {
      type: 'object',
      properties: {
        taskId: { type: 'string', description: 'Exact task ID (preferred when known).' },
        query: {
          type: 'string',
          description: 'Fuzzy keyword to locate the task if taskId is not known.',
        },
        title: { type: 'string', description: 'New task title.' },
        tag: {
          type: 'string',
          description: 'New status tag ID, custom status label, or "none" to clear.',
        },
        project: {
          type: 'string',
          description: 'Target project name or ID to move the task into.',
        },
      },
      additionalProperties: false,
    },
  },
  {
    name: 'complete_task',
    description:
      'Mark a task as completed (triggers the 250ms RPG strikethrough animation on the desktop HUD) or reopen it with done=false.',
    inputSchema: {
      type: 'object',
      properties: {
        taskId: { type: 'string', description: 'Exact task ID.' },
        query: {
          type: 'string',
          description: 'Fuzzy keyword matching the task title if taskId is not provided.',
        },
        done: {
          type: 'boolean',
          description: 'True to complete (default), false to reopen back to pending.',
        },
      },
      additionalProperties: false,
    },
  },
  {
    name: 'delete_task',
    description: 'Permanently delete a task by taskId or unique title keyword.',
    inputSchema: {
      type: 'object',
      properties: {
        taskId: { type: 'string', description: 'Exact task ID.' },
        query: {
          type: 'string',
          description: 'Keyword to identify the task if taskId is omitted.',
        },
      },
      additionalProperties: false,
    },
  },
  {
    name: 'get_daily_report',
    description:
      'Generate the grouped Markdown daily work report for today (default) or a specific archived date (YYYY-MM-DD).',
    inputSchema: {
      type: 'object',
      properties: {
        date: {
          type: 'string',
          description: 'Optional date in YYYY-MM-DD format. Defaults to today.',
        },
      },
      additionalProperties: false,
    },
  },
  {
    name: 'list_archives',
    description: 'List available historical archive dates and how many tasks were completed on each date.',
    inputSchema: {
      type: 'object',
      properties: {},
      additionalProperties: false,
    },
  },
  {
    name: 'list_statuses',
    description: 'List all configured custom task status definitions (id, label, color, pulse).',
    inputSchema: {
      type: 'object',
      properties: {},
      additionalProperties: false,
    },
  },
  {
    name: 'manage_status',
    description:
      'Create, update, or delete custom task status definitions (synced live with desktop QuestNote HUD).',
    inputSchema: {
      type: 'object',
      properties: {
        action: {
          type: 'string',
          enum: ['add', 'update', 'delete'],
          description: 'Action to perform on custom statuses.',
        },
        id: { type: 'string', description: 'Status ID (for update/delete, or custom id on add).' },
        label: { type: 'string', description: 'Display name of the status (e.g. "联调中").' },
        color: { type: 'string', description: 'Hex color like "#A855F7".' },
        pulse: { type: 'boolean', description: 'Enable pulsing dot animation on HUD.' },
      },
      required: ['action'],
      additionalProperties: false,
    },
  },
];

const RESOURCES = [
  {
    uri: 'questnote://state',
    name: 'QuestNote Active State',
    description: 'Current projects and active tasks in QuestNote as JSON.',
    mimeType: 'application/json',
  },
  {
    uri: 'questnote://report/today',
    name: 'Today Markdown Daily Report',
    description: "Today's completed tasks formatted as a Markdown daily report.",
    mimeType: 'text/markdown',
  },
];

function sendJson(obj) {
  process.stdout.write(`${JSON.stringify(obj)}\n`);
}

function sendResult(id, result) {
  sendJson({ jsonrpc: '2.0', id, result });
}

function sendError(id, code, message, data) {
  const error = { code, message };
  if (data !== undefined) error.data = data;
  sendJson({ jsonrpc: '2.0', id, error });
}

function handleToolCall(name, args = {}) {
  switch (name) {
    case 'list_projects':
      return opListProjects();
    case 'create_project':
      return opCreateProject(args);
    case 'list_tasks':
      return opListTasks(args);
    case 'add_task':
      return opAddTask(args);
    case 'batch_add_tasks':
      return opBatchAddTasks(args);
    case 'update_task':
      return opUpdateTask(args);
    case 'complete_task':
      return opCompleteTask(args);
    case 'delete_task':
      return opDeleteTask(args);
    case 'get_daily_report':
      return opGetDailyReport(args);
    case 'list_archives':
      return opListArchives();
    case 'list_statuses':
      return opListStatuses();
    case 'manage_status':
      return opManageStatus(args);
    default:
      throw new Error(`Unknown tool: ${name}`);
  }
}

function handleMessage(msg) {
  if (!msg || typeof msg !== 'object') return;
  const { id, method, params } = msg;

  // Notifications have no `id`
  if (id === undefined || id === null) {
    return;
  }

  try {
    switch (method) {
      case 'initialize': {
        const clientVersion = params?.protocolVersion;
        const protocolVersion = SUPPORTED_PROTOCOL_VERSIONS.has(clientVersion)
          ? clientVersion
          : DEFAULT_PROTOCOL_VERSION;
        sendResult(id, {
          protocolVersion,
          capabilities: {
            tools: { listChanged: false },
            resources: { subscribe: false, listChanged: false },
          },
          serverInfo: SERVER_INFO,
          instructions:
            'QuestNote is a desktop RPG Quest Tracker task list. Use list_tasks / list_projects to inspect current todos, add_task / batch_add_tasks to add todos, update_task to switch AI status tags (ai_running / review / blocked), complete_task to check off finished quests (animates live on desktop), and get_daily_report for Markdown reports.',
        });
        return;
      }

      case 'ping': {
        sendResult(id, {});
        return;
      }

      case 'tools/list': {
        sendResult(id, { tools: TOOLS });
        return;
      }

      case 'tools/call': {
        const toolName = params?.name;
        const toolArgs = params?.arguments ?? {};
        try {
          const payload = handleToolCall(toolName, toolArgs);
          sendResult(id, {
            content: [
              {
                type: 'text',
                text: JSON.stringify(payload, null, 2),
              },
            ],
            isError: false,
          });
        } catch (err) {
          sendResult(id, {
            content: [
              {
                type: 'text',
                text: `Error: ${err instanceof Error ? err.message : String(err)}`,
              },
            ],
            isError: true,
          });
        }
        return;
      }

      case 'resources/list': {
        sendResult(id, { resources: RESOURCES });
        return;
      }

      case 'resources/read': {
        const uri = params?.uri;
        if (uri === 'questnote://state') {
          const state = {
            ...opListProjects(),
            tasks: opListTasks({ status: 'all' }).tasks,
          };
          sendResult(id, {
            contents: [
              {
                uri,
                mimeType: 'application/json',
                text: JSON.stringify(state, null, 2),
              },
            ],
          });
          return;
        }
        if (uri === 'questnote://report/today') {
          const report = opGetDailyReport();
          sendResult(id, {
            contents: [
              {
                uri,
                mimeType: 'text/markdown',
                text: report.markdown,
              },
            ],
          });
          return;
        }
        sendError(id, -32002, `Resource not found: ${uri}`);
        return;
      }

      default:
        sendError(id, -32601, `Method not found: ${method}`);
    }
  } catch (err) {
    sendError(id, -32603, err instanceof Error ? err.message : String(err));
  }
}

const rl = readline.createInterface({
  input: process.stdin,
  crlfDelay: Infinity,
});

rl.on('line', (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  try {
    const msg = JSON.parse(trimmed);
    handleMessage(msg);
  } catch (err) {
    process.stderr.write(`[questnote-mcp] Invalid JSON input: ${err.message}\n`);
  }
});
