import type { TickTickProject, TickTickTask } from "../types";

/**
 * Returns TickTick tasks eligible for assignment in Timeline / Timer pickers:
 * - Must be open (`status === 0`; excludes completed `2` and abandoned `-1`).
 * - Must not belong to a closed project when open projects are loaded.
 * - Must not be a subtask of a cached parent task that is already completed/closed.
 */
export function getAssignableOpenTasks(
  tasks: TickTickTask[],
  projects: TickTickProject[],
): TickTickTask[] {
  const openProjectIds = new Set(projects.filter((p) => !p.closed).map((p) => p.id));
  const taskMap = new Map(tasks.map((t) => [t.id, t]));
  const hasProjectList = openProjectIds.size > 0;

  return tasks.filter((task) => {
    if (task.status !== 0) return false;
    if (hasProjectList && !openProjectIds.has(task.projectId)) return false;

    let currentParentId = task.parentId;
    const visited = new Set<string>([task.id]);
    while (currentParentId && !visited.has(currentParentId)) {
      visited.add(currentParentId);
      const parent = taskMap.get(currentParentId);
      if (!parent) break;
      if (parent.status !== 0) return false;
      currentParentId = parent.parentId;
    }

    return true;
  });
}
