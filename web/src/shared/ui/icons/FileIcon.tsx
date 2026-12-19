import { SvgIcon } from './SvgIcon';
import type { IconProps } from './types';

export function FileIcon(props: IconProps) {
  return (
    <SvgIcon {...props}>
      <path d="M5 3h9l5 5v13H5zM14 3v6h5M9 13h6M9 17h4" />
    </SvgIcon>
  );
}
