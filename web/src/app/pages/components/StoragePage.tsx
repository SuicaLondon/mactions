import { useState } from 'react';

import { ScopeFilters } from '../../../features/github/components/ScopeFilters';
import { useLocalRunners } from '../../../features/runners/data/hooks/use-local-runners';
import { GitHubStorage } from '../../../features/storage/github/components/GitHubStorage';
import { LocalStorage } from '../../../features/storage/local/components/LocalStorage';
import { cn } from '../../../shared/lib/cn';
import { SegmentedControl } from '../../../shared/ui/controls/buttons/SegmentedControl';
import { useNavigationStore } from '../../navigation/stores/navigation-store';
import { useGitHubConnected } from '../../setup/hooks/use-github-connected';

const views = [
  { value: 'local', label: 'Local' },
  { value: 'github', label: 'GitHub' },
] as const;

export function StoragePage() {
  const [view, setView] = useState<(typeof views)[number]['value']>('local');
  const scope = useNavigationStore((state) => state.preferences.scope);
  const updatePreferences = useNavigationStore((state) => state.updatePreferences);
  const runners = useLocalRunners();
  const connected = useGitHubConnected();
  return (
    <div
      className={cn(
        '@container/storage mx-auto grid w-full max-w-5xl flex-auto',
        'grid-cols-storage grid-rows-storage',
        'gap-x-4 pt-2 max-sm:gap-x-2 max-sm:pt-0',
      )}
    >
      <div className="contents lg:flex lg:items-center lg:gap-4">
        <div className="flex items-center gap-4 max-sm:gap-2">
          <h1 className="text-base font-semibold tracking-tight">Storage</h1>
          <SegmentedControl label="Storage view" options={views} value={view} onChange={setView} />
        </div>
        {view === 'github' && (
          <div
            className={cn(
              'flex min-w-0 flex-1 flex-wrap gap-2',
              'max-lg:col-span-full max-lg:row-start-2 max-lg:mt-2',
              'max-sm:grid max-sm:grid-cols-2 @max-xs/storage:grid-cols-1',
            )}
          >
            <ScopeFilters
              compact
              scope={scope}
              runners={runners}
              connected={connected}
              onChange={(next) => updatePreferences({ scope: next })}
            />
          </div>
        )}
      </div>
      {view === 'local' && <LocalStorage />}
      {view === 'github' && (
        <GitHubStorage key={scope.organization + ':' + scope.repository} scope={scope} />
      )}
    </div>
  );
}
