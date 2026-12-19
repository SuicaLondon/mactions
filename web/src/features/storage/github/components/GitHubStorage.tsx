import { useState } from 'react';

import { cn } from '../../../../shared/lib/cn';
import { RefreshButton } from '../../../../shared/ui/controls/buttons/RefreshButton';
import { ErrorState } from '../../../../shared/ui/feedback/components/ErrorState';
import { Skeleton } from '../../../../shared/ui/loading/components/Skeleton';
import { SkeletonLine } from '../../../../shared/ui/loading/components/SkeletonLine';
import type { Scope } from '../../../actions/data/types/activity-types';
import { CleanupActions } from '../../components/CleanupActions';
import { StorageHeader } from '../../components/StorageHeader';
import { cleanupKey } from '../../models/cleanup-key';
import { storageAccess } from '../../session/access';
import type { CleanupItem } from '../../types/cleanup';
import { useGitHubStorage } from '../hooks/use-github-storage';
import type { GitHubSelection } from '../models/selection';
import { repositoryTotals } from '../models/usage';
import { GitHubUsage } from './GitHubUsage';
import { RepositoryUsageRow } from './RepositoryUsageRow';

export function GitHubStorage({ scope }: { scope: Scope }) {
  const { repositories, names, summaries, loadMore, refresh } = useGitHubStorage(scope);
  const [selected, setSelected] = useState(() => new Map<string, CleanupItem>());
  function select(items: CleanupItem[], checked: boolean) {
    const next = new Map(selected);
    for (const item of items) {
      const key = cleanupKey(item);
      if (checked) next.set(key, item);
      else next.delete(key);
    }
    setSelected(next);
  }
  let selection: GitHubSelection | undefined;
  if (storageAccess()) selection = { selected, select };
  const { data, error } = repositories;
  const loading = repositories.isFetching || summaries.some((summary) => summary.isFetching);
  const { rows, artifacts, caches, limitErrors, total, incomplete, scanFailed, refreshError } =
    repositoryTotals(names, summaries, data, error);
  return (
    <>
      <RefreshButton
        className="col-start-2 row-start-1 min-h-8 self-center max-sm:px-2"
        label="Refresh GitHub storage"
        disabled={loading}
        onClick={refresh}
      />
      <section
        aria-label="GitHub storage"
        className="col-span-full row-start-3 mt-5 flex min-w-0 flex-col gap-5 text-xs"
      >
        {!data && error && (
          <ErrorState
            title="Could not list repositories"
            error={error}
            onRetry={refresh}
            retrying={loading}
          />
        )}
        {loading && !rows.length && !error && (
          <Skeleton label="Loading GitHub storage">
            <div className="rounded-xl border border-line bg-surface p-5 max-sm:p-4">
              <span className="block text-base font-semibold">Reading repository usage…</span>
              <SkeletonLine className="my-3 h-5 w-full" />
              <SkeletonLine className="h-4 w-52 max-sm:h-10" />
            </div>
            <SkeletonLine className="mt-5 mb-3 h-5 w-40" />
            <SkeletonLine className="h-52 w-full rounded-xl" />
          </Skeleton>
        )}
        {rows.length > 0 && (
          <GitHubUsage artifacts={artifacts} caches={caches} incomplete={incomplete} />
        )}
        {data?.messages.map((message) => (
          <p key={message} className="m-0 wrap-anywhere text-danger">
            Incomplete coverage. {message}
          </p>
        ))}
        {Array.from(limitErrors, (message) => (
          <p key={message} className="m-0 wrap-anywhere text-muted">
            Some cache limits are unavailable. {message}
          </p>
        ))}
        {(scanFailed || limitErrors.size > 0) && (
          <p className="m-0 text-muted">
            Check Actions read access, then refresh GitHub storage to retry failed requests.
          </p>
        )}
        {!!data && total === 0 && (
          <div className="rounded-xl border border-line bg-surface px-4 py-8 text-center">
            <h2 className="text-base font-semibold">No repositories found in this scope</h2>
            <p className="mt-1 text-muted">
              Choose another organization or repository to check usage.
            </p>
          </div>
        )}
        {(rows.length > 0 || !!refreshError) && (
          <div>
            <StorageHeader
              title="Storage by repository"
              error={refreshError}
              refreshing={loading}
              onRefresh={refresh}
            >
              <span className="max-sm:sr-only">
                Repositories checked {rows.length} of {total}
                {incomplete && ' · Incomplete coverage'}
                {loading && ' · Loading…'}
              </span>
              <span className="sm:hidden" aria-hidden="true">
                {rows.length}/{total}
                {loading && ' loading…'}
                {!loading && ' checked'}
                {!loading && incomplete && ' · Partial'}
              </span>
            </StorageHeader>
            {rows.length > 0 && (
              <table
                aria-label="GitHub Actions storage by repository"
                className={cn(
                  'overflow-clip rounded-xl border border-line bg-surface tabular-nums',
                  'max-md:block',
                )}
              >
                <thead className="max-md:sr-only">
                  <tr>
                    <th scope="col" className="h-9 w-2/5 border-0 bg-inspector pl-5">
                      Repository
                    </th>
                    <th scope="col" className="h-9 border-0 bg-inspector text-right">
                      Artifacts
                    </th>
                    <th scope="col" className="h-9 w-1/4 border-0 bg-inspector text-right">
                      Caches
                    </th>
                    <th
                      scope="col"
                      aria-sort="descending"
                      className="h-9 border-0 bg-inspector pr-5 text-right"
                    >
                      Total
                    </th>
                  </tr>
                </thead>
                <tbody className="max-md:block">
                  {rows.map(({ repository, usage, error, retry }) => (
                    <RepositoryUsageRow
                      key={repository}
                      repository={repository}
                      usage={usage}
                      error={error}
                      onRetry={retry}
                      selection={selection}
                    />
                  ))}
                </tbody>
              </table>
            )}
          </div>
        )}
        {names.length < total && (
          <button
            type="button"
            disabled={loading}
            onClick={loadMore}
            className="scroll-mb-24 self-center text-xs max-md:min-h-10"
          >
            Load more repositories
          </button>
        )}
        {(!error || !!data) && (
          <CleanupActions
            selected={Array.from(selected.values())}
            scope={scope}
            onConfirm={(items) => select(items, false)}
          />
        )}
      </section>
    </>
  );
}
