import type { RunnerUsage } from '../types/local-storage';

const units = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];
const sizeFormat = new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 });

/** Decimal units match the Mac's storage overview. */
export function formatBytes(bytes: number) {
  let index = 0;
  while (bytes >= 1000 && index < units.length - 1) {
    bytes /= 1000;
    index++;
  }
  return `${sizeFormat.format(bytes)} ${units[index]}`;
}

export function runnerBytes(runner: RunnerUsage) {
  return runner.installation + runner.workspaces + runner.temporary + runner.logs;
}
