import type { ReactNode } from 'react';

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
      <h2 className="m-0 text-base font-semibold max-sm:text-sm">{title}</h2>
      {error && <UpdateFailedIndicator error={error} retrying={refreshing} onRetry={onRefresh} />}
      {!error && (
        <span role="status" className="text-right text-muted tabular-nums">
          {children}
        </span>
      )}
    </header>
  );
}
