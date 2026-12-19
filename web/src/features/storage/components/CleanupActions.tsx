import { useState } from 'react';

import { cn } from '../../../shared/lib/cn';
import { LockIcon } from '../../../shared/ui/icons/LockIcon';
import type { Scope } from '../../actions/data/types/activity-types';
import { useCleanup } from '../hooks/use-cleanup';
import { cleanupKey } from '../models/cleanup-key';
import { formatBytes } from '../models/format-bytes';
import { storageAccess } from '../session/access';
import type { CleanupItem, CleanupRequest } from '../types/cleanup';
import { CleanupReview } from './CleanupReview';

interface CleanupActionsProps {
  selected: CleanupItem[];
  scope?: Scope;
  disabled?: boolean;
  onConfirm: (items: CleanupItem[]) => void;
}

const labels = { deleted: 'Deleted', skipped: 'Skipped', failed: 'Failed', unknown: 'Unknown' };
const footerClasses = cn(
  'sticky bottom-0 z-10 mt-auto flex min-h-16 shrink-0 items-center gap-3',
  'rounded-t-xl border border-b-0 border-line bg-surface px-5 py-3 max-sm:px-3',
);

export function CleanupActions({
  selected,
  scope,
  onConfirm,
  disabled = false,
}: CleanupActionsProps) {
  const [review, setReview] = useState<CleanupRequest>();
  const { mutate, latest } = useCleanup(scope);
  if (!storageAccess())
    return (
      <footer className={cn(footerClasses, 'text-muted')}>
        <LockIcon className="size-4" />
        <p className="m-0">
          Read-only. Open mactions on this Mac with{' '}
          <code className="font-medium text-foreground">mactions open</code> to enable cleanup.
        </p>
      </footer>
    );

  const bytes = selected.reduce((sum, item) => sum + item.bytes, 0);
  const outcomes = latest?.data ?? latest?.variables?.previous ?? [];
  const failed = outcomes.filter((item) => item.status === 'failed');
  const pending = latest?.status === 'pending';
  let current = review;
  if (pending) current = latest.variables;
  function confirm() {
    if (!review || pending || disabled) return;
    mutate(review);
    onConfirm(review.items);
    setReview(undefined);
  }

  return (
    <>
      {outcomes.length > 0 && (
        <section
          aria-label="Cleanup results"
          aria-live="polite"
          className={cn({ 'pb-20': outcomes.some((item) => item.status !== 'deleted') })}
        >
          <header className="mb-2 flex flex-wrap items-center justify-between gap-2">
            <h3 className="m-0 text-sm font-semibold">Cleanup results</h3>
            {failed.length > 0 && (
              <button
                className="scroll-mb-24 max-md:min-h-10 pointer-coarse:min-h-10"
                disabled={disabled}
                type="button"
                onClick={() =>
                  setReview({
                    items: failed,
                    previous: outcomes.filter((item) => item.status !== 'failed'),
                  })
                }
              >
                Retry failed
              </button>
            )}
          </header>
          <ul
            tabIndex={0}
            aria-label="Cleanup outcomes"
            className={cn(
              'm-0 max-h-64 list-none divide-y divide-line overflow-y-auto',
              'rounded-xl border border-line bg-surface p-0',
            )}
          >
            {outcomes.map((item) => (
              <li key={cleanupKey(item)} className="flex items-start gap-3 px-4 py-3">
                <div className="min-w-0 flex-1 wrap-anywhere">
                  {item.name}
                  {item.message && <p className="mt-1 mb-0 text-muted">{item.message}</p>}
                </div>
                <strong
                  className={cn('font-medium', {
                    'text-danger': item.status === 'failed' || item.status === 'unknown',
                    'text-muted': item.status === 'skipped',
                  })}
                >
                  {labels[item.status]}
                </strong>
              </li>
            ))}
          </ul>
        </section>
      )}
      <footer className={cn(footerClasses)}>
        <div
          role="status"
          aria-atomic="true"
          className={cn(
            'flex flex-1 gap-x-3 gap-y-0.5 tabular-nums',
            'max-sm:flex-col sm:items-center',
          )}
        >
          <strong className="font-semibold">{selected.length} selected</strong>
          <span className="text-muted">{formatBytes(bytes)} estimated</span>
        </div>
        <button
          className="min-h-8 button-primary px-4 max-md:min-h-10 pointer-coarse:min-h-10"
          type="button"
          disabled={disabled || !selected.length}
          onClick={() => setReview({ items: selected })}
        >
          Review cleanup
        </button>
      </footer>
      {!!current && (
        <CleanupReview
          items={current.items}
          pending={pending}
          disabled={disabled}
          onCancel={() => setReview(undefined)}
          onConfirm={confirm}
        />
      )}
    </>
  );
}
