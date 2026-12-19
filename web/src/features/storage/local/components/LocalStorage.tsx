import { formatDateTime, formatTime } from '../../../../shared/lib/date';
import { RefreshButton } from '../../../../shared/ui/controls/buttons/RefreshButton';
import { ErrorState } from '../../../../shared/ui/feedback/components/ErrorState';
import { Skeleton } from '../../../../shared/ui/loading/components/Skeleton';
import { SkeletonLine } from '../../../../shared/ui/loading/components/SkeletonLine';
import { StorageHeader } from '../../components/StorageHeader';
import { useLocalStorage } from '../hooks/use-local-storage';
import { LocalCleanup } from './LocalCleanup';
import { VolumeUsage } from './VolumeUsage';

export function LocalStorage() {
  const { data, dataUpdatedAt, error, isFetching, fetchStatus, refetch } = useLocalStorage();
  const refresh = () => void refetch();
  return (
    <>
      <RefreshButton
        className="col-start-2 row-start-1 min-h-8 self-center max-sm:px-2"
        label="Refresh local storage"
        disabled={isFetching}
        onClick={refresh}
      />
      <section
        aria-label="Local storage"
        className="col-span-full row-start-3 mt-5 flex min-w-0 flex-col gap-5 text-xs"
      >
        {!data && error && (
          <ErrorState title="Could not scan local storage" error={error} onRetry={refresh} />
        )}
        {!data && !error && (
          <Skeleton label="Scanning local storage">
            <div className="rounded-xl border border-line bg-surface p-5 max-sm:p-4">
              <span className="block text-base font-semibold text-muted @max-xs/storage:min-h-10">
                Scanning local storage…
              </span>
              <SkeletonLine className="my-3 h-5 w-full" />
              <SkeletonLine className="h-4 w-48 @max-xs/storage:h-10" />
            </div>
            <SkeletonLine className="mt-5 mb-3 h-5 w-32" />
            <SkeletonLine className="h-52 w-full rounded-xl" />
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
            <LocalCleanup
              usage={data}
              scannedAt={dataUpdatedAt}
              disabled={fetchStatus !== 'idle' || !!error}
              header={
                <StorageHeader
                  title="Managed runners"
                  error={error}
                  refreshing={isFetching}
                  onRefresh={refresh}
                >
                  {isFetching && 'Scanning…'}
                  {!isFetching && (
                    <span title={formatDateTime(dataUpdatedAt)}>
                      Last updated {formatTime(dataUpdatedAt)}
                    </span>
                  )}
                </StorageHeader>
              }
            />
          </>
        )}
      </section>
    </>
  );
}
