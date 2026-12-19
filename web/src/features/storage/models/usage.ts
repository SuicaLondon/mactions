import type { LocalUsage, RunnerUsage } from '../types/local-storage';
import { workspaceItems } from './workspaces';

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

export function localSelection(usage: LocalUsage, selected: ReadonlySet<string>) {
  const { archives } = usage;
  const files = usage.runners.flatMap((runner) =>
    (runner.files ?? [])
      .filter((file) => selected.has(file.id) && runner.stopped)
      .map((file) => ({ ...file, name: `${runner.name} (#${runner.id}) · ${file.name}` })),
  );
  const otherItems = [...archives, ...usage.runners.flatMap(workspaceItems)];
  const otherBytes = usage.downloads - archives.reduce((total, item) => total + item.bytes, 0);
  const allSelected = archives.every((item) => selected.has(item.id));
  return {
    items: [...files, ...otherItems.filter((item) => selected.has(item.id))],
    otherBytes,
    allSelected,
  };
}
