import type { CleanupItem } from './cleanup';

export interface RunnerUsage {
  id: number;
  name: string;
  installation: number;
  workspaces: number;
  logs: number;
  temporary: number;
  incomplete: boolean;
}

export interface LocalUsage {
  volume: { total: number; available: number; used: number };
  downloads: number;
  archives: CleanupItem[];
  downloads_incomplete: boolean;
  runners: RunnerUsage[];
  incomplete: boolean;
}
