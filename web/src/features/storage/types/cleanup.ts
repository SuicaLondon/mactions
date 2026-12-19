export interface CleanupItem {
  id: string;
  kind: string;
  name: string;
  bytes: number;
}

export interface CleanupResult {
  id: string;
  status: 'deleted' | 'skipped' | 'failed';
  message: string;
}
