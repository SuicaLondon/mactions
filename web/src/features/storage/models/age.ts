import { isBefore, milliseconds, subMilliseconds } from 'date-fns';

export type StorageAge = 0 | 7 | 30 | 90;

export function matchesAge(timestamp: number | undefined, days: StorageAge, now: number) {
  if (days === 0) return true;
  return (
    timestamp !== undefined && isBefore(timestamp, subMilliseconds(now, milliseconds({ days })))
  );
}
