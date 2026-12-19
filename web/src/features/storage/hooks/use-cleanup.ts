import {
  type MutationState,
  useMutation,
  useMutationState,
  useQueryClient,
} from '@tanstack/react-query';

import { HttpError, request } from '../../../shared/api/client';
import type { Scope } from '../../actions/data/types/activity-types';
import { cleanupKey } from '../models/cleanup-key';
import { storageAccess } from '../session/access';
import type { CleanupOutcome, CleanupRequest, CleanupResult } from '../types/cleanup';

export const cleanupMutationKey = ['storage', 'cleanup'];

const unknown = {
  status: 'unknown',
  message: 'Refresh to check what was deleted before selecting anything again.',
} as const;

async function cleanup({ items: selected, previous = [] }: CleanupRequest) {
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
      const byId = new Map(response.results.map((result) => [cleanupKey(result), result]));
      for (const item of items) results.push(byId.get(cleanupKey(item)) ?? { ...item, ...unknown });
    } catch (error) {
      // A dropped response may hide successful deletes. Retry only explicit failures.
      for (const item of items) {
        if (error instanceof HttpError && error.status < 500)
          results.push({ ...item, status: 'failed', message: error.message });
        else results.push({ ...item, ...unknown });
      }
    }
  }
  const updated = selected.map((item, index) => ({ ...item, ...results[index] }));
  return [...previous, ...updated];
}

export function useCleanup(scope?: Scope) {
  const client = useQueryClient();
  const mutationKey = [...cleanupMutationKey, scope ?? 'local'];
  const states = useMutationState<MutationState<CleanupOutcome[], Error, CleanupRequest>>({
    filters: { mutationKey, exact: true },
  });
  const { mutate } = useMutation({
    mutationKey,
    mutationFn: cleanup,
    // Retain only the latest cleanup for this view and scope across navigation.
    gcTime: Infinity,
    onMutate: () => {
      const cache = client.getMutationCache();
      for (const previous of cache.findAll({ mutationKey, exact: true, status: 'success' })) {
        cache.remove(previous);
      }
    },
    onSettled: (_, __, { items: selected }) => {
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
  return { mutate, latest: states.at(-1) };
}
