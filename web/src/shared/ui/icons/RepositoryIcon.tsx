import { SvgIcon } from './SvgIcon';
import type { IconProps } from './types';

export function RepositoryIcon(props: IconProps) {
  return (
    <SvgIcon {...props}>
      <path d="M5 18V5a2 2 0 0 1 2-2h12v18H7a2.5 2.5 0 0 1 0-5h12M9 7v5" />
    </SvgIcon>
  );
}
