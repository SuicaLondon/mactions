import { useState } from 'react';

import { cn } from '../../../../shared/lib/cn';
import { ErrorState } from '../../../../shared/ui/feedback/components/ErrorState';
import { ChevronIcon } from '../../../../shared/ui/icons/ChevronIcon';
import { formatBytes } from '../../models/format-bytes';
import type { GitHubSelection } from '../models/selection';
import { combinedBytes } from '../models/usage';
import type { RepositoryUsage } from '../types/usage';
import { RepositoryItems } from './RepositoryItems';

function measured(bytes: number | null | undefined) {
  if (bytes == null) return 'Unavailable';
  return formatBytes(bytes);
}

export function RepositoryUsageRow({
  repository,
  usage,
  selection,
  error,
  onRetry,
}: {
  repository: string;
  usage?: RepositoryUsage;
  selection?: GitHubSelection;
  error: Error | null;
  onRetry: () => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const limit = usage?.cache_limit;
  const caches = usage?.caches;
  return (
    <>
      <tr className="max-md:grid max-md:grid-cols-2 max-md:py-2">
        <td className="h-auto py-2 pl-3 wrap-anywhere whitespace-normal max-md:col-start-1 max-md:pl-2">
          <button
            type="button"
            className={cn(
              'max-w-full justify-start border-0 bg-transparent p-0 text-left',
              'wrap-anywhere whitespace-normal shadow-none max-md:min-h-10',
              'pointer-coarse:min-h-10',
            )}
            aria-expanded={expanded}
            onClick={() => setExpanded(!expanded)}
          >
            <ChevronIcon className={cn('size-3.5 text-muted', { 'rotate-90': expanded })} />
            <span>{repository}</span>
          </button>
          {error && !usage && (
            <ErrorState
              title={'Could not read storage in ' + repository}
              error={error}
              onRetry={onRetry}
            />
          )}
          {usage?.messages.map((message) => (
            <span key={message} className="block font-normal text-danger">
              {message}
            </span>
          ))}
        </td>
        <td className="h-auto text-right max-md:text-left">
          <span className="block text-muted md:hidden">Artifacts</span>
          {measured(usage?.artifacts)}
        </td>
        <td className="h-auto py-2 text-right whitespace-normal max-md:text-left">
          <span className="block text-muted md:hidden">Caches</span>
          <span>{measured(caches)}</span>
          {caches != null && !!limit && (
            <>
              <span className="text-muted"> of {formatBytes(limit)}</span>
              <div
                role="meter"
                aria-label={repository + ' cache usage'}
                aria-valuemin={0}
                aria-valuemax={limit}
                aria-valuenow={Math.min(caches, limit)}
                aria-valuetext={formatBytes(caches) + ' of ' + formatBytes(limit)}
                className="mt-1 ml-auto flex h-1.5 overflow-hidden rounded-sm bg-muted/10 max-md:ml-0"
              >
                <span
                  className="bg-accent-fill"
                  style={{ width: Math.min(1, caches / limit) * 100 + '%' }}
                />
              </div>
            </>
          )}
        </td>
        <td className="h-auto text-right font-medium max-md:col-start-2 max-md:row-start-1">
          {measured(combinedBytes(usage))}
          {!!usage?.messages.length && <span className="block text-danger">Partial</span>}
        </td>
      </tr>
      {expanded && (
        <tr className="max-md:block">
          <td
            colSpan={4}
            className={cn(
              'h-auto bg-inspector py-2 pl-3 font-normal whitespace-normal',
              'max-md:block max-md:px-2',
            )}
          >
            <RepositoryItems repository={repository} selection={selection} />
          </td>
        </tr>
      )}
    </>
  );
}
