export interface ReportTaskItem {
  projectName: string;
  projectColor?: string;
  title: string;
  completedAt?: string | null;
}

/**
 * Generates the exact Markdown daily report specified in PRD Section 3.4:
 *
 * ### 2026-11-30 工作日报
 * **项目 A**
 * - [x] 完成接口联调与单测
 * **项目 B**
 * - [x] 验收 AI 生成的前端页面
 */
export function generateMarkdownReport(date: string, items: ReportTaskItem[]): string {
  const lines: string[] = [`### ${date} 工作日报`];
  if (items.length === 0) {
    lines.push('- 今日暂无已完成任务');
    return lines.join('\n');
  }

  const grouped = new Map<string, string[]>();
  for (const item of items) {
    const key = item.projectName || '未分类项目';
    const list = grouped.get(key);
    if (list) {
      list.push(item.title);
    } else {
      grouped.set(key, [item.title]);
    }
  }

  for (const [projectName, titles] of grouped.entries()) {
    lines.push(`**${projectName}**`);
    for (const title of titles) {
      lines.push(`- [x] ${title}`);
    }
  }

  return lines.join('\n');
}
