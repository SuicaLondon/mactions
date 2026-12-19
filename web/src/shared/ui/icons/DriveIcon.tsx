import { SvgIcon } from './SvgIcon';
import type { IconProps } from './types';

export function DriveIcon(props: IconProps) {
  return (
    <SvgIcon {...props}>
      <path d="m2.5 14 3-9a1.5 1.5 0 0 1 1.4-1h10.2a1.5 1.5 0 0 1 1.4 1l3 9" />
      <rect x="2.5" y="12.5" width="19" height="7.5" rx="2" />
      <path d="M6.5 16.25h.01M10 16.25h.01" />
    </SvgIcon>
  );
}
