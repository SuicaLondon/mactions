import { useQuery } from '@tanstack/react-query';

import { request } from '../../../../shared/api/client';
import type { RepositoryItemsResponse } from '../types/items';

export function useRepositoryItems(repository: string) {
  return useQuery({
    queryKey: ['storage', 'github', 'items', repository],
    queryFn: ({ signal }) =>
      request<RepositoryItemsResponse>(
        '/api/storage/github/items?' + new URLSearchParams({ repository }).toString(),
        undefined,
        signal,
      ),
    refetchOnReconnect: false,
    staleTime: 0,
  });
}
