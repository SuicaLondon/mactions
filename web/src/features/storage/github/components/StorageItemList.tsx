import { formatDateTime, parseTimestamp } from '../../../../shared/lib/date';
import { matchesAge, type StorageAge } from '../../models/age';
import { formatBytes } from '../../models/usage';
import type { StorageListing } from '../types/items';

interface StorageItemListProps {
  title: 'Artifacts' | 'Caches';
  listing: StorageListing;
  days: StorageAge;
  scannedAt: number;
}

export function StorageItemList({ title, listing, days, scannedAt }: StorageItemListProps) {
  let dateLabel = 'Created';
  if (title === 'Caches') dateLabel = 'Last accessed';
  const { error } = listing;
  const items = listing.items
    .map((item) => ({ ...item, timestamp: parseTimestamp(item.date) }))
    .filter(({ timestamp }) => matchesAge(timestamp?.getTime(), days, scannedAt));
  return (
    <div>
      <h3 className="m-0 text-xs font-semibold">{title}</h3>
      {error && <p className="mt-1 mb-0 wrap-anywhere text-danger">Incomplete. {error}</p>}
      {!error && !items.length && (
        <p className="my-1 text-muted">
          No {!!listing.items.length && 'matching '}
          {title.toLowerCase()}
        </p>
      )}
      {!!items.length && (
        <ul className="m-0 max-h-64 list-none overflow-y-auto p-0">
          {items.map(({ id, name, bytes, date, ref, timestamp }) => {
            return (
              <li
                key={id}
                className="flex min-h-9.5 flex-wrap items-center gap-x-2 border-b border-line py-2"
              >
                <div className="min-w-0 flex-1 wrap-anywhere">
                  <span className="font-medium">{name}</span>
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
