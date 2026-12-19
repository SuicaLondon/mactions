import { cn } from '../../../shared/lib/cn';
import { PendingLabel } from '../../../shared/ui/controls/buttons/PendingLabel';
import { ModalDialog } from '../../../shared/ui/dialog/components/ModalDialog';
import { TrashIcon } from '../../../shared/ui/icons/TrashIcon';
import { cleanupKey } from '../models/cleanup-key';
import { formatBytes } from '../models/format-bytes';
import type { CleanupItem } from '../types/cleanup';

interface CleanupReviewProps {
  items: CleanupItem[];
  pending: boolean;
  disabled?: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}

export function CleanupReview({
  items,
  pending,
  onCancel,
  onConfirm,
  disabled,
}: CleanupReviewProps) {
  const bytes = items.reduce((sum, item) => sum + item.bytes, 0);
  return (
    <ModalDialog
      onClose={() => {
        if (!pending) onCancel();
      }}
    >
      {(titleId) => (
        <>
          <h2 id={titleId} className="mb-1 flex items-center gap-2">
            <TrashIcon className="size-4.5 text-danger" />
            Delete selected items?
          </h2>
          <p className="mt-0 mb-4 text-muted tabular-nums">
            {items.length} item{items.length !== 1 && 's'} · Estimated space: {formatBytes(bytes)}
          </p>
          <ul
            aria-label="Selected items"
            tabIndex={0}
            className={cn(
              'm-0 max-h-64 list-none divide-y divide-line overflow-y-auto',
              'rounded-lg border border-line bg-surface p-0',
            )}
          >
            {items.map((item) => (
              <li
                key={cleanupKey(item)}
                className="flex min-h-9.5 items-baseline justify-between gap-3 px-3 py-2.5"
              >
                <span className="min-w-0 wrap-anywhere">{item.name}</span>
                <span className="shrink-0 font-medium tabular-nums">{formatBytes(item.bytes)}</span>
              </li>
            ))}
          </ul>
          <p className="mt-3 mb-0 text-muted">
            This cannot be undone.
            {items.some((item) => item.kind === 'artifact') && (
              <strong className="mt-1 block font-medium text-danger">
                Deleted artifacts cannot be restored.
              </strong>
            )}
          </p>
          <div className="mt-6 flex justify-end gap-2">
            <button
              type="button"
              className="min-w-20"
              autoFocus
              disabled={pending}
              onClick={onCancel}
            >
              Cancel
            </button>
            <button
              type="button"
              className="button-destructive"
              disabled={pending || disabled}
              aria-busy={pending}
              onClick={onConfirm}
            >
              <PendingLabel pending={pending} idle="Delete selected" busy="Deleting…" />
            </button>
          </div>
        </>
      )}
    </ModalDialog>
  );
}
