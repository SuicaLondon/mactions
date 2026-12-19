import { type ReactNode, useState } from 'react';

import { cn } from '../../../../shared/lib/cn';
import { DownloadIcon } from '../../../../shared/ui/icons/DownloadIcon';
import { FileIcon } from '../../../../shared/ui/icons/FileIcon';
import { CleanupActions } from '../../components/CleanupActions';
import { StorageGroup } from '../../components/StorageGroup';
import { formatBytes } from '../../models/format-bytes';
import { storageDetailClasses, storageItemClasses } from '../../models/list-classes';
import { storageAccess } from '../../session/access';
import type { CleanupItem } from '../../types/cleanup';
import { localSelection } from '../models/usage';
import type { LocalUsage } from '../types/local-storage';
import { RunnerFiles } from './RunnerFiles';
import { RunnerUsageTable } from './RunnerUsageTable';

const disclosureClasses = cn(
  'min-h-14 gap-2 px-5 py-3 text-xs font-medium before:size-4 hover:bg-inspector',
  'focus-visible:outline-2 focus-visible:-outline-offset-2',
  'focus-visible:outline-accent',
  'max-md:px-3',
);

interface LocalCleanupProps {
  usage: LocalUsage;
  scannedAt: number;
  header: ReactNode;
  disabled: boolean;
}

export function LocalCleanup({ usage, scannedAt, header, disabled }: LocalCleanupProps) {
  const [selected, setSelected] = useState(() => new Set<string>());
  const canClean = !!storageAccess();
  const { archives, runners, manager } = usage;
  const { items, otherBytes } = localSelection(usage, selected);
  const fileBytes = runners.reduce((sum, runner) => sum + runner.temporary + runner.logs, 0);
  const workspaces = runners.reduce((sum, runner) => sum + runner.workspaces, 0);
  const [showFiles] = useState(!workspaces && fileBytes > 0);
  const [showDownloads] = useState(!runners.length);
  let selectArchives;
  if (canClean) selectArchives = (checked: boolean) => select(archives, checked);

  function select(items: CleanupItem[], checked: boolean) {
    const next = new Set(selected);
    for (const { id } of items) {
      if (checked) next.add(id);
      else next.delete(id);
    }
    setSelected(next);
  }

  return (
    <>
      <section>
        {header}
        <div className="overflow-clip rounded-xl border border-line bg-surface">
          <RunnerUsageTable
            disabled={disabled}
            runners={runners}
            selected={selected}
            onSelect={select}
          />
        </div>
      </section>
      <section>
        <header className="mb-2.5 flex items-center justify-between gap-2">
          <h2 className="m-0 text-base font-semibold max-sm:text-sm">Files and downloads</h2>
          {manager > 0 && (
            <span className="text-right text-muted tabular-nums">
              Manager data {formatBytes(manager)}
            </span>
          )}
        </header>
        <div className="divide-y divide-line overflow-clip rounded-xl border border-line bg-surface">
          <details open={showFiles}>
            <summary className={cn(disclosureClasses)}>
              <FileIcon className="size-5 text-storage-teal" />
              <span className="flex-1">Temporary files and diagnostic logs</span>
              <span className="shrink-0 text-xs tabular-nums">{formatBytes(fileBytes)}</span>
            </summary>
            <RunnerFiles
              disabled={disabled}
              runners={runners}
              scannedAt={scannedAt}
              selected={selected}
              onSelect={select}
            />
          </details>
          <details open={showDownloads}>
            <summary className={cn(disclosureClasses)}>
              <DownloadIcon className="size-5 text-storage-violet" />
              <span className="flex-1">Shared downloads</span>
              {usage.downloads_incomplete && (
                <span className="text-xs text-danger">Incomplete</span>
              )}
              <span className="shrink-0 text-xs tabular-nums">{formatBytes(usage.downloads)}</span>
            </summary>
            <div role="group" aria-label="Shared downloads" className={cn(storageDetailClasses)}>
              <StorageGroup
                title="Completed archives"
                label="Select all completed archives"
                count={archives.length}
                checked={archives.filter((item) => selected.has(item.id)).length}
                onSelect={selectArchives}
                disabled={disabled}
              >
                {archives.map((item) => (
                  <label
                    key={item.id}
                    className={cn(storageItemClasses, {
                      'cursor-pointer hover:bg-accent/5': canClean && !disabled,
                      'bg-accent/10': selected.has(item.id),
                    })}
                  >
                    {canClean && (
                      <input
                        type="checkbox"
                        disabled={disabled}
                        className="size-3.5 min-h-0 shrink-0 scroll-my-24 accent-accent"
                        aria-label={item.name}
                        checked={selected.has(item.id)}
                        onChange={(event) => select([item], event.target.checked)}
                      />
                    )}
                    <span className="grow wrap-anywhere">{item.name}</span>
                    <span className="shrink-0 tabular-nums">{formatBytes(item.bytes)}</span>
                  </label>
                ))}
                {!archives.length && (
                  <p className="my-2 text-muted">No completed runner archives</p>
                )}
              </StorageGroup>
              {otherBytes > 0 && (
                <p className="my-2 text-muted">
                  {formatBytes(otherBytes)} in other or incomplete downloads.
                </p>
              )}
            </div>
          </details>
        </div>
      </section>
      <CleanupActions
        disabled={disabled}
        selected={items}
        onConfirm={(items) => select(items, false)}
      />
    </>
  );
}
