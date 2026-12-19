import { useMutation, useQueryClient } from '@tanstack/react-query';

import { request } from '../../../shared/api/client';
import { storageAccess } from '../models/access';
import type { CleanupItem, CleanupResult } from '../types/cleanup';

// Keep batches of opaque IDs below the manager's 16 KiB request limit.
const batchSize = 100;

async function cleanup(selected: CleanupItem[]) {
  const results: CleanupResult[] = [];
  for (let offset = 0; offset < selected.length; offset += batchSize) {
    const items = selected.slice(offset, offset + batchSize).map(({ kind, id }) => ({ kind, id }));
    try {
      const response = await request<{ results: CleanupResult[] }>('/api/storage/cleanup', {
        access: storageAccess(),
        confirm: true,
        items,
      });
      results.push(...response.results);
    } catch (error) {
      const message =
        (error instanceof Error && error.message) ||
        'Cleanup could not be verified. Refresh and try again.';
      for (const { id } of items) results.push({ id, status: 'failed', message });
    }
  }
  return results;
}

export function useCleanup() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: cleanup,
    onSettled: () => {
      void client.invalidateQueries({ queryKey: ['storage', 'local'] });
    },
  });
}
