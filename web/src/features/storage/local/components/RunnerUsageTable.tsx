import { Fragment, useState } from 'react';

import { cn } from '../../../../shared/lib/cn';
import { ChevronIcon } from '../../../../shared/ui/icons/ChevronIcon';
import { formatBytes } from '../../models/format-bytes';
import { storageAccess } from '../../session/access';
import type { CleanupItem } from '../../types/cleanup';
import { runnerBytes } from '../models/usage';
import type { RunnerUsage } from '../types/local-storage';
import { WorkspaceList } from './WorkspaceList';

const categories = [
  ['installation', 'Installation'],
  ['workspaces', 'Workspaces'],
  ['temporary', 'Temporary files'],
  ['logs', 'Diagnostic logs'],
] as const;

interface RunnerUsageTableProps {
  runners: RunnerUsage[];
  selected: Set<string>;
  onSelect: (items: CleanupItem[], checked: boolean) => void;
}

export function RunnerUsageTable({ runners, selected, onSelect }: RunnerUsageTableProps) {
  const [expanded, setExpanded] = useState<number>();
  let select: RunnerUsageTableProps['onSelect'] | undefined;
  if (storageAccess()) select = onSelect;
  function toggle(id: number) {
    if (expanded === id) setExpanded(undefined);
    else setExpanded(id);
  }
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
          <Fragment key={runner.id}>
            <tr className="max-md:grid max-md:grid-cols-2 max-md:py-2">
              <td
                className="h-9.5 pl-3 max-md:col-start-1 max-md:h-auto max-md:pl-2"
                title={runner.name}
              >
                <button
                  type="button"
                  aria-label={'Workspaces on ' + runner.name}
                  aria-expanded={expanded === runner.id}
                  onClick={() => toggle(runner.id)}
                  className={cn(
                    'inline-flex max-w-full items-center gap-1',
                    'border-0 bg-transparent px-0 shadow-none',
                  )}
                >
                  <ChevronIcon
                    className={cn('size-3.5 shrink-0', { 'rotate-90': expanded === runner.id })}
                  />
                  <span className="flex min-w-0 whitespace-nowrap">
                    {runner.name.length <= 16 && runner.name}
                    {runner.name.length > 16 && (
                      <>
                        <span className="truncate">{runner.name.slice(0, -8)}</span>
                        <span className="shrink-0">{runner.name.slice(-8)}</span>
                      </>
                    )}
                  </span>
                </button>
                {runner.incomplete && <span className="ml-2 text-danger">Incomplete</span>}
              </td>
              {categories.map(([key, label]) => (
                <td
                  key={key}
                  className="h-9.5 text-right max-md:h-auto max-md:pt-2 max-md:text-left"
                >
                  <span className="block text-muted md:hidden">{label}</span>
                  {formatBytes(runner[key])}
                </td>
              ))}
              <td className="h-auto text-right font-medium max-md:col-start-2 max-md:row-start-1 md:h-9.5">
                {formatBytes(runnerBytes(runner))}
              </td>
            </tr>
            {expanded === runner.id && (
              <tr className="max-md:block">
                <td
                  colSpan={6}
                  className="h-auto bg-surface font-normal whitespace-normal max-md:block"
                >
                  <WorkspaceList runner={runner} selected={selected} onSelect={select} />
                </td>
              </tr>
            )}
          </Fragment>
        ))}
      </tbody>
    </table>
  );
}
