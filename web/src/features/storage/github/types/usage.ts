export interface RepositoryList {
  repositories: string[];
  messages: string[];
}

export interface RepositoryUsage {
  artifacts: number | null;
  caches: number | null;
  cache_limit: number | null;
  limit_error?: string;
  messages: string[];
}
