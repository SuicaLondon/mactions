import type { LocalUsage, RunnerUsage } from '../types/local-storage';
import { workspaceItems } from './workspaces';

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
