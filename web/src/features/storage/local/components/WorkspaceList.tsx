import { cn } from '../../../../shared/lib/cn';
import { FolderIcon } from '../../../../shared/ui/icons/FolderIcon';
import { StorageGroup } from '../../components/StorageGroup';
import { formatBytes } from '../../models/format-bytes';
import { storageDetailClasses, storageItemClasses } from '../../models/list-classes';
import type { CleanupItem } from '../../types/cleanup';
import { workspaceItems } from '../models/workspaces';
import type { RunnerUsage } from '../types/local-storage';

interface WorkspaceListProps {
  runner: RunnerUsage;
  disabled: boolean;
  selected: Set<string>;
  onSelect?: (items: CleanupItem[], checked: boolean) => void;
}

export function WorkspaceList({ runner, selected, onSelect, disabled }: WorkspaceListProps) {
  const items = workspaceItems(runner);
  const options = new Map(items.map((item) => [item.id, item]));
  const projects = runner.projects ?? [];
  if (!projects.length && !runner.incomplete)
    return <p className="m-0 px-5 py-3 text-muted">No repository workspaces</p>;
  let selectAll;
  if (onSelect) selectAll = (checked: boolean) => onSelect(items, checked);
  return (
    <section
      aria-label={'Workspaces on ' + runner.name}
      className={cn(storageDetailClasses, 'border-t-0')}
    >
      {runner.incomplete && (
        <p className="text-danger">
          Workspace details may be incomplete. Check access and refresh.
        </p>
      )}
      {!runner.stopped && (
        <p className="text-muted">Workspace cleanup requires a stopped runner.</p>
      )}
      <StorageGroup
        title="Workspaces"
        label={'Select all workspaces on ' + runner.name}
        count={items.length}
        checked={items.filter((item) => selected.has(item.id)).length}
        onSelect={selectAll}
        disabled={disabled}
      >
        {projects.map(({ directory, repository, bytes, id }) => {
          const item = id && options.get(id);
          return (
            <label
              className={cn(storageItemClasses, {
                'cursor-pointer hover:bg-accent/5': !disabled && !!onSelect && !!item,
                'bg-accent/10': !!item && selected.has(item.id),
              })}
              key={directory}
            >
              {onSelect && item && (
                <input
                  type="checkbox"
                  disabled={disabled}
                  className="size-3.5 min-h-0 shrink-0 scroll-my-12 accent-accent"
                  aria-label={item.name}
                  checked={selected.has(item.id)}
                  onChange={(event) => onSelect([item], event.target.checked)}
                />
              )}
              <FolderIcon className="size-4 text-accent" />
              <span className="min-w-0 grow wrap-anywhere">
                {repository ?? directory + ' · Unknown repository'}
              </span>
              <span className="shrink-0">{formatBytes(bytes)}</span>
            </label>
          );
        })}
      </StorageGroup>
    </section>
  );
}
