import { type Mutation, useMutationState } from '@tanstack/react-query';

import { cleanupNotice } from '../models/cleanup-notice';
import type { CleanupOutcome } from '../types/cleanup';
import { cleanupMutationKey } from './use-cleanup';

export function useCleanupNotice() {
  const results = useMutationState({
    filters: { mutationKey: cleanupMutationKey },
    select: ({ mutationId, state }: Mutation<CleanupOutcome[]>) => {
      if (state.status !== 'success' || !state.data) return null;
      return cleanupNotice(mutationId, state.data);
    },
  });
  return results.at(-1) ?? null;
}
