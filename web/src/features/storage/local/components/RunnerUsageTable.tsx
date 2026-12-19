import { Fragment, useState } from 'react';

import { cn } from '../../../../shared/lib/cn';
import { ChevronIcon } from '../../../../shared/ui/icons/ChevronIcon';
import { ServerIcon } from '../../../../shared/ui/icons/ServerIcon';
import { formatBytes } from '../../models/format-bytes';
import { storageAccess } from '../../session/access';
import type { CleanupItem } from '../../types/cleanup';
import { runnerBytes } from '../models/usage';
import type { RunnerUsage } from '../types/local-storage';
import { WorkspaceList } from './WorkspaceList';

const categories = [
  ['workspaces', 'Workspaces'],
  ['temporary', 'Temporary files'],
  ['logs', 'Diagnostic logs'],
  ['installation', 'Installation'],
] as const;

const categoryClasses = {
  workspaces: 'bg-accent',
  temporary: 'bg-storage-teal',
  logs: 'bg-muted/60',
  installation: 'bg-storage-violet',
};

interface RunnerUsageTableProps {
  runners: RunnerUsage[];
  disabled: boolean;
  selected: Set<string>;
  onSelect: (items: CleanupItem[], checked: boolean) => void;
}

export function RunnerUsageTable({ runners, selected, onSelect, disabled }: RunnerUsageTableProps) {
  const [expanded, setExpanded] = useState(() => new Set<number>());
  let select: RunnerUsageTableProps['onSelect'] | undefined;
  if (storageAccess()) select = onSelect;
  function toggle(id: number) {
    setExpanded((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }
  if (!runners.length) return <p className="my-6 text-center text-muted">No managed runners</p>;
  const ranked = [...runners].sort((a, b) => runnerBytes(b) - runnerBytes(a));
  const largest = Math.max(1, runnerBytes(ranked[0]));
  return (
    <table aria-label="Disk usage by managed runner" className="tabular-nums max-md:block">
      <thead className="max-md:sr-only">
        <tr>
          <th scope="col" className="h-9 w-1/4 bg-inspector pl-5">
            Runner
          </th>
          {categories.map(([key, label]) => (
            <th key={key} scope="col" className="bg-inspector px-1 text-right">
              <span className={cn('mr-1.5 inline-block size-2 rounded-xs', categoryClasses[key])} />
              {label}
            </th>
          ))}
          <th scope="col" aria-sort="descending" className="w-1/5 bg-inspector pr-5 text-right">
            Runner total
          </th>
        </tr>
      </thead>
      <tbody className="max-md:block">
        {ranked.map((runner) => (
          <Fragment key={runner.id}>
            <tr
              className={cn(
                'bg-surface hover:bg-inspector max-md:grid max-md:grid-cols-2 max-md:pb-3',
                'max-md:border-b max-md:border-line max-md:last:border-0',
                { 'bg-inspector': expanded.has(runner.id) },
              )}
            >
              <td
                className="h-14 border-line pl-5 max-md:h-auto max-md:border-0 max-md:pr-0 max-md:pl-3"
                title={runner.name}
              >
                <button
                  type="button"
                  aria-label={'Workspaces on ' + runner.name}
                  aria-describedby={'storage-runner-' + runner.id}
                  aria-expanded={expanded.has(runner.id)}
                  onClick={() => toggle(runner.id)}
                  className={cn(
                    'min-h-11 w-full justify-start gap-2 border-0 bg-transparent p-0 text-left',
                    'shadow-none outline-offset-0 hover:text-accent max-md:min-h-13',
                    'aria-expanded:text-accent',
                  )}
                >
                  <ChevronIcon
                    className={cn(
                      'size-4 text-muted transition-transform duration-150',
                      'motion-reduce:transition-none',
                      { 'rotate-90': expanded.has(runner.id) },
                    )}
                  />
                  <ServerIcon className="size-4.5 text-muted max-sm:hidden" />
                  <span className="min-w-0">
                    <span className="flex text-xs font-medium whitespace-nowrap">
                      {runner.name.length <= 16 && <span className="truncate">{runner.name}</span>}
                      {runner.name.length > 16 && (
                        <>
                          <span className="truncate">{runner.name.slice(0, -8)}</span>
                          <span className="shrink-0">{runner.name.slice(-8)}</span>
                        </>
                      )}
                    </span>
                    <span
                      id={'storage-runner-' + runner.id}
                      className={cn('block text-xs font-normal whitespace-normal', {
                        'text-muted': !runner.incomplete,
                        'text-danger': runner.incomplete,
                      })}
                    >
                      {runner.stopped && 'Stopped'}
                      {!runner.stopped && 'Read-only'}
                      {runner.incomplete && ' · Incomplete'}
                    </span>
                  </span>
                </button>
              </td>
              {categories.map(([key, label]) => (
                <td
                  key={key}
                  className={cn(
                    'border-line px-1 text-right max-md:h-auto max-md:border-0',
                    'max-md:px-4 max-md:py-1 max-md:text-left',
                  )}
                >
                  <span className="block text-muted md:hidden">
                    <span
                      className={cn('mr-1 inline-block size-2 rounded-xs', categoryClasses[key])}
                    />{' '}
                    {label}
                  </span>
                  {formatBytes(runner[key])}
                </td>
              ))}
              <td
                className={cn(
                  'border-line pr-5 text-right font-semibold max-md:col-start-2',
                  'max-md:row-start-1 max-md:h-auto max-md:self-center max-md:border-0 max-md:pr-4',
                )}
              >
                <div
                  className={cn(
                    'flex items-center justify-end gap-2',
                    'max-lg:flex-col-reverse max-lg:items-end max-lg:gap-1',
                  )}
                >
                  <span
                    aria-hidden="true"
                    className="flex h-2 w-24 overflow-hidden rounded-sm bg-muted/10"
                  >
                    {categories.map(([key]) => (
                      <span
                        key={key}
                        className={cn(categoryClasses[key])}
                        style={{ width: (runner[key] / largest) * 100 + '%' }}
                      />
                    ))}
                  </span>
                  <span className="min-w-14">{formatBytes(runnerBytes(runner))}</span>
                </div>
              </td>
            </tr>
            {expanded.has(runner.id) && (
              <tr className="max-md:block">
                <td
                  colSpan={6}
                  className={cn(
                    'h-auto border-line bg-inspector p-0 font-normal whitespace-normal',
                    'max-md:block',
                  )}
                >
                  <WorkspaceList
                    disabled={disabled}
                    runner={runner}
                    selected={selected}
                    onSelect={select}
                  />
                </td>
              </tr>
            )}
          </Fragment>
        ))}
      </tbody>
    </table>
  );
}
