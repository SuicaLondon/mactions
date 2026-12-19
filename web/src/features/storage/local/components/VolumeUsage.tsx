import { formatBytes } from '../../models/format-bytes';
import { runnerBytes } from '../models/usage';
import type { LocalUsage } from '../types/local-storage';

export function VolumeUsage({ usage }: { usage: LocalUsage }) {
  const { volume, runners, downloads, manager = 0 } = usage;
  const managed = runners.reduce((sum, runner) => sum + runnerBytes(runner), downloads + manager);
  const managedText = formatBytes(managed);
  const total = Math.max(1, volume.total);
  const share = Math.min(managed / total, 1);
  const usedShare = Math.max(share, volume.used / total);
  return (
    <section
      className="flex flex-col gap-2 border-b border-line pb-4 tabular-nums"
      aria-label="Volume capacity"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <strong className="font-semibold">{formatBytes(volume.used)} used</strong>
        <span className="text-muted">{formatBytes(volume.total)} total</span>
      </div>
      <div
        role="meter"
        aria-label="mactions disk usage"
        aria-valuemin={0}
        aria-valuemax={total}
        aria-valuenow={Math.min(managed, total)}
        aria-valuetext={`${managedText} of ${formatBytes(total)}`}
        className="flex h-3 overflow-hidden rounded-sm bg-muted/10"
      >
        <span className="bg-accent-fill" style={{ width: `${share * 100}%` }} />
        <span className="bg-muted/50" style={{ width: `${(usedShare - share) * 100}%` }} />
      </div>
      <div className="flex flex-wrap items-center justify-between gap-1.5 text-muted">
        <span className="inline-flex items-center gap-1.5">
          <span className="size-2 rounded-xs bg-accent-fill" />
          mactions <strong className="font-medium text-foreground">{managedText}</strong>
        </span>
        {manager > 0 && <span>Manager data {formatBytes(manager)}</span>}
        <span>{formatBytes(volume.available)} available</span>
      </div>
    </section>
  );
}
