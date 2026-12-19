import { useState } from 'react';

import { cn } from '../../../../shared/lib/cn';
import { ErrorState } from '../../../../shared/ui/feedback/components/ErrorState';
import { ChevronIcon } from '../../../../shared/ui/icons/ChevronIcon';
import { SvgIcon } from '../../../../shared/ui/icons/SvgIcon';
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
      <tr
        className={cn(
          'bg-surface hover:bg-accent/5 max-md:grid max-md:grid-cols-4',
          'max-md:items-center max-md:border-line max-md:py-2 max-md:not-first:border-t',
        )}
      >
        <td
          className={cn(
            'h-14 border-b-0 border-line pl-5 wrap-anywhere whitespace-normal md:border-t',
            'max-md:col-span-3 max-md:h-auto max-md:pr-0 max-md:pl-3',
          )}
        >
          <button
            type="button"
            className={cn(
              'min-h-10 w-full scroll-my-20 justify-start gap-2 border-0 bg-transparent',
              'p-0 text-left text-sm font-medium wrap-anywhere whitespace-normal shadow-none',
              'hover:text-accent aria-expanded:text-accent',
            )}
            aria-expanded={expanded}
            onClick={() => setExpanded(!expanded)}
          >
            <ChevronIcon
              className={cn(
                'size-4 text-muted transition-transform duration-150',
                'motion-reduce:transition-none',
                { 'rotate-90': expanded },
              )}
            />
            <SvgIcon className="size-4.5 text-muted">
              <path d="M5 18V5a2 2 0 0 1 2-2h12v18H7a2.5 2.5 0 0 1 0-5h12M9 7v5" />
            </SvgIcon>
            <span className="min-w-0">{repository}</span>
          </button>
          {error && !usage && (
            <ErrorState
              title={'Could not read storage in ' + repository}
              error={error}
              onRetry={onRetry}
            />
          )}
          {usage?.messages.map((message) => (
            <span key={message} className="block pb-2 font-normal text-danger">
              {message}
            </span>
          ))}
        </td>
        <td
          className={cn(
            'h-auto border-b-0 border-line text-right md:border-t',
            'max-md:col-span-2 max-md:self-start max-md:py-2 max-md:text-left',
          )}
        >
          <span className="mb-0.5 block text-muted md:hidden">Artifacts</span>
          {measured(usage?.artifacts)}
        </td>
        <td
          className={cn(
            'h-auto border-b-0 border-line py-2 text-right whitespace-normal md:border-t',
            'max-md:col-span-2 max-md:text-left',
          )}
        >
          <span className="mb-0.5 block text-muted md:hidden">Caches</span>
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
                className={cn(
                  'mt-1.5 ml-auto flex h-1.5 max-w-40 overflow-hidden rounded-sm',
                  'bg-muted/15 max-md:ml-0',
                )}
              >
                <span
                  className="bg-storage-teal"
                  style={{ width: Math.min(1, caches / limit) * 100 + '%' }}
                />
              </div>
            </>
          )}
        </td>
        <td
          className={cn(
            'h-auto border-b-0 border-line pr-5 text-right font-semibold md:border-t',
            'max-md:col-start-4 max-md:row-start-1 max-md:pr-3 max-md:pl-0',
            'max-md:wrap-anywhere max-md:whitespace-normal',
          )}
        >
          {measured(combinedBytes(usage))}
          {!!usage?.messages.length && <span className="block text-danger">Partial</span>}
        </td>
      </tr>
      {expanded && (
        <tr className="max-md:block">
          <td
            colSpan={4}
            className={cn(
              'relative h-auto overflow-visible border-b-0 p-0 font-normal whitespace-normal',
              'max-md:block',
            )}
          >
            <RepositoryItems repository={repository} selection={selection} />
          </td>
        </tr>
      )}
    </>
  );
}
