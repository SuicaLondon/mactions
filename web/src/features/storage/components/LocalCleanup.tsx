import { useState } from 'react';

import { storageAccess } from '../models/access';
import { formatBytes } from '../models/usage';
import { workspaceItems } from '../models/workspaces';
import type { CleanupItem } from '../types/cleanup';
import type { LocalUsage } from '../types/local-storage';
import { CleanupActions } from './CleanupActions';
import { RunnerFiles } from './RunnerFiles';
import { RunnerUsageTable } from './RunnerUsageTable';

export function LocalCleanup({ usage, scannedAt }: { usage: LocalUsage; scannedAt: number }) {
  const [selected, setSelected] = useState(() => new Set<string>());
  const canClean = !!storageAccess();
  const { archives } = usage;
  const files = usage.runners.flatMap((runner) =>
    (runner.files ?? [])
      .filter((file) => selected.has(file.id) && runner.stopped)
      .map((file) => ({ ...file, name: `${runner.name} (#${runner.id}) · ${file.name}` })),
  );
  const otherItems = [...archives, ...usage.runners.flatMap(workspaceItems)];
  const otherBytes = usage.downloads - archives.reduce((total, item) => total + item.bytes, 0);
  const allSelected = archives.every((item) => selected.has(item.id));
  function select(items: CleanupItem[], checked: boolean) {
    const next = new Set(selected);
    for (const { id } of items) {
      if (checked) next.add(id);
      else next.delete(id);
    }
    setSelected(next);
  }

  return (
    <div>
      <section className="mb-4">
        <h3 className="mb-2 text-sm font-semibold">Managed runners</h3>
        <RunnerUsageTable runners={usage.runners} selected={selected} onSelect={select} />
      </section>
      <RunnerFiles
        runners={usage.runners}
        scannedAt={scannedAt}
        selected={selected}
        onSelect={select}
      />
      <header className="flex items-center justify-between gap-3 border-b border-line py-2">
        <h3 className="m-0 text-sm font-semibold">Shared downloads</h3>
        {usage.downloads_incomplete && <span className="text-danger">Incomplete</span>}
        <span className="tabular-nums">{formatBytes(usage.downloads)}</span>
      </header>
      {canClean && archives.length > 0 && (
        <label className="flex items-center gap-2 p-2 font-medium">
          <input
            type="checkbox"
            checked={allSelected}
            onChange={(event) => select(archives, event.target.checked)}
          />
          Select all completed archives
        </label>
      )}
      {archives.map((item) => (
        <label key={item.id} className="flex items-center gap-2 border-b border-line p-2">
          {canClean && (
            <input
              type="checkbox"
              aria-label={item.name}
              checked={selected.has(item.id)}
              onChange={(event) => select([item], event.target.checked)}
            />
          )}
          <span className="grow wrap-anywhere">{item.name}</span>
          <span className="shrink-0 tabular-nums">{formatBytes(item.bytes)}</span>
        </label>
      ))}
      {!archives.length && <p className="text-muted">No completed runner archives</p>}
      {otherBytes > 0 && (
        <p className="text-muted">{formatBytes(otherBytes)} in other or incomplete downloads.</p>
      )}
      <CleanupActions
        selected={[...files, ...otherItems.filter((item) => selected.has(item.id))]}
        onComplete={() => setSelected(new Set())}
      />
    </div>
  );
}
