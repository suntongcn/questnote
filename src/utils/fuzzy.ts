import type { Project } from '../types/quest';

export interface FuzzyProjectMatch {
  project: Project;
  score: number;
}

/**
 * Fuzzy score for Chinese/English project names:
 * Exact > startsWith > substring > ordered subsequence.
 */
export function scoreProjectMatch(projectName: string, query: string): number {
  const q = query.trim().toLowerCase();
  const name = projectName.trim().toLowerCase();
  if (!q) return 1;
  if (name === q) return 1000;
  if (name.startsWith(q)) return 600 - (name.length - q.length);
  const idx = name.indexOf(q);
  if (idx !== -1) return 350 - idx * 5 - (name.length - q.length);

  // Subsequence match
  let qi = 0;
  let gapPenalty = 0;
  for (let ni = 0; ni < name.length && qi < q.length; ni++) {
    if (name[ni] === q[qi]) {
      qi++;
    } else if (qi > 0) {
      gapPenalty++;
    }
  }
  if (qi === q.length) {
    return Math.max(10, 180 - gapPenalty * 4);
  }
  return 0;
}

export function searchProjects(projects: Project[], query: string): FuzzyProjectMatch[] {
  const sorted = [...projects].sort((a, b) => a.order - b.order);
  const q = query.trim();
  if (!q) {
    return sorted.map((project, idx) => ({ project, score: 100 - idx }));
  }
  return sorted
    .map((project) => ({ project, score: scoreProjectMatch(project.name, q) }))
    .filter((item) => item.score > 0)
    .sort((a, b) => b.score - a.score || a.project.order - b.project.order);
}

export interface ParsedQuickInput {
  isMentioning: boolean; // True while actively typing `@query` without trailing space
  mentionQuery: string;
  matchedProject: Project | null;
  cleanTitle: string;
  cleanNote: string;
}

export function splitTitleAndNote(raw: string): { title: string; note: string } {
  const normalized = raw.replace(/\r\n/g, '\n').replace(/\r/g, '\n');
  const lines = normalized.split('\n');
  const firstNonEmptyIdx = lines.findIndex((l) => l.trim().length > 0);
  if (firstNonEmptyIdx === -1) {
    return { title: '', note: '' };
  }
  const title = lines[firstNonEmptyIdx].trim();
  const restLines = lines.slice(firstNonEmptyIdx + 1);
  // Trim leading/trailing blank lines in note while preserving internal line breaks
  while (restLines.length > 0 && restLines[0].trim() === '') restLines.shift();
  while (restLines.length > 0 && restLines[restLines.length - 1].trim() === '') {
    restLines.pop();
  }
  return {
    title,
    note: restLines.join('\n'),
  };
}

/**
 * Parses quick input supporting `@项目名 任务内容` + multiline Shift+Enter notes.
 */
export function parseQuickInput(raw: string, projects: Project[]): ParsedQuickInput {
  const normalized = raw.replace(/\r\n/g, '\n').replace(/\r/g, '\n');
  const trimmedStart = normalized.replace(/^[ \t]+/, '');
  if (!trimmedStart.startsWith('@')) {
    const { title, note } = splitTitleAndNote(normalized);
    return {
      isMentioning: false,
      mentionQuery: '',
      matchedProject: null,
      cleanTitle: title,
      cleanNote: note,
    };
  }

  // Case 1: `@query` without any whitespace yet -> actively selecting project from dropdown
  const firstSpace = trimmedStart.search(/\s/);
  if (firstSpace === -1) {
    const query = trimmedStart.slice(1);
    const matches = searchProjects(projects, query);
    return {
      isMentioning: true,
      mentionQuery: query,
      matchedProject: matches[0]?.project ?? null,
      cleanTitle: '',
      cleanNote: '',
    };
  }

  // Case 2: `@token rest...` -> try longest exact project name match first
  const afterAt = trimmedStart.slice(1);
  const byLongestName = [...projects].sort((a, b) => b.name.length - a.name.length);
  for (const proj of byLongestName) {
    const lowerAfter = afterAt.toLowerCase();
    const lowerName = proj.name.toLowerCase();
    if (
      lowerAfter.startsWith(lowerName) &&
      (afterAt.length === proj.name.length || /\s/.test(afterAt[proj.name.length]))
    ) {
      const { title, note } = splitTitleAndNote(afterAt.slice(proj.name.length));
      return {
        isMentioning: false,
        mentionQuery: proj.name,
        matchedProject: proj,
        cleanTitle: title,
        cleanNote: note,
      };
    }
  }

  // Fallback: single-word fuzzy match before first whitespace
  const token = trimmedStart.slice(1, firstSpace);
  const rest = trimmedStart.slice(firstSpace + 1);
  const matches = searchProjects(projects, token);
  if (matches.length > 0 && token.length > 0) {
    const { title, note } = splitTitleAndNote(rest);
    return {
      isMentioning: false,
      mentionQuery: token,
      matchedProject: matches[0].project,
      cleanTitle: title,
      cleanNote: note,
    };
  }

  const { title, note } = splitTitleAndNote(normalized);
  return {
    isMentioning: false,
    mentionQuery: token,
    matchedProject: null,
    cleanTitle: title,
    cleanNote: note,
  };
}
