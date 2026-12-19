import { formatDateTime, parseTimestamp } from '../../../../shared/lib/date';
import { matchesAge, type StorageAge } from '../../models/age';
import { cleanupKey } from '../../models/cleanup-key';
import { formatBytes } from '../../models/format-bytes';
import {
  cleanupItem,
  type GitHubSelection,
  type ResourceKind,
  resourceLabels,
} from '../models/selection';
import type { StorageListing } from '../types/items';

interface StorageItemListProps {
  kind: ResourceKind;
  disabled: boolean;
  listing: StorageListing;
  repository: string;
  selection?: GitHubSelection;
  days: StorageAge;
  scannedAt: number;
}

export function StorageItemList({
  kind,
  disabled,
  listing,
  days,
  scannedAt,
  repository,
  selection,
}: StorageItemListProps) {
  const { title, dateLabel } = resourceLabels[kind];
  const { error } = listing;
  const items = listing.items
    .map((item) => ({ ...item, timestamp: parseTimestamp(item.date) }))
    .filter(({ timestamp }) => matchesAge(timestamp?.getTime(), days, scannedAt));
  const visible = items.map((item) => cleanupItem(repository, kind, item));
  return (
    <div>
      <header className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="m-0 text-xs font-semibold">{title}</h3>
        {selection && visible.length > 0 && (
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              disabled={disabled}
              aria-label={`Select visible ${title.toLowerCase()} in ${repository}`}
              checked={visible.every((item) => selection.selected.has(cleanupKey(item)))}
              onChange={(event) => selection.select(visible, event.target.checked)}
            />
            Select visible {title.toLowerCase()}
          </label>
        )}
      </header>
      {error && <p className="mt-1 mb-0 wrap-anywhere text-danger">Incomplete. {error}</p>}
      {!error && !items.length && (
        <p className="my-1 text-muted">
          No {!!listing.items.length && 'matching '}
          {title.toLowerCase()}
        </p>
      )}
      {!!items.length && (
        <ul className="m-0 max-h-64 list-none overflow-y-auto p-0">
          {items.map(({ id, name, bytes, date, ref, timestamp }, index) => {
            const item = visible[index];
            return (
              <li
                key={id}
                className="flex min-h-9.5 flex-wrap items-center gap-x-2 border-b border-line py-2"
              >
                {selection && (
                  <input
                    type="checkbox"
                    disabled={disabled && !selection.selected.has(cleanupKey(item))}
                    aria-label={item.name}
                    checked={selection.selected.has(cleanupKey(item))}
                    onChange={(event) => selection.select([item], event.target.checked)}
                  />
                )}
                <div className="min-w-0 flex-1 wrap-anywhere">
                  <span className="font-medium">{name}</span>
                  <span className="ml-2 text-muted">#{id}</span>
                  {ref && <span className="ml-2 text-muted">{ref}</span>}
                </div>
                {timestamp && (
                  <time
                    dateTime={date ?? undefined}
                    className="text-muted max-md:order-last max-md:basis-full"
                  >
                    {dateLabel} {formatDateTime(timestamp)}
                  </time>
                )}
                {!timestamp && <span className="text-muted">Date unavailable</span>}
                <span className="w-18 text-right">{formatBytes(bytes)}</span>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
