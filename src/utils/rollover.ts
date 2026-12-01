import type { AppData, DailyArchive } from '../types/quest';

export interface RolloverResult {
  changed: boolean;
  archivedCount: number;
  rolledOverCount: number;
  fromDate: string;
  toDate: string;
}

/**
 * Performs daily rollover when local date advances past `data.lastActiveDate`.
 * - Completed tasks are archived into `archives` (grouped by their completion/active date) and removed from active list.
 * - Incomplete tasks remain active in `data.tasks` (their `createdAt` drives overdue day badges).
 */
export function applyDailyRollover(data: AppData, today: string): RolloverResult {
  const fromDate = data.lastActiveDate;
  if (!fromDate || today <= fromDate) {
    return {
      changed: false,
      archivedCount: 0,
      rolledOverCount: 0,
      fromDate: fromDate || today,
      toDate: today,
    };
  }

  const projectMap = new Map(data.projects.map((p) => [p.id, p]));
  const doneTasks = data.tasks.filter((t) => t.done);
  const pendingTasks = data.tasks.filter((t) => !t.done);

  if (doneTasks.length > 0) {
    const archiveByDate = new Map<string, DailyArchive>();
    for (const existing of data.archives) {
      archiveByDate.set(existing.date, {
        date: existing.date,
        tasks: [...existing.tasks],
      });
    }

    for (const task of doneTasks) {
      const bucketDate = fromDate;
      let bucket = archiveByDate.get(bucketDate);
      if (!bucket) {
        bucket = { date: bucketDate, tasks: [] };
        archiveByDate.set(bucketDate, bucket);
      }
      const proj = projectMap.get(task.projectId);
      bucket.tasks.push({
        projectName: proj?.name ?? '未分类任务',
        projectColor: proj?.color ?? '#6366F1',
        title: task.title,
        completedAt: task.completedAt ?? new Date().toISOString(),
      });
    }

    data.archives = Array.from(archiveByDate.values()).sort((a, b) =>
      b.date.localeCompare(a.date)
    );
  }

  data.tasks = pendingTasks;
  data.lastActiveDate = today;

  return {
    changed: true,
    archivedCount: doneTasks.length,
    rolledOverCount: pendingTasks.length,
    fromDate,
    toDate: today,
  };
}
