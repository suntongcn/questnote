import { onBeforeUnmount, reactive, type Ref } from 'vue';

export type DragPosition = 'before' | 'after';

export interface ProjectDropTarget {
  projectId: string;
  position: DragPosition;
}

export interface TaskDropTarget {
  projectId: string;
  taskId: string | null;
  position: DragPosition;
}

export interface PointerDragCallbacks {
  onDropProject: (sourceId: string, targetId: string, position: DragPosition) => void;
  onDropTask: (
    sourceTaskId: string,
    targetProjectId: string,
    targetTaskId: string | null,
    position: DragPosition
  ) => void;
}

const DRAG_THRESHOLD_PX = 6;
const EDGE_SCROLL_ZONE_PX = 38;
const EDGE_SCROLL_SPEED = 7;

export function usePointerDrag(
  scrollContainerRef: Ref<HTMLElement | null>,
  callbacks: PointerDragCallbacks
) {
  const state = reactive({
    active: false,
    kind: null as 'project' | 'task' | null,
    sourceId: null as string | null,
    sourceLabel: '',
    sourceColor: '#6366F1',
    pointerX: 0,
    pointerY: 0,
    dropProject: null as ProjectDropTarget | null,
    dropTask: null as TaskDropTarget | null,
    justDragged: false,
  });

  let pendingStart: {
    kind: 'project' | 'task';
    id: string;
    label: string;
    color: string;
    startX: number;
    startY: number;
  } | null = null;

  let rafId: number | null = null;
  let justDraggedTimer: ReturnType<typeof setTimeout> | null = null;

  function stopAutoScroll() {
    if (rafId !== null) {
      cancelAnimationFrame(rafId);
      rafId = null;
    }
  }

  function runAutoScroll() {
    if (!state.active) {
      rafId = null;
      return;
    }
    const container = scrollContainerRef.value;
    if (container) {
      const rect = container.getBoundingClientRect();
      if (state.pointerY < rect.top + EDGE_SCROLL_ZONE_PX) {
        container.scrollTop -= EDGE_SCROLL_SPEED;
        computeDropTarget(state.pointerY);
      } else if (state.pointerY > rect.bottom - EDGE_SCROLL_ZONE_PX) {
        container.scrollTop += EDGE_SCROLL_SPEED;
        computeDropTarget(state.pointerY);
      }
    }
    rafId = requestAnimationFrame(runAutoScroll);
  }

  function computeDropTarget(clientY: number) {
    const container = scrollContainerRef.value;
    if (!container || !state.sourceId) return;

    if (state.kind === 'project') {
      const els = Array.from(
        container.querySelectorAll<HTMLElement>('[data-qn-project]')
      );
      let best: ProjectDropTarget | null = null;
      let bestDist = Number.POSITIVE_INFINITY;

      for (const el of els) {
        const pid = el.dataset.qnProject;
        if (!pid) continue;
        const r = el.getBoundingClientRect();
        const midY = r.top + r.height / 2;
        const dist = Math.abs(clientY - midY);
        if (dist < bestDist) {
          bestDist = dist;
          best = {
            projectId: pid,
            position: clientY < midY ? 'before' : 'after',
          };
        }
      }

      if (best && best.projectId === state.sourceId) {
        state.dropProject = null;
      } else {
        state.dropProject = best;
      }
      state.dropTask = null;
      return;
    }

    if (state.kind === 'task') {
      const projectEls = Array.from(
        container.querySelectorAll<HTMLElement>('[data-qn-project]')
      );

      // Find which project card the pointer is over (or closest to vertically)
      let hoveredProject: HTMLElement | null = null;
      let closestProjDist = Number.POSITIVE_INFINITY;
      for (const pel of projectEls) {
        const r = pel.getBoundingClientRect();
        if (clientY >= r.top && clientY <= r.bottom) {
          hoveredProject = pel;
          break;
        }
        const dist = clientY < r.top ? r.top - clientY : clientY - r.bottom;
        if (dist < closestProjDist) {
          closestProjDist = dist;
          hoveredProject = pel;
        }
      }

      if (!hoveredProject || !hoveredProject.dataset.qnProject) {
        state.dropTask = null;
        return;
      }

      const targetProjectId = hoveredProject.dataset.qnProject;
      const taskEls = Array.from(
        hoveredProject.querySelectorAll<HTMLElement>('[data-qn-pending-task]')
      );

      if (taskEls.length === 0) {
        state.dropTask = {
          projectId: targetProjectId,
          taskId: null,
          position: 'after',
        };
        state.dropProject = null;
        return;
      }

      let bestTask: { id: string; position: DragPosition } | null = null;
      let bestDist = Number.POSITIVE_INFINITY;
      for (const tel of taskEls) {
        const tid = tel.dataset.qnPendingTask;
        if (!tid) continue;
        const r = tel.getBoundingClientRect();
        const midY = r.top + r.height / 2;
        const dist = Math.abs(clientY - midY);
        if (dist < bestDist) {
          bestDist = dist;
          bestTask = {
            id: tid,
            position: clientY < midY ? 'before' : 'after',
          };
        }
      }

      if (bestTask && bestTask.id === state.sourceId) {
        state.dropTask = null;
      } else if (bestTask) {
        state.dropTask = {
          projectId: targetProjectId,
          taskId: bestTask.id,
          position: bestTask.position,
        };
      } else {
        state.dropTask = {
          projectId: targetProjectId,
          taskId: null,
          position: 'after',
        };
      }
      state.dropProject = null;
    }
  }

  function handlePointerMove(event: PointerEvent) {
    if (!pendingStart && !state.active) return;

    if (!state.active && pendingStart) {
      const dist = Math.hypot(
        event.clientX - pendingStart.startX,
        event.clientY - pendingStart.startY
      );
      if (dist < DRAG_THRESHOLD_PX) return;

      // Promote to active drag
      state.active = true;
      state.kind = pendingStart.kind;
      state.sourceId = pendingStart.id;
      state.sourceLabel = pendingStart.label;
      state.sourceColor = pendingStart.color;
      state.pointerX = event.clientX;
      state.pointerY = event.clientY;
      document.body.style.cursor = 'grabbing';
      computeDropTarget(event.clientY);
      rafId = requestAnimationFrame(runAutoScroll);
      return;
    }

    state.pointerX = event.clientX;
    state.pointerY = event.clientY;
    computeDropTarget(event.clientY);
  }

  function finishDrag(commit: boolean) {
    const wasActive = state.active;
    const kind = state.kind;
    const sourceId = state.sourceId;
    const dropProj = state.dropProject;
    const dropTask = state.dropTask;

    pendingStart = null;
    state.active = false;
    state.kind = null;
    state.sourceId = null;
    state.sourceLabel = '';
    state.dropProject = null;
    state.dropTask = null;
    document.body.style.cursor = '';
    stopAutoScroll();
    detachWindowListeners();

    if (wasActive) {
      state.justDragged = true;
      if (justDraggedTimer) clearTimeout(justDraggedTimer);
      justDraggedTimer = setTimeout(() => {
        state.justDragged = false;
      }, 120);

      if (commit && sourceId) {
        if (kind === 'project' && dropProj && dropProj.projectId !== sourceId) {
          callbacks.onDropProject(sourceId, dropProj.projectId, dropProj.position);
        } else if (kind === 'task' && dropTask) {
          callbacks.onDropTask(
            sourceId,
            dropTask.projectId,
            dropTask.taskId,
            dropTask.position
          );
        }
      }
    }
  }

  function handlePointerUp() {
    finishDrag(true);
  }

  function handlePointerCancel() {
    finishDrag(false);
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      finishDrag(false);
    }
  }

  function attachWindowListeners() {
    window.addEventListener('pointermove', handlePointerMove, { passive: true });
    window.addEventListener('pointerup', handlePointerUp);
    window.addEventListener('pointercancel', handlePointerCancel);
    window.addEventListener('keydown', handleKeydown);
  }

  function detachWindowListeners() {
    window.removeEventListener('pointermove', handlePointerMove);
    window.removeEventListener('pointerup', handlePointerUp);
    window.removeEventListener('pointercancel', handlePointerCancel);
    window.removeEventListener('keydown', handleKeydown);
  }

  function beginDrag(
    event: PointerEvent,
    payload: { kind: 'project' | 'task'; id: string; label: string; color: string }
  ) {
    // Only primary (left) mouse button
    if (event.button !== 0) return;
    pendingStart = {
      ...payload,
      startX: event.clientX,
      startY: event.clientY,
    };
    attachWindowListeners();
  }

  onBeforeUnmount(() => {
    finishDrag(false);
    if (justDraggedTimer) clearTimeout(justDraggedTimer);
  });

  return {
    state,
    beginDrag,
    cancelDrag: () => finishDrag(false),
  };
}
