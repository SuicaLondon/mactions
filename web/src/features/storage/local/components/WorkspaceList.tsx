import { formatBytes } from '../../models/format-bytes';
import type { CleanupItem } from '../../types/cleanup';
import { workspaceItems } from '../models/workspaces';
import type { RunnerUsage } from '../types/local-storage';

interface WorkspaceListProps {
  runner: RunnerUsage;
  selected: Set<string>;
  onSelect?: (items: CleanupItem[], checked: boolean) => void;
}

export function WorkspaceList({ runner, selected, onSelect }: WorkspaceListProps) {
  const items = workspaceItems(runner);
  const options = new Map(items.map((item) => [item.id, item]));
  const projects = runner.projects ?? [];
  if (!projects.length && !runner.incomplete)
    return <p className="text-muted">No repository workspaces</p>;
  return (
    <section aria-label={'Workspaces on ' + runner.name} className="max-h-64 overflow-y-auto py-1">
      {runner.incomplete && (
        <p className="text-danger">
          Workspace details may be incomplete. Check access and refresh.
        </p>
      )}
      {!runner.stopped && (
        <p className="text-muted">Workspace cleanup requires a stopped runner.</p>
      )}
      {onSelect && items.length > 0 && (
        <label className="flex items-center gap-2 py-2 font-medium">
          <input
            type="checkbox"
            aria-label={'Select all workspaces on ' + runner.name}
            checked={items.every((item) => selected.has(item.id))}
            onChange={(event) => onSelect(items, event.target.checked)}
          />
          Select all identified workspaces
        </label>
      )}
      {projects.map(({ directory, repository, bytes, id }) => {
        const item = id && options.get(id);
        return (
          <label className="flex items-center gap-2 border-t border-line py-2" key={directory}>
            {onSelect && item && (
              <input
                type="checkbox"
                aria-label={item.name}
                checked={selected.has(item.id)}
                onChange={(event) => onSelect([item], event.target.checked)}
              />
            )}
            <span className="grow wrap-anywhere">
              {repository ?? directory + ' · Unknown repository'}
            </span>
            <span className="shrink-0">{formatBytes(bytes)}</span>
          </label>
        );
      })}
    </section>
  );
}
