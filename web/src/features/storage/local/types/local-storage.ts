import type { CleanupItem } from '../../types/cleanup';

export interface RunnerFile extends CleanupItem {
  modified: number;
}

export interface RunnerUsage {
  files?: RunnerFile[];
  files_truncated?: boolean;
  id: number;
  name: string;
  stopped?: boolean;
  projects?: Workspace[];
  installation: number;
  workspaces: number;
  logs: number;
  temporary: number;
  incomplete: boolean;
}

export interface LocalUsage {
  volume: { total: number; available: number; used: number };
  downloads: number;
  manager: number;
  archives: CleanupItem[];
  downloads_incomplete: boolean;
  runners: RunnerUsage[];
  incomplete: boolean;
}

interface Workspace {
  directory: string;
  bytes: number;
  repository: string | null;
  id: string | null;
}
