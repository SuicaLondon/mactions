import { useMutationState } from '@tanstack/react-query';

import type { CleanupResult } from '../types/cleanup';
import { cleanupMutationKey } from './use-cleanup';

export function useCleanupNotice() {
  const results = useMutationState({
    filters: { mutationKey: cleanupMutationKey },
    select: ({ mutationId, state }) => {
      if (state.status !== 'success') return null;
      const needsAttention =
        Array.isArray(state.data) &&
        state.data.some((item: CleanupResult) => item.status !== 'deleted');
      if (needsAttention)
        return {
          id: mutationId,
          state: 'error' as const,
          message: 'Some items were not confirmed deleted. Check the cleanup results.',
        };
      return { id: mutationId, state: 'success' as const, message: 'Selected items deleted.' };
    },
  });
  return results.at(-1) ?? null;
}
