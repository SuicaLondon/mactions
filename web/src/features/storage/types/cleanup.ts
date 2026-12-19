export interface CleanupIdentity {
  id: string;
  kind?: string;
  repository?: string;
}

export interface CleanupItem extends CleanupIdentity {
  kind: string;
  name: string;
  bytes: number;
}

export interface CleanupResult extends CleanupIdentity {
  status: 'deleted' | 'skipped' | 'failed' | 'unknown';
  message: string;
}

export type CleanupOutcome = CleanupItem & CleanupResult;

export interface CleanupRequest {
  items: CleanupItem[];
  previous?: CleanupOutcome[];
}
