import { useState } from 'react';

import { useCleanup } from '../hooks/use-cleanup';
import { storageAccess } from '../models/access';
import { cleanupKey } from '../models/cleanup-key';
import type { CleanupItem, CleanupResult } from '../types/cleanup';
import { CleanupReview } from './CleanupReview';

interface CleanupActionsProps {
  selected: CleanupItem[];
  onComplete: () => void;
}

const labels = { deleted: 'Deleted', skipped: 'Skipped', failed: 'Failed', unknown: 'Unknown' };

export function CleanupActions({ selected, onComplete }: CleanupActionsProps) {
  const [review, setReview] = useState<{ items: CleanupItem[]; retry?: boolean }>();
  const [outcomes, setOutcomes] = useState<(CleanupItem & CleanupResult)[]>([]);
  const { mutate, isPending } = useCleanup();
  if (!storageAccess())
    return (
      <p className="text-muted">
        Read-only. Open mactions on this Mac with <code>mactions open</code> to enable cleanup.
      </p>
    );

  const failed = outcomes.filter((item) => item.status === 'failed');
  function confirm() {
    if (!review || isPending) return;
    mutate(review.items, {
      onSuccess: (results) => {
        const updated = review.items.map((item, index) => ({ ...item, ...results[index] }));
        if (review.retry) {
          const previous = outcomes.filter((item) => item.status !== 'failed');
          setOutcomes([...previous, ...updated]);
        } else {
          setOutcomes(updated);
          onComplete();
        }
        setReview(undefined);
      },
    });
  }

  return (
    <>
      <div className="mt-3 flex items-center justify-end gap-3">
        <span className="text-muted">{selected.length} selected</span>
        <button
          type="button"
          disabled={!selected.length}
          onClick={() => setReview({ items: selected })}
        >
          Review cleanup
        </button>
      </div>
      {outcomes.length > 0 && (
        <section aria-label="Cleanup results" aria-live="polite" className="pb-24">
          <header className="mb-2 flex flex-wrap items-center justify-between gap-2">
            <h3 className="m-0 text-sm font-semibold">Cleanup results</h3>
            {failed.length > 0 && (
              <button
                className="scroll-mb-24"
                type="button"
                onClick={() => setReview({ items: failed, retry: true })}
              >
                Retry failed
              </button>
            )}
          </header>
          <ul className="m-0 max-h-64 list-none overflow-y-auto p-0">
            {outcomes.map((item) => (
              <li key={cleanupKey(item)} className="flex flex-wrap gap-2 border-b border-line py-2">
                <span className="grow wrap-anywhere">{item.name}</span>
                <strong>{labels[item.status]}</strong>
                {item.message && <span className="w-full text-muted">{item.message}</span>}
              </li>
            ))}
          </ul>
        </section>
      )}
      {!!review && (
        <CleanupReview
          items={review.items}
          pending={isPending}
          onCancel={() => setReview(undefined)}
          onConfirm={confirm}
        />
      )}
    </>
  );
}
