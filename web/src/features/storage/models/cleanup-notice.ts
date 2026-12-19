import type { CleanupResult } from '../types/cleanup';

export function cleanupNotice(id: number, results: CleanupResult[]) {
  if (results.some((item) => item.status !== 'deleted'))
    return {
      id,
      state: 'error' as const,
      message: 'Some items were not confirmed deleted. Check the cleanup results.',
    };
  return { id, state: 'success' as const, message: 'Selected items deleted.' };
}
