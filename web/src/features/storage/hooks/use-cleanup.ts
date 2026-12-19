import { useMutation, useQueryClient } from '@tanstack/react-query';

import { request } from '../../../shared/api/client';
import { storageAccess } from '../models/access';
import type { CleanupItem, CleanupResult } from '../types/cleanup';

async function cleanup(selected: CleanupItem[]) {
  // GitHub targets can also contain up to 201 characters of repository name.
  // Keep both request formats below the manager's 16 KiB limit.
  let batchSize = 100;
  let path = '/api/storage/cleanup';
  if (selected[0]?.repository) {
    batchSize = 50;
    path = '/api/storage/github/cleanup';
  }
  const results: CleanupResult[] = [];
  for (let offset = 0; offset < selected.length; offset += batchSize) {
    const items = selected
      .slice(offset, offset + batchSize)
      .map(({ kind, id, repository }) => ({ kind, id, repository }));
    try {
      const response = await request<{ results: CleanupResult[] }>(path, {
        access: storageAccess(),
        confirm: true,
        items,
      });
      results.push(...response.results);
    } catch (error) {
      const message =
        (error instanceof Error && error.message) ||
        'Cleanup could not be verified. Refresh and try again.';
      for (const item of items) results.push({ ...item, status: 'failed', message });
    }
  }
  return results;
}

export function useCleanup() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: cleanup,
    onSettled: (_, __, selected) => {
      const repositories = new Set(selected.map((item) => item.repository));
      for (const repository of repositories) {
        if (!repository) {
          void client.invalidateQueries({ queryKey: ['storage', 'local'] });
          continue;
        }
        for (const resource of ['usage', 'items']) {
          void client.invalidateQueries({ queryKey: ['storage', 'github', resource, repository] });
        }
      }
    },
  });
}
