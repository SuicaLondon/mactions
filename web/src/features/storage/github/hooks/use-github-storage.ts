import { useQueries, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';

import { request } from '../../../../shared/api/client';
import type { Scope } from '../../../actions/data/types/activity-types';
import type { RepositoryList, RepositoryUsage } from '../types/usage';

const pageSize = 20;

function repositoriesPath(scope: Scope) {
  const params = new URLSearchParams();
  if (scope.organization) params.set('organization', scope.organization);
  if (scope.repository) params.set('repository', scope.repository);
  const path = '/api/storage/github/repositories';
  if (params.size) return path + '?' + params.toString();
  return path;
}

// Limit concurrent scans even when manually refreshing several loaded pages.
function usageReader() {
  const pending = new Set<Promise<RepositoryUsage>>();
  return async (repository: string, signal: AbortSignal) => {
    while (pending.size >= 4) await Promise.race(pending).catch(() => undefined);
    signal.throwIfAborted();
    const params = new URLSearchParams({ repository });
    const read = request<RepositoryUsage>(`/api/storage/github/usage?${params}`, undefined, signal);
    pending.add(read);
    try {
      return await read;
    } finally {
      pending.delete(read);
    }
  };
}

export function useGitHubStorage(scope: Scope) {
  const client = useQueryClient();
  const [read] = useState(usageReader);
  const [limit, setLimit] = useState(pageSize);
  const repositories = useQuery({
    queryKey: ['storage', 'github', 'repositories', scope],
    queryFn: ({ signal }) => request<RepositoryList>(repositoriesPath(scope), undefined, signal),
    refetchOnReconnect: false,
    staleTime: 0,
  });
  const names = repositories.data?.repositories.slice(0, limit) ?? [];
  const summaries = useQueries({
    queries: names.map((repository) => ({
      queryKey: ['storage', 'github', 'usage', repository],
      queryFn: ({ signal }: { signal: AbortSignal }) => read(repository, signal),
      refetchOnReconnect: false,
      staleTime: 0,
    })),
  });
  return {
    repositories,
    names,
    summaries,
    loadMore: () => setLimit(limit + pageSize),
    refresh: () => void client.invalidateQueries({ queryKey: ['storage', 'github'] }),
  };
}
