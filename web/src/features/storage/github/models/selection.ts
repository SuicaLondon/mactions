import type { CleanupItem } from '../../types/cleanup';
import type { StorageEntry } from '../types/items';

export interface GitHubSelection {
  selected: ReadonlyMap<string, CleanupItem>;
  select: (items: CleanupItem[], checked: boolean) => void;
}

export function cleanupItem(
  repository: string,
  title: 'Artifacts' | 'Caches',
  entry: StorageEntry,
): CleanupItem {
  let label = 'Artifact';
  let kind = 'artifact';
  if (title === 'Caches') {
    label = 'Cache';
    kind = 'cache';
  }
  let name = `${repository} · ${label} #${entry.id} · ${entry.name}`;
  if (entry.ref) name += ' · ' + entry.ref;
  return { name, repository, kind, id: entry.id, bytes: entry.bytes };
}
