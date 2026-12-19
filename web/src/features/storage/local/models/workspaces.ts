import type { CleanupItem } from '../../types/cleanup';
import type { RunnerUsage } from '../types/local-storage';

export function workspaceItems(runner: RunnerUsage): CleanupItem[] {
  if (!runner.stopped) return [];
  const items: CleanupItem[] = [];
  for (const { id, repository, bytes } of runner.projects ?? []) {
    if (id && repository) {
      const name = runner.name + ' (#' + runner.id + ') · ' + repository;
      items.push({ id, name, bytes, kind: 'workspace' });
    }
  }
  return items;
}
