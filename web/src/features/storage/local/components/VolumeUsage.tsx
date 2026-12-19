import { cn } from '../../../../shared/lib/cn';
import { DriveIcon } from '../../../../shared/ui/icons/DriveIcon';
import { formatBytes } from '../../models/format-bytes';
import { runnerBytes } from '../models/usage';
import type { LocalUsage } from '../types/local-storage';

export function VolumeUsage({ usage }: { usage: LocalUsage }) {
  const { volume, runners, downloads, manager = 0 } = usage;
  const managed = runners.reduce((sum, runner) => sum + runnerBytes(runner), downloads + manager);
  const total = volume.total;
  // Logical file sizes can exceed physical usage on a volume with shared blocks.
  const used = Math.min(volume.used, total);
  const measured = Math.min(managed, used);
  // Free blocks can include space reserved by the filesystem.
  const available = Math.min(volume.available, total - used);
  const other = total - measured - available;
  const reserved = total - used - available;
  let valueText = formatBytes(measured) + ' of ' + formatBytes(total);
  if (managed > used) valueText += ' (capped at used space)';
  return (
    <section
      className={cn(
        'flex flex-col gap-3 rounded-xl border border-line bg-surface p-5',
        'tabular-nums max-sm:px-3 max-sm:py-4',
      )}
      aria-label="Volume capacity"
    >
      <div
        className={cn(
          'flex min-h-6 flex-wrap items-center justify-between gap-x-2 gap-y-1',
          '@max-xs/storage:min-h-10',
        )}
      >
        <h2 className="m-0 flex items-center gap-2 text-base font-semibold max-sm:text-sm">
          <DriveIcon className="size-5 max-sm:hidden" />
          Local storage
        </h2>
        <div className="flex items-center gap-3 max-sm:gap-2">
          <span className="font-medium">{formatBytes(volume.used)} used</span>
          <span className="text-muted">{formatBytes(volume.total)} total</span>
        </div>
      </div>
      <div
        role="meter"
        aria-label="mactions disk usage"
        aria-valuemin={0}
        aria-valuemax={Math.max(1, total)}
        aria-valuenow={measured}
        aria-valuetext={valueText}
        className="flex h-5 gap-0.5 overflow-hidden rounded-md bg-surface"
      >
        {measured > 0 && <span className="bg-accent" style={{ flexGrow: measured }} />}
        {other > 0 && <span className="bg-muted/50" style={{ flexGrow: other }} />}
        {available > 0 && <span className="bg-muted/15" style={{ flexGrow: available }} />}
      </div>
      <div
        className={cn(
          'flex flex-wrap items-center gap-x-5 gap-y-2 max-sm:gap-x-2',
          '@max-xs/storage:min-h-10',
        )}
      >
        <span className="inline-flex items-center gap-2 font-medium max-sm:gap-1">
          <span className="size-2.5 rounded-xs bg-accent" />
          mactions {formatBytes(managed)}
        </span>
        {other > 0 && (
          <span className="inline-flex items-center gap-2 text-muted max-sm:gap-1">
            <span className="size-2.5 rounded-xs bg-muted/50" />
            <span>
              Other{reserved > 0 && ' and reserved'}
              {reserved === 0 && <span className="max-sm:sr-only"> disk usage</span>}
            </span>
          </span>
        )}
        <span className="inline-flex items-center gap-2 max-sm:gap-1 sm:ml-auto">
          <span className="size-2.5 rounded-xs bg-muted/15" />
          {formatBytes(available)} available
        </span>
      </div>
      {managed > used && (
        <p className="m-0 text-muted">
          Logical file sizes exceed the space used on disk. Shared blocks can reduce actual usage.
        </p>
      )}
    </section>
  );
}
