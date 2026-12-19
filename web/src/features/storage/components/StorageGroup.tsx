import type { ReactNode } from 'react';

import { cn } from '../../../shared/lib/cn';

interface StorageGroupProps {
  title: string;
  label: string;
  count: number;
  checked: number;
  disabled?: boolean;
  filtered?: boolean;
  onSelect?: (checked: boolean) => void;
  children: ReactNode;
}

export function StorageGroup({
  title,
  label,
  count,
  checked,
  disabled,
  filtered,
  onSelect,
  children,
}: StorageGroupProps) {
  const selectable = !!onSelect && count > 0;
  const all = checked === count;
  const partial = checked > 0 && !all;
  return (
    <div>
      <label
        className={cn('flex min-h-10 items-center gap-2 bg-inspector px-2 py-1', 'tabular-nums', {
          'cursor-pointer hover:text-accent': selectable && !disabled,
        })}
      >
        {selectable && (
          <input
            ref={(input) => {
              if (input) input.indeterminate = partial;
            }}
            type="checkbox"
            aria-label={label}
            className="size-3.5 min-h-0 shrink-0 accent-accent"
            disabled={disabled}
            checked={all}
            onChange={(event) => onSelect(event.target.checked)}
          />
        )}
        <span
          role="heading"
          aria-level={3}
          className={cn('min-w-0 flex-1 font-semibold wrap-anywhere', {
            'pl-5.5': !!onSelect && !count,
          })}
        >
          {title}
        </span>
        {selectable && (
          <span aria-hidden="true" className="flex shrink-0 items-center gap-2 text-muted">
            <span>
              {checked} / {count}
            </span>
            <span
              className={cn('border-l border-line pl-2 text-right font-medium', {
                'w-20': !filtered,
                'w-26': filtered,
              })}
            >
              {all && 'Deselect '}
              {!all && 'Select '}
              {filtered && 'visible'}
              {!filtered && 'all'}
            </span>
          </span>
        )}
      </label>
      <section
        aria-label={title}
        tabIndex={0}
        className="ml-3.75 max-h-60 overflow-y-auto border-l border-line pl-2 max-md:pl-1"
      >
        {children}
      </section>
    </div>
  );
}
