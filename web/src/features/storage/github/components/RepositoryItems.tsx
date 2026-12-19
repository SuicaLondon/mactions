import { useState } from 'react';

import { cn } from '../../../../shared/lib/cn';
import { ErrorState } from '../../../../shared/ui/feedback/components/ErrorState';
import { UpdateFailedIndicator } from '../../../../shared/ui/feedback/components/UpdateFailedIndicator';
import { Skeleton } from '../../../../shared/ui/loading/components/Skeleton';
import { SkeletonLine } from '../../../../shared/ui/loading/components/SkeletonLine';
import { StorageAgeFilter } from '../../components/StorageAgeFilter';
import type { StorageAge } from '../../models/age';
import { useRepositoryItems } from '../hooks/use-repository-items';
import type { GitHubSelection } from '../models/selection';
import { StorageItemList } from './StorageItemList';

export function RepositoryItems({
  repository,
  selection,
}: {
  repository: string;
  selection?: GitHubSelection;
}) {
  const [days, setDays] = useState<StorageAge>(0);
  const { data, error, isFetching, fetchStatus, refetch, dataUpdatedAt } =
    useRepositoryItems(repository);
  const retry = () => void refetch();
  if (!data && error)
    return (
      <ErrorState title={'Could not load items in ' + repository} error={error} onRetry={retry} />
    );
  if (!data)
    return (
      <Skeleton label={'Loading items in ' + repository}>
        <SkeletonLine className="my-2 h-3 w-20" />
        <SkeletonLine className="mb-2 h-9.5 w-full" />
        <SkeletonLine className="my-2 h-3 w-20" />
        <SkeletonLine className="mb-2 h-9.5 w-full" />
      </Skeleton>
    );
  // A lost cleanup response requires a fresh list before selecting the item again.
  const disabled = fetchStatus !== 'idle' || !!error;
  return (
    <section aria-label={'Items in ' + repository} className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <StorageAgeFilter label="Item age" days={days} onChange={setDays} />
        <div className="grid items-center justify-items-end">
          <span
            role="status"
            className={cn('col-start-1 row-start-1 text-muted', {
              invisible: !isFetching || !!error,
            })}
          >
            Refreshing items…
          </span>
          <UpdateFailedIndicator
            className="col-start-1 row-start-1"
            error={error}
            retrying={isFetching}
            onRetry={retry}
          />
        </div>
      </div>
      <StorageItemList
        repository={repository}
        selection={selection}
        kind="artifact"
        disabled={disabled}
        listing={data.artifacts}
        days={days}
        scannedAt={dataUpdatedAt}
      />
      <StorageItemList
        repository={repository}
        selection={selection}
        kind="cache"
        disabled={disabled}
        listing={data.caches}
        days={days}
        scannedAt={dataUpdatedAt}
      />
      {!!(data.artifacts.error || data.caches.error) && (
        <button className="self-start" type="button" onClick={retry} disabled={isFetching}>
          Refresh items
        </button>
      )}
    </section>
  );
}
