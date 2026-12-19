import { useState } from 'react';

import { cn } from '../../../../shared/lib/cn';
import { ErrorState } from '../../../../shared/ui/feedback/components/ErrorState';
import { UpdateFailedIndicator } from '../../../../shared/ui/feedback/components/UpdateFailedIndicator';
import { Skeleton } from '../../../../shared/ui/loading/components/Skeleton';
import { SkeletonLine } from '../../../../shared/ui/loading/components/SkeletonLine';
import { StorageAgeFilter } from '../../components/StorageAgeFilter';
import type { StorageAge } from '../../models/age';
import { storageDetailClasses, storageFilterClasses } from '../../models/list-classes';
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
  // The summary has no item counts. Show progress under the row until the list can size itself.
  if (!data)
    return (
      <Skeleton
        label={'Loading items in ' + repository}
        className="pointer-events-none absolute inset-x-0 bottom-0 h-0.5"
      >
        <SkeletonLine className="size-full bg-accent" />
      </Skeleton>
    );
  const count = data.artifacts.items.length + data.caches.items.length;
  const incomplete = data.artifacts.error || data.caches.error;
  // A lost cleanup response requires a fresh list before selecting the item again.
  const disabled = fetchStatus !== 'idle' || !!error;
  return (
    <section aria-label={'Items in ' + repository} className={cn(storageDetailClasses)}>
      <header className={cn(storageFilterClasses)}>
        <div className="grid items-center">
          <UpdateFailedIndicator
            className="col-start-1 row-start-1"
            error={error}
            retrying={isFetching}
            onRetry={retry}
          />
          {!error && (
            <div className="col-start-1 row-start-1 text-muted tabular-nums">
              {isFetching && <span role="status">Refreshing items…</span>}
              {!isFetching && incomplete && (
                <button type="button" onClick={retry}>
                  Refresh items
                </button>
              )}
              {!isFetching && !incomplete && (
                <span>
                  {count} item{count !== 1 && 's'} total
                </span>
              )}
            </div>
          )}
        </div>
        <StorageAgeFilter label="Item age" days={days} onChange={setDays} />
      </header>
      <div role="group" aria-label="Artifacts and caches" className="divide-y divide-line">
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
      </div>
    </section>
  );
}
