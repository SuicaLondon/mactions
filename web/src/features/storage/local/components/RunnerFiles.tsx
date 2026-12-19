import { useState } from 'react';

import { cn } from '../../../../shared/lib/cn';
import { formatDateTime } from '../../../../shared/lib/date';
import { StorageAgeFilter } from '../../components/StorageAgeFilter';
import { StorageGroup } from '../../components/StorageGroup';
import { matchesAge, type StorageAge } from '../../models/age';
import { formatBytes } from '../../models/format-bytes';
import {
  storageDetailClasses,
  storageFilterClasses,
  storageItemClasses,
} from '../../models/list-classes';
import { storageAccess } from '../../session/access';
import type { CleanupItem } from '../../types/cleanup';
import type { RunnerUsage } from '../types/local-storage';

interface RunnerFilesProps {
  runners: RunnerUsage[];
  scannedAt: number;
  disabled: boolean;
  selected: ReadonlySet<string>;
  onSelect: (items: CleanupItem[], checked: boolean) => void;
}

export function RunnerFiles({
  runners,
  scannedAt,
  selected,
  onSelect,
  disabled,
}: RunnerFilesProps) {
  const [days, setDays] = useState<StorageAge>(0);
  const listed = runners.filter((runner) => !!runner.files?.length || runner.files_truncated);
  if (!listed.length)
    return (
      <p className="m-0 border-t border-line bg-inspector px-5 py-4 text-muted">
        No temporary files or diagnostic logs listed.
      </p>
    );
  const canClean = !!storageAccess();
  const groups = listed.map((runner) => ({
    runner,
    files: (runner.files ?? []).filter((file) => matchesAge(file.modified, days, scannedAt)),
  }));
  const count = groups.reduce((sum, group) => sum + group.files.length, 0);
  return (
    <section aria-label="Temporary files and diagnostic logs" className={cn(storageDetailClasses)}>
      <header className={cn(storageFilterClasses)}>
        <span className="text-muted tabular-nums">
          {count} file{count !== 1 && 's'}
        </span>
        <StorageAgeFilter label="Last modified" days={days} onChange={setDays} />
      </header>
      <div role="group" aria-label="Files by runner" className="divide-y divide-line">
        {groups.map(({ runner, files }) => {
          // Omitted files are newer. Once the cutoff excludes a listed file, every match is visible.
          const partial = runner.files_truncated && files.length === runner.files?.length;
          const name = `${runner.name} (#${runner.id})`;
          let selectAll: ((checked: boolean) => void) | undefined;
          if (canClean && runner.stopped)
            selectAll = (checked: boolean) => onSelect(files, checked);
          return (
            <StorageGroup
              key={runner.id}
              title={name}
              label={'Select visible files for ' + name}
              count={files.length}
              checked={files.filter((file) => selected.has(file.id)).length}
              onSelect={selectAll}
              disabled={disabled}
              filtered={days !== 0 || partial}
            >
              {!runner.stopped && (
                <p className="my-1 text-muted">Read-only. Cleanup requires a stopped runner.</p>
              )}
              {partial && (
                <p className="my-1 text-danger">
                  Partial list. Showing the {files.length} oldest files on this runner. Refresh
                  after cleanup to see more.
                </p>
              )}
              {!files.length && (
                <p className="my-0 py-2 text-muted">No matching files in this list.</p>
              )}
              {files.map((file) => (
                <label
                  key={file.id}
                  className={cn(storageItemClasses, {
                    'cursor-pointer hover:bg-accent/5': !disabled && !!selectAll,
                    'bg-accent/10': !!selectAll && selected.has(file.id),
                  })}
                >
                  {selectAll && (
                    <input
                      type="checkbox"
                      disabled={disabled}
                      className="size-3.5 min-h-0 shrink-0 scroll-my-12 accent-accent"
                      checked={selected.has(file.id)}
                      aria-label={`${name} · ${file.name}`}
                      onChange={(event) => onSelect([file], event.target.checked)}
                    />
                  )}
                  <span className="flex min-w-0 grow flex-wrap items-center justify-between gap-x-2 gap-y-1">
                    <span className="wrap-anywhere">{file.name}</span>
                    <span className="text-muted">{formatDateTime(file.modified)}</span>
                  </span>
                  <span className="w-16 shrink-0 text-right tabular-nums">
                    {formatBytes(file.bytes)}
                  </span>
                </label>
              ))}
            </StorageGroup>
          );
        })}
      </div>
    </section>
  );
}
