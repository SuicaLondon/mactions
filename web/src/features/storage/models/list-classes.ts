import { cn } from '../../../shared/lib/cn';

// The 8px row padding places each group one step in from its disclosure.
export const storageDetailClasses = cn(
  'border-t border-line bg-inspector pr-3 pb-2 pl-9 max-md:pr-1 max-md:pl-6',
);

export const storageFilterClasses = cn(
  'flex min-h-12 flex-wrap items-center justify-between gap-x-2 border-b',
  'border-line px-2',
);

export const storageItemClasses = cn(
  'flex min-h-10 items-center gap-2 rounded-md px-2 py-1.5 max-md:min-h-11',
);
