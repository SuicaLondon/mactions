import { useState } from 'react';

import { formatDateTime } from '../../../../shared/lib/date';
import { StorageAgeFilter } from '../../components/StorageAgeFilter';
import { matchesAge, type StorageAge } from '../../models/age';
import { formatBytes } from '../../models/format-bytes';
import { storageAccess } from '../../session/access';
import type { CleanupItem } from '../../types/cleanup';
import type { RunnerUsage } from '../types/local-storage';

interface RunnerFilesProps {
  runners: RunnerUsage[];
  scannedAt: number;
  selected: ReadonlySet<string>;
  onSelect: (items: CleanupItem[], checked: boolean) => void;
}

export function RunnerFiles({ runners, scannedAt, selected, onSelect }: RunnerFilesProps) {
  const [days, setDays] = useState<StorageAge>(0);
  const listed = runners.filter((runner) => !!runner.files?.length || runner.files_truncated);
  if (!listed.length) return null;

  return (
    <section aria-label="Temporary files and diagnostic logs" className="mb-4">
      <header className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="m-0 text-sm font-semibold">Temporary files and diagnostic logs</h3>
        <StorageAgeFilter label="Last modified" days={days} onChange={setDays} />
      </header>
      {listed.map((runner) => {
        const files = (runner.files ?? []).filter((file) =>
          matchesAge(file.modified, days, scannedAt),
        );
        const selectable = !!storageAccess() && runner.stopped;
        const name = `${runner.name} (#${runner.id})`;
        return (
          <div key={runner.id} className="mt-2">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-line py-2">
              <h4 className="m-0 font-semibold">{name}</h4>
              {selectable && files.length > 0 && (
                <label className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    aria-label={`Select visible files for ${name}`}
                    checked={files.every((file) => selected.has(file.id))}
                    onChange={(event) => onSelect(files, event.target.checked)}
                  />
                  Select visible files
                </label>
              )}
            </div>
            {!runner.stopped && (
              <p className="text-muted">Read-only. Cleanup requires a stopped runner.</p>
            )}
            {runner.files_truncated && files.length === runner.files?.length && (
              <p className="text-danger">
                Partial list. Showing the {files.length} oldest files on this runner. Refresh after
                cleanup to see more.
              </p>
            )}
            {!files.length && <p className="text-muted">No matching files in this list.</p>}
            <div className="max-h-72 overflow-y-auto">
              {files.map((file) => (
                <label key={file.id} className="flex items-center gap-2 border-b border-line p-2">
                  {selectable && (
                    <input
                      type="checkbox"
                      checked={selected.has(file.id)}
                      aria-label={`${name} · ${file.name}`}
                      onChange={(event) => onSelect([file], event.target.checked)}
                    />
                  )}
                  <span className="flex grow flex-wrap items-center justify-between gap-2">
                    <span className="wrap-anywhere">{file.name}</span>
                    <span className="text-muted">{formatDateTime(file.modified)}</span>
                  </span>
                  <span className="w-14 shrink-0 text-right tabular-nums">
                    {formatBytes(file.bytes)}
                  </span>
                </label>
              ))}
            </div>
          </div>
        );
      })}
    </section>
  );
}
