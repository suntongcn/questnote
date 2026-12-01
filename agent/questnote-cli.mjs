#!/usr/bin/env node
import {
  opAddTask,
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
  resolveDataLocation,
} from './questnote-core.mjs';

const BOOLEAN_FLAGS = new Set([
  'create-project',
  'pulse',
  'json',
  'all',
  'done',
  'undo',
  'help',
]);

function parseArgs(argv) {
  const positional = [];
  const flags = {};
  for (let i = 0; i < argv.length; i++) {
    const token = argv[i];
    if (token.startsWith('--')) {
      const eqIdx = token.indexOf('=');
      if (eqIdx !== -1) {
        flags[token.slice(2, eqIdx)] = token.slice(eqIdx + 1);
        continue;
      }
      const key = token.slice(2);
      const next = argv[i + 1];
      if (BOOLEAN_FLAGS.has(key) || !next || next.startsWith('-')) {
        flags[key] = true;
      } else {
        flags[key] = next;
        i++;
      }
    } else if (token.startsWith('-') && token.length === 2) {
      const map = { p: 'project', t: 'tag', j: 'json', a: 'all', d: 'done', u: 'undo', h: 'help' };
      const key = map[token[1]] || token[1];
      const next = argv[i + 1];
      if (BOOLEAN_FLAGS.has(key) || !next || next.startsWith('-')) {
        flags[key] = true;
      } else {
        flags[key] = next;
        i++;
      }
    } else {
      positional.push(token);
    }
  }
  return { positional, flags };
}

function printHelp() {
  console.log(`QuestNote CLI — 供用户或 AI Agent (Codex / Claude Code / Antigravity) 直接操控任务

用法:
  node agent/questnote-cli.mjs <command> [options]

命令:
  list [--all|--done] [-p <项目>] [-t <tag>] [--json]   查看任务列表（默认只看待办）
  add "<任务内容>" [-p <项目>] [-t <tag>] [--create-project]  新增任务
  done "<任务ID或关键词>" [--undo]                       勾选完成任务（--undo 撤销）
  tag "<任务ID或关键词>" <状态ID或中文名称|none>          修改任务状态（支持自定义状态）
  edit "<任务ID或关键词>" [--title "<新标题>"] [-p <目标项目>] 编辑或移动任务
  delete "<任务ID或关键词>"                              删除任务
  projects [add "<项目名>" [--color "#6366F1"]]          查看或新建项目分组
  statuses [add "<状态名>" [--color "#A855F7"] [--pulse] | delete "<状态>"] 管理自定义状态
  report [YYYY-MM-DD]                                   输出 Markdown 工作日报
  archives                                              查看历史归档日期列表
  path                                                  打印当前 questnote-data.json 路径`);
}

function main() {
  const { positional, flags } = parseArgs(process.argv.slice(2));
  const cmd = positional[0];
  const asJson = Boolean(flags.json);

  if (!cmd || cmd === 'help' || flags.help) {
    printHelp();
    return;
  }

  switch (cmd) {
    case 'path': {
      const loc = resolveDataLocation();
      console.log(asJson ? JSON.stringify(loc, null, 2) : loc.dataPath);
      return;
    }

    case 'projects': {
      if (positional[1] === 'add') {
        const res = opCreateProject({ name: positional[2], color: flags.color });
        console.log(asJson ? JSON.stringify(res, null, 2) : res.message);
        return;
      }
      const res = opListProjects();
      if (asJson) {
        console.log(JSON.stringify(res, null, 2));
        return;
      }
      for (const p of res.projects) {
        console.log(`• ${p.name} (${p.doneCount}/${p.totalCount})  [${p.id}] ${p.color}`);
      }
      return;
    }

    case 'statuses': {
      if (positional[1] === 'add') {
        const res = opManageStatus({
          action: 'add',
          label: positional[2],
          color: flags.color,
          pulse: Boolean(flags.pulse),
        });
        console.log(asJson ? JSON.stringify(res, null, 2) : res.message);
        return;
      }
      if (positional[1] === 'delete') {
        const res = opManageStatus({
          action: 'delete',
          label: positional[2],
        });
        console.log(asJson ? JSON.stringify(res, null, 2) : res.message);
        return;
      }
      const res = opListStatuses();
      if (asJson) {
        console.log(JSON.stringify(res, null, 2));
        return;
      }
      for (const s of res.statuses) {
        console.log(`• ${s.label}  [${s.id}] ${s.color}${s.pulse ? ' (pulse)' : ''}`);
      }
      return;
    }

    case 'list': {
      const status = flags.all ? 'all' : flags.done ? 'done' : 'pending';
      const res = opListTasks({
        project: flags.project,
        status,
        tag: flags.tag,
        query: positional[1],
      });
      if (asJson) {
        console.log(JSON.stringify(res, null, 2));
        return;
      }
      if (res.tasks.length === 0) {
        console.log(res.warning || '暂无匹配任务');
        return;
      }
      for (const t of res.tasks) {
        const box = t.done ? '[x]' : '[ ]';
        const tag = t.tag && t.tag !== 'none' ? ` [${t.tagLabel || t.tag}]` : '';
        const overdue = t.overdueDays > 0 ? ` (已延期${t.overdueDays}天)` : '';
        console.log(`${box} [${t.projectName}] ${t.title}${tag}${overdue}  (${t.id})`);
      }
      return;
    }

    case 'add': {
      const title = positional.slice(1).join(' ').trim();
      const res = opAddTask({
        title,
        project: flags.project,
        tag: flags.tag || 'none',
        createProjectIfMissing: Boolean(flags['create-project']),
      });
      console.log(asJson ? JSON.stringify(res, null, 2) : `${res.message} (${res.task.id})`);
      return;
    }

    case 'done': {
      const target = positional.slice(1).join(' ').trim();
      const res = opCompleteTask({
        taskId: target.startsWith('task_') ? target : undefined,
        query: target,
        done: !flags.undo,
      });
      if (asJson) {
        console.log(JSON.stringify(res, null, 2));
      } else if (res.ambiguous) {
        console.log(res.message);
        for (const c of res.candidates) console.log(`  - ${c.id}: ${c.title}`);
        process.exitCode = 2;
      } else {
        console.log(res.message);
      }
      return;
    }

    case 'tag': {
      const target = positional[1];
      const tag = positional[2] || flags.tag;
      const res = opUpdateTask({
        taskId: target?.startsWith('task_') ? target : undefined,
        query: target,
        tag,
      });
      console.log(asJson ? JSON.stringify(res, null, 2) : res.message);
      return;
    }

    case 'edit': {
      const target = positional[1];
      const res = opUpdateTask({
        taskId: target?.startsWith('task_') ? target : undefined,
        query: target,
        title: flags.title,
        tag: flags.tag,
        project: flags.project,
      });
      console.log(asJson ? JSON.stringify(res, null, 2) : res.message);
      return;
    }

    case 'delete': {
      const target = positional.slice(1).join(' ').trim();
      const res = opDeleteTask({
        taskId: target.startsWith('task_') ? target : undefined,
        query: target,
      });
      console.log(asJson ? JSON.stringify(res, null, 2) : res.message);
      return;
    }

    case 'report': {
      const res = opGetDailyReport({ date: positional[1] });
      console.log(asJson ? JSON.stringify(res, null, 2) : res.markdown);
      return;
    }

    case 'archives': {
      const res = opListArchives();
      if (asJson) {
        console.log(JSON.stringify(res, null, 2));
        return;
      }
      console.log(`今日 (${res.today}): 已完成 ${res.todayDoneCount} 项`);
      for (const a of res.archives) {
        console.log(`• ${a.date}: ${a.count} 项`);
      }
      return;
    }

    default:
      console.error(`未知命令: ${cmd}`);
      printHelp();
      process.exitCode = 1;
  }
}

try {
  main();
} catch (err) {
  console.error(`错误: ${err instanceof Error ? err.message : String(err)}`);
  process.exitCode = 1;
}
