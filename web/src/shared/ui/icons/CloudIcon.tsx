import { SvgIcon } from './SvgIcon';
import type { IconProps } from './types';

export function CloudIcon(props: IconProps) {
  return (
    <SvgIcon {...props}>
      <path d="M6 18a4.5 4.5 0 0 1-.5-9A7 7 0 0 1 19 10a4 4 0 0 1 0 8Z" />
    </SvgIcon>
  );
}
