export const views = [
  { value: 'runners', label: 'Runners' },
  { value: 'runs', label: 'Runs' },
  { value: 'storage', label: 'Storage' },
] as const;

export type ActivityView = (typeof views)[number]['value'];
