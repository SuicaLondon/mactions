import { formatBytes, runnerBytes } from '../models/usage';
import type { RunnerUsage } from '../types/local-storage';

const categories = [
  ['installation', 'Installation'],
  ['workspaces', 'Workspaces'],
  ['temporary', 'Temporary files'],
  ['logs', 'Diagnostic logs'],
] as const;

export function RunnerUsageTable({ runners }: { runners: RunnerUsage[] }) {
  if (!runners.length) return <p className="my-4 text-center text-muted">No managed runners</p>;
  return (
    <table aria-label="Disk usage by managed runner" className="tabular-nums max-md:block">
      <thead className="max-md:sr-only">
        <tr>
          <th scope="col" className="w-1/4">
            Runner
          </th>
          {categories.map(([key, label]) => (
            <th key={key} scope="col" className="text-right">
              {label}
            </th>
          ))}
          <th scope="col" className="text-right">
            Total
          </th>
        </tr>
      </thead>
      <tbody className="max-md:block">
        {runners.map((runner) => (
          <tr key={runner.id} className="max-md:grid max-md:grid-cols-2 max-md:py-2">
            <td
              className="h-9.5 pl-3 max-md:col-start-1 max-md:h-auto max-md:pl-2"
              title={runner.name}
            >
              {runner.name}
              {runner.incomplete && <span className="ml-2 text-danger">Incomplete</span>}
            </td>
            {categories.map(([key, label]) => (
              <td key={key} className="h-9.5 text-right max-md:h-auto max-md:pt-2 max-md:text-left">
                <span className="block text-muted md:hidden">{label}</span>
                {formatBytes(runner[key])}
              </td>
            ))}
            <td className="h-auto text-right font-medium max-md:col-start-2 max-md:row-start-1 md:h-9.5">
              {formatBytes(runnerBytes(runner))}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
