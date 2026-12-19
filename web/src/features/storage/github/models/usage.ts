import type { RepositoryList, RepositoryUsage } from '../types/usage';

export function combinedBytes(usage?: RepositoryUsage) {
  if (!usage || (usage.artifacts === null && usage.caches === null)) return null;
  return (usage.artifacts ?? 0) + (usage.caches ?? 0);
}

function usageTotal(sizes: (number | null | undefined)[]) {
  const known = sizes.filter((size) => size != null);
  if (!known.length) return null;
  return known.reduce((sum, size) => sum + size, 0);
}

export function repositoryTotals(
  names: string[],
  summaries: { data?: RepositoryUsage; error: Error | null; refetch: () => Promise<unknown> }[],
  data: RepositoryList | undefined,
  error: Error | null,
) {
  const rows = summaries
    .map(({ data: usage, error, refetch }, index) => ({
      repository: names[index],
      usage,
      error,
      retry: () => void refetch(),
    }))
    .filter(({ usage, error }) => !!usage || !!error)
    .sort((a, b) => (combinedBytes(b.usage) ?? -1) - (combinedBytes(a.usage) ?? -1));
  const artifacts = usageTotal(rows.map((row) => row.usage?.artifacts));
  const caches = usageTotal(rows.map((row) => row.usage?.caches));
  const limitErrors = new Set(rows.map((row) => row.usage?.limit_error).filter(Boolean));
  const total = data?.repositories.length ?? 0;
  const scanFailed = !!data?.messages.length || rows.some((row) => !!row.usage?.messages.length);
  const incomplete =
    rows.length < total ||
    scanFailed ||
    !!error ||
    rows.some((row) => !!row.error || row.usage?.artifacts == null || row.usage.caches === null);

  let refreshError = null;
  if (data) refreshError = error ?? rows.find((row) => row.usage && row.error)?.error ?? null;
  return { rows, artifacts, caches, limitErrors, total, incomplete, scanFailed, refreshError };
}
