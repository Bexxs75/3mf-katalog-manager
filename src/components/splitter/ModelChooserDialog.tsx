import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';
import { createPortal } from 'react-dom';
import { useModalDialog } from '../../hooks/useModalDialog';
import { chooserPrefsSaver, loadChooserPrefs } from '../../lib/modelPicker';
import type { ChooserPrefs } from '../../lib/modelChooser';
import { ModelChooser, type ModelChooserProps } from './ModelChooser';

const STANDARD = { width: 1100, height: 700 };
const SMALLEST = { width: 640, height: 480 };
/** Space kept free around the dialog, and how much of it always stays reachable inside the app window. */
const MARGIN = 16;
const REACHABLE = 80;

export interface DialogBox { x: number; y: number; width: number; height: number }
const between = (value: number, low: number, high: number) => Math.max(low, Math.min(Math.max(low, high), value));

/** Keeps size and place inside the app window, with the header always within reach. A window smaller than the smallest size wins. */
export function fitDialog(box: DialogBox, area: { width: number; height: number }): DialogBox {
  const width = Math.min(Math.max(SMALLEST.width, box.width), Math.max(0, area.width - 2 * MARGIN));
  const height = Math.min(Math.max(SMALLEST.height, box.height), Math.max(0, area.height - 2 * MARGIN));
  return { width, height, x: between(box.x, REACHABLE - width, area.width - REACHABLE), y: between(box.y, 0, area.height - REACHABLE / 2) };
}
const viewport = () => ({ width: window.innerWidth, height: window.innerHeight });
const centered = (): DialogBox => {
  const area = viewport();
  const { width, height } = fitDialog({ x: 0, y: 0, ...STANDARD }, area);
  return { width, height, x: (area.width - width) / 2, y: (area.height - height) / 2 };
};

type Props = Omit<ModelChooserProps, 'prefs' | 'onPrefsChange' | 'titleId' | 'onHeaderPointerDown'>;

/** The model chooser inside the app window, for systems where no second window can be opened: the same content, movable by its header. */
export function ModelChooserDialog(props: Props) {
  const [prefs, setPrefs] = useState<ChooserPrefs | null>(null);
  useEffect(() => {
    let alive = true;
    void loadChooserPrefs().then(loaded => { if (alive) setPrefs(loaded); });
    return () => { alive = false; };
  }, []);
  return prefs && <OpenDialog {...props} prefs={prefs} />;
}

function OpenDialog({ prefs, ...props }: Props & { prefs: ChooserPrefs }) {
  const titleId = useId();
  const ref = useModalDialog({ open: true, onClose: props.onClose, initialFocus: '[data-initial-focus]' });
  const [saver] = useState(chooserPrefsSaver);
  useEffect(() => () => { void saver.flush(); }, [saver]);

  const [box, setBox] = useState(centered);
  useEffect(() => {
    const fit = () => setBox(old => fitDialog(old, viewport()));
    window.addEventListener('resize', fit);
    return () => window.removeEventListener('resize', fit);
  }, []);

  const stop = useRef<(() => void) | null>(null);
  useLayoutEffect(() => () => stop.current?.(), []);
  const drag = useCallback((event: ReactPointerEvent<HTMLElement>, move: (start: DialogBox, dx: number, dy: number) => DialogBox) => {
    if (event.button !== 0 || (event.target as Element).closest('button, input')) return;
    event.preventDefault();
    stop.current?.();
    const from = { x: event.clientX, y: event.clientY };
    let start: DialogBox | null = null;
    const onMove = (next: PointerEvent) => setBox(old => { start ??= old; return fitDialog(move(start, next.clientX - from.x, next.clientY - from.y), viewport()); });
    const end = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', end);
      window.removeEventListener('pointercancel', end);
      stop.current = null;
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', end);
    window.addEventListener('pointercancel', end);
    stop.current = end;
  }, []);

  return createPortal(
    <div className="fixed inset-0 z-[100] bg-black/45">
      <div ref={ref} role="dialog" aria-modal="true" aria-labelledby={titleId} tabIndex={-1} className="mc-dialog"
        style={{ left: box.x, top: box.y, width: box.width, height: box.height }}>
        <ModelChooser {...props} titleId={titleId} prefs={prefs} onPrefsChange={saver.save}
          onHeaderPointerDown={event => drag(event, (start, dx, dy) => ({ ...start, x: start.x + dx, y: start.y + dy }))} />
        <div className="mc-grip" data-chooser-grip aria-hidden="true"
          onPointerDown={event => drag(event, (start, dx, dy) => ({ ...start, width: start.width + dx, height: start.height + dy }))} />
      </div>
    </div>, document.body);
}
