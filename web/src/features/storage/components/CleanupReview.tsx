import { PendingLabel } from '../../../shared/ui/controls/buttons/PendingLabel';
import { ModalDialog } from '../../../shared/ui/dialog/components/ModalDialog';
import { formatBytes } from '../models/usage';
import type { CleanupItem } from '../types/cleanup';

interface CleanupReviewProps {
  items: CleanupItem[];
  pending: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}

export function CleanupReview({ items, pending, onCancel, onConfirm }: CleanupReviewProps) {
  const bytes = items.reduce((sum, item) => sum + item.bytes, 0);
  return (
    <ModalDialog
      onClose={() => {
        if (!pending) onCancel();
      }}
    >
      {(titleId) => (
        <>
          <h2 id={titleId}>Delete selected items?</h2>
          <p>
            {items.length} item{items.length !== 1 && 's'} · Estimated space: {formatBytes(bytes)}
          </p>
          <ul className="m-0 max-h-64 list-none overflow-y-auto p-0">
            {items.map(({ id, name, bytes }) => (
              <li key={id} className="flex justify-between gap-2 border-b border-line py-2">
                <span className="wrap-anywhere">{name}</span>
                <span className="shrink-0 tabular-nums">{formatBytes(bytes)}</span>
              </li>
            ))}
          </ul>
          <p className="text-muted">This cannot be undone.</p>
          <div className="mt-6 flex justify-end gap-2">
            <button type="button" autoFocus disabled={pending} onClick={onCancel}>
              Cancel
            </button>
            <button
              type="button"
              className="button-destructive"
              disabled={pending}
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
