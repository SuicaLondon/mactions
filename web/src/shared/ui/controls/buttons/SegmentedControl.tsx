import { cn } from '../../../lib/cn';

export function SegmentedControl<T extends string>({
  label,
  options,
  value,
  onChange,
  compact = false,
}: {
  label: string;
  options: readonly { value: T; label: string }[];
  value: T;
  onChange: (value: T) => void;
  compact?: boolean;
}) {
  return (
    <div
      className={cn(
        'inline-flex h-8 shrink-0 gap-0.5 rounded-lg bg-muted/10 p-0.5',
        'max-md:h-11 pointer-coarse:h-11',
      )}
      role="group"
      aria-label={label}
    >
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          aria-pressed={value === option.value}
          onClick={() => onChange(option.value)}
          className={cn(
            'h-7 min-h-7 rounded-md border-0 px-3 py-0 text-xs font-medium transition-colors',
            'max-md:h-10 max-md:min-h-10 pointer-coarse:h-10 pointer-coarse:min-h-10',
            'duration-150 hover:filter-none active:translate-y-0',
            'focus-visible:outline-offset-0 motion-reduce:transition-none',
            {
              'max-sm:px-1': compact,
              'bg-control text-foreground shadow-xs ring-1 ring-control-border':
                value === option.value,
              'bg-transparent text-muted shadow-none hover:bg-muted/10 hover:text-foreground':
                value !== option.value,
            },
          )}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}
