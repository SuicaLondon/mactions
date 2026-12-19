import { useRunnersLoading } from '../../../features/runners/data/hooks/use-runners-loading';
import { cn } from '../../../shared/lib/cn';
import { SegmentedControl } from '../../../shared/ui/controls/buttons/SegmentedControl';
import { SkeletonLine } from '../../../shared/ui/loading/components/SkeletonLine';
import { views } from '../models/activity-views';
import { useNavigationStore } from '../stores/navigation-store';

/** The view switch, held by a skeleton until the runner list first loads. */
export function AppViewControl() {
  const view = useNavigationStore((state) => state.preferences.view);
  const changeView = useNavigationStore((state) => state.changeView);
  const loading = useRunnersLoading();
  if (loading) {
    return (
      <div
        className={cn(
          'flex h-8 items-center gap-5 rounded-lg bg-muted/10 px-3.5',
          'max-sm:gap-1 max-sm:px-1',
        )}
      >
        <SkeletonLine className="w-14" />
        <SkeletonLine className="w-9" />
        <SkeletonLine className="w-11" />
      </div>
    );
  }
  return (
    <SegmentedControl
      label="Activity view"
      options={views}
      value={view}
      onChange={changeView}
      compact
    />
  );
}
