import { useState } from 'react';

import { cn } from '../../../../shared/lib/cn';
import { RefreshButton } from '../../../../shared/ui/controls/buttons/RefreshButton';
import { ErrorState } from '../../../../shared/ui/feedback/components/ErrorState';
import { UpdateFailedIndicator } from '../../../../shared/ui/feedback/components/UpdateFailedIndicator';
import { Skeleton } from '../../../../shared/ui/loading/components/Skeleton';
import { SkeletonLine } from '../../../../shared/ui/loading/components/SkeletonLine';
import type { Scope } from '../../../actions/data/types/activity-types';
import { CleanupActions } from '../../components/CleanupActions';
import { cleanupKey } from '../../models/cleanup-key';
import { storageAccess } from '../../session/access';
import type { CleanupItem } from '../../types/cleanup';
import { useGitHubStorage } from '../hooks/use-github-storage';
import type { GitHubSelection } from '../models/selection';
import { repositoryTotals } from '../models/usage';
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
  if (!data && error)
    return <ErrorState title="Could not list repositories" error={error} onRetry={refresh} />;
  const loading = repositories.isFetching || summaries.some((summary) => summary.isFetching);
  const { rows, artifacts, caches, limitErrors, total, incomplete, scanFailed, refreshError } =
    repositoryTotals(names, summaries, data, error);
  return (
    <section aria-label="GitHub storage" className="flex flex-col gap-4 text-xs">
      <header className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="m-0 text-base font-semibold">GitHub Actions storage</h2>
        <UpdateFailedIndicator
          className="ml-auto max-md:order-last max-md:basis-full max-md:justify-end"
          error={refreshError}
          retrying={loading}
          onRetry={refresh}
        />
        <RefreshButton label="Refresh GitHub storage" disabled={loading} onClick={refresh} />
      </header>
      {data?.messages.map((message) => (
        <p key={message} className="m-0 text-danger">
          Incomplete coverage. {message}
        </p>
      ))}
      {(scanFailed || limitErrors.size > 0) && (
        <p className="m-0 text-muted">
          Check Actions read access, then refresh GitHub storage to retry failed requests.
        </p>
      )}
      {loading && !rows.length && (
        <Skeleton label="Loading GitHub storage">
          <span className="text-muted">Reading repository usage…</span>
          <SkeletonLine className="my-2 h-3 w-full" />
          <SkeletonLine className="mt-6 h-12 w-full" />
        </Skeleton>
      )}
      {!!data && total === 0 && (
        <p className="text-center text-muted">No repositories found in this scope</p>
      )}
      {rows.length > 0 && (
        <>
          <div className="flex flex-wrap items-center gap-x-4 gap-y-2 tabular-nums">
            <strong className="font-semibold">Artifacts {artifacts}</strong>
            <strong className="font-semibold">Caches {caches}</strong>
            <span role="status" className="text-muted">
              Repositories checked {rows.length} of {total}
              {!!incomplete && ' · Incomplete coverage'}
              <span className={cn({ invisible: !loading })}> · Loading…</span>
            </span>
          </div>
          <p className="m-0 text-muted">
            Totals compare the visible repositories. They do not represent account billing.
          </p>
          {Array.from(limitErrors, (message) => (
            <p key={message} className="m-0 text-muted">
              Some cache limits are unavailable. {message}
            </p>
          ))}
          <table
            aria-label="GitHub Actions storage by repository"
            className="tabular-nums max-md:block"
          >
            <thead className="max-md:sr-only">
              <tr>
                <th scope="col" className="w-2/5">
                  Repository
                </th>
                <th scope="col" className="text-right">
                  Artifacts
                </th>
                <th scope="col" className="text-right">
                  Caches
                </th>
                <th scope="col" aria-sort="descending" className="text-right">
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
        </>
      )}
      {names.length < total && (
        <button type="button" disabled={loading} onClick={loadMore} className="self-center text-xs">
          Load more repositories
        </button>
      )}
      <CleanupActions
        selected={Array.from(selected.values())}
        scope={scope}
        onConfirm={(items) => select(items, false)}
      />
    </section>
  );
}
