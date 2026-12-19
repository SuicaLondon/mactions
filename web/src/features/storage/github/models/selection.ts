import type { CleanupItem } from '../../types/cleanup';
import type { StorageEntry } from '../types/items';

export const resourceLabels = {
  artifact: { title: 'Artifacts', label: 'Artifact', dateLabel: 'Created' },
  cache: { title: 'Caches', label: 'Cache', dateLabel: 'Last accessed' },
};

export type ResourceKind = keyof typeof resourceLabels;

export interface GitHubSelection {
  selected: ReadonlyMap<string, CleanupItem>;
  select: (items: CleanupItem[], checked: boolean) => void;
}

export function cleanupItem(
  repository: string,
  kind: ResourceKind,
  entry: StorageEntry,
): CleanupItem {
  const { label } = resourceLabels[kind];
  let name = `${repository} · ${label} #${entry.id} · ${entry.name}`;
  if (entry.ref) name += ' · ' + entry.ref;
  return { name, repository, kind, id: entry.id, bytes: entry.bytes };
}
