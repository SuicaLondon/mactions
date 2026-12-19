import { cn } from '../../../../shared/lib/cn';
import { SvgIcon } from '../../../../shared/ui/icons/SvgIcon';
import { formatBytes } from '../../models/format-bytes';

interface GitHubUsageProps {
  artifacts: number | null;
  caches: number | null;
  incomplete: boolean;
}

function measured(bytes: number | null) {
  if (bytes === null) return 'unavailable';
  return formatBytes(bytes);
}

export function GitHubUsage({ artifacts, caches, incomplete }: GitHubUsageProps) {
  const combined = (artifacts ?? 0) + (caches ?? 0);
  const comparable = artifacts !== null && caches !== null && combined > 0;

  return (
    <section
      aria-label="Measured GitHub storage"
      className={cn(
        'flex flex-col gap-3 rounded-xl border border-line bg-surface p-5',
        'tabular-nums max-sm:p-4',
      )}
    >
      <div className="flex min-h-6 flex-wrap items-center justify-between gap-x-2 gap-y-1">
        <h2 className="m-0 flex items-center gap-2 text-base font-semibold max-sm:text-sm">
          <SvgIcon className="size-5 max-sm:hidden">
            <path d="M6 18a4.5 4.5 0 0 1-.5-9A7 7 0 0 1 19 10a4 4 0 0 1 0 8Z" />
          </SvgIcon>
          <span>
            GitHub Actions<span className="max-sm:sr-only"> storage</span>
          </span>
        </h2>
        {(artifacts !== null || caches !== null) && (
          <span className="font-medium">
            {formatBytes(combined)} {incomplete && 'partial total'}
            {!incomplete && 'measured'}
          </span>
        )}
      </div>
      {!comparable && (
        <div className="flex h-5 items-center rounded-md bg-muted/10 px-2 text-muted">
          {artifacts !== null && caches !== null && 'No measured usage'}
          {(artifacts === null || caches === null) && 'Breakdown unavailable'}
        </div>
      )}
      {comparable && (
        <div
          role="img"
          aria-label={'Measured storage by type, ' + formatBytes(combined) + ' combined'}
          className="flex h-5 gap-0.5 overflow-hidden rounded-md"
        >
          {artifacts > 0 && <span className="bg-accent" style={{ flexGrow: artifacts }} />}
          {caches > 0 && <span className="bg-storage-teal" style={{ flexGrow: caches }} />}
        </div>
      )}
      <div className="flex flex-wrap items-center gap-x-5 gap-y-2 max-sm:gap-x-3">
        <span className="inline-flex items-center gap-2 font-medium">
          <span className="size-2.5 rounded-xs bg-accent" />
          Artifacts {measured(artifacts)}
        </span>
        <span className="inline-flex items-center gap-2 font-medium">
          <span className="size-2.5 rounded-xs bg-storage-teal" />
          Caches {measured(caches)}
        </span>
        <span className="text-muted max-sm:basis-full sm:ml-auto">
          Billing may differ from these totals.
        </span>
      </div>
    </section>
  );
}
