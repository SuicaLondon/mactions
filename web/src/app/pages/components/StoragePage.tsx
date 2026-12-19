import { useState } from 'react';

import { ScopeFilters } from '../../../features/github/components/ScopeFilters';
import { useLocalRunners } from '../../../features/runners/data/hooks/use-local-runners';
import { LocalStorage } from '../../../features/storage/components/LocalStorage';
import { GitHubStorage } from '../../../features/storage/github/components/GitHubStorage';
import { cn } from '../../../shared/lib/cn';
import { useNavigationStore } from '../../navigation/stores/navigation-store';
import { useGitHubConnected } from '../../setup/hooks/use-github-connected';

export function StoragePage() {
  const [view, setView] = useState('Local');
  const scope = useNavigationStore((state) => state.preferences.scope);
  const updatePreferences = useNavigationStore((state) => state.updatePreferences);
  const runners = useLocalRunners();
  const connected = useGitHubConnected();
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-2">
        <div
          role="group"
          aria-label="Storage view"
          className="inline-flex gap-0.5 rounded-lg bg-muted/10 p-0.5"
        >
          {['Local', 'GitHub'].map((label) => (
            <button
              key={label}
              type="button"
              aria-pressed={label === view}
              className={cn(
                'min-h-7 rounded-md border-0 px-3 py-0 text-xs font-medium max-md:min-h-10',
                'pointer-coarse:min-h-10',
                {
                  'bg-control text-foreground shadow-xs ring-1 ring-control-border': label === view,
                  'bg-transparent text-muted shadow-none hover:bg-muted/10 hover:text-foreground':
                    label !== view,
                },
              )}
              onClick={() => setView(label)}
            >
              {label}
            </button>
          ))}
        </div>
        {view === 'GitHub' && (
          <ScopeFilters
            scope={scope}
            runners={runners}
            connected={connected}
            onChange={(next) => updatePreferences({ scope: next })}
          />
        )}
      </div>
      {view === 'Local' && <LocalStorage />}
      {view === 'GitHub' && (
        <GitHubStorage key={scope.organization + ':' + scope.repository} scope={scope} />
      )}
    </div>
  );
}
