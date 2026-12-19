import { useQuery } from '@tanstack/react-query';

import { request } from '../../../../shared/api/client';
import type { LocalUsage } from '../types/local-storage';

export function useLocalStorage() {
  return useQuery({
    queryKey: ['storage', 'local'],
    queryFn: ({ signal }) => request<LocalUsage>('/api/storage/local', undefined, signal),
    networkMode: 'always',
    refetchOnReconnect: false,
    staleTime: 0,
  });
}
