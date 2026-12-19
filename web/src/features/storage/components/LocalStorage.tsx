import { formatDateTime } from '../../../shared/lib/date';
import { RefreshButton } from '../../../shared/ui/controls/buttons/RefreshButton';
import { ErrorState } from '../../../shared/ui/feedback/components/ErrorState';
import { UpdateFailedIndicator } from '../../../shared/ui/feedback/components/UpdateFailedIndicator';
import { Skeleton } from '../../../shared/ui/loading/components/Skeleton';
import { SkeletonLine } from '../../../shared/ui/loading/components/SkeletonLine';
import { useLocalStorage } from '../hooks/use-local-storage';
import { formatBytes } from '../models/usage';
import { RunnerUsageTable } from './RunnerUsageTable';
import { VolumeUsage } from './VolumeUsage';

export function LocalStorage() {
  const { data, dataUpdatedAt, error, isFetching, refetch } = useLocalStorage();
  const refresh = () => void refetch();
  if (!data && error)
    return <ErrorState title="Could not scan local storage" error={error} onRetry={refresh} />;
  return (
    <section aria-label="Local storage" className="flex flex-col gap-4 text-xs">
      <header className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="m-0 text-base font-semibold">Local storage</h2>
        <UpdateFailedIndicator
          className="ml-auto max-md:order-last max-md:basis-full max-md:justify-end"
          error={error}
          retrying={isFetching}
          onRetry={refresh}
        />
        <RefreshButton label="Refresh local storage" disabled={isFetching} onClick={refresh} />
      </header>
      {!data && (
        <Skeleton label="Scanning local storage">
          <span className="text-muted">Scanning local storage…</span>
          <SkeletonLine className="my-2 h-3 w-full" />
          <SkeletonLine className="w-28" />
          <SkeletonLine className="mt-8 h-12 w-full" />
        </Skeleton>
      )}
      {!!data && (
        <>
          <VolumeUsage usage={data} />
          {data.incomplete && (
            <p role="status" className="m-0 text-danger">
              Incomplete scan. Some files could not be measured. Check access and refresh.
            </p>
          )}
          <div>
            <h3 className="mb-2 text-sm font-semibold">Managed runners</h3>
            <RunnerUsageTable runners={data.runners} />
          </div>
          <div className="flex items-center justify-between gap-3 border-y border-line p-3">
            <span className="font-medium">Shared downloads</span>
            {data.downloads_incomplete && <span className="text-danger">Incomplete</span>}
            <span className="tabular-nums">{formatBytes(data.downloads)}</span>
          </div>
          <p className="m-0 text-muted" role="status">
            {isFetching && 'Scanning… '}
            Last updated {formatDateTime(dataUpdatedAt)}
          </p>
        </>
      )}
    </section>
  );
}
