import { formatBytes } from '../../models/usage';
import type { RepositoryUsage } from '../types/usage';

export function combinedBytes(usage?: RepositoryUsage) {
  if (!usage || (usage.artifacts === null && usage.caches === null)) return null;
  return (usage.artifacts ?? 0) + (usage.caches ?? 0);
}

export function usageTotal(sizes: (number | null | undefined)[]) {
  const known = sizes.filter((size) => size != null);
  if (!known.length) return 'unavailable';
  return formatBytes(known.reduce((sum, size) => sum + size, 0));
}
