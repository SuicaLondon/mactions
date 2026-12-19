import type { ReactNode } from 'react';

import { cn } from '../../../shared/lib/cn';
import { UpdateFailedIndicator } from '../../../shared/ui/feedback/components/UpdateFailedIndicator';

interface StorageHeaderProps {
  title: string;
  error: Error | null;
  refreshing: boolean;
  onRefresh: () => void;
  children: ReactNode;
}

export function StorageHeader({
  title,
  error,
  refreshing,
  onRefresh,
  children,
}: StorageHeaderProps) {
  return (
    <header className="mb-2.5 flex min-h-6 items-center justify-between gap-2">
      <div className="grid items-center gap-x-3">
        <h2
          className={cn('col-start-1 row-start-1 m-0 text-base font-semibold max-sm:text-sm', {
            'max-sm:sr-only': !!error,
          })}
        >
          {title}
        </h2>
        <UpdateFailedIndicator
          className="col-start-1 row-start-1 sm:col-start-2"
          error={error}
          retrying={refreshing}
          onRetry={onRefresh}
        />
      </div>
      <span role="status" className="text-right text-muted tabular-nums">
        {children}
      </span>
    </header>
  );
}
