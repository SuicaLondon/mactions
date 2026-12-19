import { cn } from '../../../../shared/lib/cn';
import { SvgIcon } from '../../../../shared/ui/icons/SvgIcon';
import { formatBytes } from '../../models/format-bytes';
import { runnerBytes } from '../models/usage';
import type { LocalUsage } from '../types/local-storage';

export function VolumeUsage({ usage }: { usage: LocalUsage }) {
  const { volume, runners, downloads, manager = 0 } = usage;
  const managed = runners.reduce((sum, runner) => sum + runnerBytes(runner), downloads + manager);
  const total = Math.max(1, volume.total);
  // Logical file sizes can exceed physical usage on a volume with shared blocks.
  const used = Math.min(volume.used, total);
  const measured = Math.min(managed, used);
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
          <SvgIcon className="size-5 max-sm:hidden">
            <path d="m2.5 14 3-9a1.5 1.5 0 0 1 1.4-1h10.2a1.5 1.5 0 0 1 1.4 1l3 9" />
            <rect x="2.5" y="12.5" width="19" height="7.5" rx="2" />
            <path d="M6.5 16.25h.01M10 16.25h.01" />
          </SvgIcon>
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
        aria-valuemax={total}
        aria-valuenow={measured}
        aria-valuetext={formatBytes(managed) + ' of ' + formatBytes(volume.total)}
        className="flex h-5 gap-0.5 overflow-hidden rounded-md bg-surface"
      >
        {measured > 0 && <span className="bg-accent" style={{ flexGrow: measured }} />}
        {used > measured && <span className="bg-muted/50" style={{ flexGrow: used - measured }} />}
        {total > used && <span className="bg-muted/15" style={{ flexGrow: total - used }} />}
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
        {used > measured && (
          <span className="inline-flex items-center gap-2 text-muted max-sm:gap-1">
            <span className="size-2.5 rounded-xs bg-muted/50" />
            <span>
              Other<span className="max-sm:sr-only"> disk usage</span>
            </span>
          </span>
        )}
        <span className="inline-flex items-center gap-2 max-sm:gap-1 sm:ml-auto">
          <span className="size-2.5 rounded-xs bg-muted/15" />
          {formatBytes(volume.available)} available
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
