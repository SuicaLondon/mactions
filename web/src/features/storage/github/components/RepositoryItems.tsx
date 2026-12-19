import { useState } from 'react';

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
  const { data, error, isFetching, refetch, dataUpdatedAt } = useRepositoryItems(repository);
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
  return (
    <section aria-label={'Items in ' + repository} className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <StorageAgeFilter label="Item age" days={days} onChange={setDays} />
        {isFetching && (
          <span role="status" className="text-muted">
            Refreshing items…
          </span>
        )}
        <UpdateFailedIndicator error={error} retrying={isFetching} onRetry={retry} />
      </div>
      <StorageItemList
        repository={repository}
        selection={selection}
        title="Artifacts"
        listing={data.artifacts}
        days={days}
        scannedAt={dataUpdatedAt}
      />
      <StorageItemList
        repository={repository}
        selection={selection}
        title="Caches"
        listing={data.caches}
        days={days}
        scannedAt={dataUpdatedAt}
      />
    </section>
  );
}
