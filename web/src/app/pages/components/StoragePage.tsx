import { useState } from 'react';

import { ScopeFilters } from '../../../features/github/components/ScopeFilters';
import { useLocalRunners } from '../../../features/runners/data/hooks/use-local-runners';
import { GitHubStorage } from '../../../features/storage/github/components/GitHubStorage';
import { LocalStorage } from '../../../features/storage/local/components/LocalStorage';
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
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-2">
        <SegmentedControl label="Storage view" options={views} value={view} onChange={setView} />
        {view === 'github' && (
          <ScopeFilters
            scope={scope}
            runners={runners}
            connected={connected}
            onChange={(next) => updatePreferences({ scope: next })}
          />
        )}
      </div>
      {view === 'local' && <LocalStorage />}
      {view === 'github' && (
        <GitHubStorage key={scope.organization + ':' + scope.repository} scope={scope} />
      )}
    </div>
  );
}
