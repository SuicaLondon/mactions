import type { StorageAge } from '../models/age';

const cutoffs = [7, 30, 90] as const;

interface StorageAgeFilterProps {
  label: string;
  days: StorageAge;
  onChange: (days: StorageAge) => void;
}

export function StorageAgeFilter({ label, days, onChange }: StorageAgeFilterProps) {
  return (
    <label className="flex items-center gap-2 text-muted">
      <span className="max-sm:sr-only">{label}</span>
      <select
        className="max-md:min-h-10 pointer-coarse:min-h-10"
        aria-label={label}
        value={days}
        onChange={(event) => {
          const next = Number(event.target.value);
          onChange(cutoffs.find((value) => value === next) ?? 0);
        }}
      >
        <option value={0}>All ages</option>
        {cutoffs.map((value) => (
          <option key={value} value={value}>
            Older than {value} days
          </option>
        ))}
      </select>
    </label>
  );
}
