import { icons } from './icons.generated';

export type IconName =
  | 'chevron' | 'edit' | 'plus' | 'minus' | 'arrow-up' | 'arrow-down' | 'external' | 'swap' | 'warning' | 'box' | 'weight'
  | 'ams' | 'archive' | 'calibrate' | 'catalog' | 'check' | 'close'
  | 'collapse-all' | 'expand-all' | 'export' | 'favorite' | 'filter' | 'folder' | 'fullscreen' | 'help' | 'import'
  | 'heart' | 'info' | 'layers' | 'model' | 'next' | 'nozzle' | 'plate' | 'previous'
  | 'panel' | 'printer' | 'reset-view' | 'resin' | 'restore' | 'search' | 'settings'
  | 'slicer' | 'sort' | 'spool' | 'supports' | 'tag' | 'temperature' | 'trash' | 'zoom'
  // Model splitter: the part a tool is about is drawn in a group with the class `ac` (accent colour).
  | 'split' | 'split-plane' | 'split-color' | 'split-fit' | 'split-connectors' | 'split-check' | 'split-paint'
  | 'paint-brush' | 'paint-bucket' | 'paint-smart' | 'paint-height'
  | 'conn-pin' | 'conn-dowel' | 'conn-rim' | 'conn-tilt' | 'axis-x' | 'axis-y' | 'axis-z'
  | 'view-3d' | 'view-top' | 'view-front' | 'view-side' | 'figures' | 'save-parts';

/**
 * `strokeWidth` is in the 24-unit grid: large tiles draw thinner so a detailed icon does not look
 * heavier than the small ones. `mono` draws the accent part in the text colour too, for icons on an
 * accent-coloured background.
 */
export function Icon({ name, size = 24, className, fill = 'none', strokeWidth = 1.8, mono = false }: {
  name: IconName; size?: number; className?: string; fill?: string; strokeWidth?: number; mono?: boolean;
}) {
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill={fill}
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      className={`ui-icon${mono ? ' ui-icon-mono' : ''}${className ? ` ${className}` : ''}`}
      // Only the versioned, approved SVG sources supply this markup.
      dangerouslySetInnerHTML={{ __html: icons[name] }}
    />
  );
}
