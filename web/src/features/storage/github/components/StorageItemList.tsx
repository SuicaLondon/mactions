import { cn } from '../../../../shared/lib/cn';
import { formatDateTime, parseTimestamp } from '../../../../shared/lib/date';
import { StorageGroup } from '../../components/StorageGroup';
import { matchesAge, type StorageAge } from '../../models/age';
import { cleanupKey } from '../../models/cleanup-key';
import { formatBytes } from '../../models/format-bytes';
import { storageItemClasses } from '../../models/list-classes';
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
  let selectAll;
  if (selection) selectAll = (checked: boolean) => selection.select(visible, checked);
  return (
    <StorageGroup
      title={title}
      label={'Select visible ' + title.toLowerCase() + ' in ' + repository}
      count={visible.length}
      checked={visible.filter((item) => selection?.selected.has(cleanupKey(item))).length}
      disabled={disabled}
      filtered={days !== 0 || !!error}
      onSelect={selectAll}
    >
      {error && <p className="mt-1 mb-0 wrap-anywhere text-danger">Incomplete. {error}</p>}
      {!error && !items.length && (
        <p className="m-0 p-2 text-muted">
          No {!!listing.items.length && 'matching '}
          {title.toLowerCase()}
        </p>
      )}
      {!!items.length && (
        <ul className="m-0 list-none divide-y divide-line p-0">
          {items.map(({ id, name, bytes, date, ref, timestamp }, index) => {
            const item = visible[index];
            const checked = selection?.selected.has(cleanupKey(item)) ?? false;
            return (
              <li key={id}>
                <label
                  className={cn(storageItemClasses, {
                    'cursor-pointer hover:bg-accent/5': !!selection && (!disabled || checked),
                    'bg-accent/10': checked,
                  })}
                >
                  {selection && (
                    <input
                      className="size-3.5 min-h-0 shrink-0 scroll-my-12 accent-accent"
                      type="checkbox"
                      disabled={disabled && !checked}
                      aria-label={item.name}
                      checked={checked}
                      onChange={(event) => selection.select([item], event.target.checked)}
                    />
                  )}
                  <span className="flex min-w-0 grow flex-wrap items-center justify-between gap-1">
                    <span className="min-w-0 flex-1 wrap-anywhere">
                      <span className="font-medium">{name}</span>
                      <span className="ml-2 text-muted">#{id}</span>
                      {ref && <span className="ml-2 text-muted">{ref}</span>}
                    </span>
                    {timestamp && (
                      <time dateTime={date ?? undefined} className="text-muted max-md:basis-full">
                        {dateLabel} {formatDateTime(timestamp)}
                      </time>
                    )}
                    {!timestamp && (
                      <span className="text-muted max-md:basis-full">Date unavailable</span>
                    )}
                  </span>
                  <span className="w-16 shrink-0 text-right">{formatBytes(bytes)}</span>
                </label>
              </li>
            );
          })}
        </ul>
      )}
    </StorageGroup>
  );
}
