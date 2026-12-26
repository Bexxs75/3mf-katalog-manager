import { createContext, useContext, useEffect, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from 'react';
import { useRuntimeEnvironment } from '../hooks/useRuntimeEnvironment';
import { useT } from '../i18n/LanguageContext';
import type { PanelMember } from '../lib/bundlePanel';
import { contextSelection } from '../lib/modelMenuActions';
import { CatalogSurfaceMenu, isContextMenuKey } from './CatalogSurfaceMenu';
import { Icon } from './Icon';

function useSelectedIds(bundleId?: string) {
  const [selected, setSelected] = useState(new Set<string>());
  useEffect(() => setSelected(new Set()), [bundleId]);
  return { selected, setSelected };
}

const Selection = createContext<ReturnType<typeof useSelectedIds> | null>(null);

/** The detail page shows the same members as both rows and cards. */
export function BundleSelectionProvider({ bundleId, children }: { bundleId?: string; children: ReactNode }) {
  const value = useSelectedIds(bundleId);
  return <Selection.Provider value={value}>{children}</Selection.Provider>;
}

export function useBundleSelection(bundleId: string, members: PanelMember[], currentId: string | undefined,
  onOpenMember: (id: string) => void, onOpenInSlicer?: (ids: string[]) => void) {
  const t = useT();
  const { container } = useRuntimeEnvironment();
  const slicerMenu = !container && onOpenInSlicer !== undefined;
  const local = useSelectedIds(bundleId);
  const { selected, setSelected } = useContext(Selection) ?? local;
  const [menu, setMenu] = useState<{ x: number; y: number; fileId: string; ctrlKey?: boolean } | null>(null);
  useEffect(() => setMenu(null), [bundleId]);
  const models = members.map(member => member.model);
  const ids = models.filter(model => selected.has(model.id)).map(model => model.id);
  const toggle = (id: string) => setSelected(previous => {
    const next = new Set(previous);
    if (next.has(id)) next.delete(id); else next.add(id);
    return next;
  });
  const open = (id: string) => {
    if (selected.size) setSelected(new Set());
    if (id !== currentId) onOpenMember(id);
  };
  const pointer = (fileId: string) => ({
    onClick: (event: MouseEvent) => {
      // WebKit can deliver a trailing Ctrl+click from the same context-menu gesture.
      if (event.ctrlKey && menu?.ctrlKey && menu.fileId === fileId) {
        setMenu({ ...menu, ctrlKey: false });
        return;
      }
      if (slicerMenu && (event.ctrlKey || event.metaKey)) {
        toggle(fileId);
        // WebKit does not focus a clicked button, so Enter would otherwise act on the previous focus.
        // In the detail table the handler sits on the row: focus the row's button then.
        const clicked = event.currentTarget as HTMLElement;
        (clicked.matches('button') ? clicked : clicked.querySelector('button'))?.focus();
      } else open(fileId);
    },
    onContextMenu: slicerMenu ? (event: MouseEvent) => {
      event.preventDefault();
      setMenu({ fileId, x: event.clientX, y: event.clientY, ctrlKey: event.ctrlKey });
    } : undefined,
  });
  const keyboard = (fileId: string) => slicerMenu ? {
    'aria-pressed': selected.has(fileId),
    onKeyDown: (event: KeyboardEvent<HTMLButtonElement>) => {
      if (event.key === ' ' || event.key === 'Enter') {
        event.preventDefault();
        if (event.repeat) return;
        if (event.key === ' ') toggle(fileId);
        else open(fileId);
      } else if (isContextMenuKey(event)) {
        event.preventDefault();
        const box = event.currentTarget.getBoundingClientRect();
        setMenu({ fileId, x: box.left, y: box.bottom });
      }
    },
  } : {};
  const targets = menu ? contextSelection(models, menu.fileId, selected).map(model => model.id) : [];
  const label = (count: number) => t('bundleOpenSelection').replace('{count}', String(count));
  return {
    slicerMenu, pointer, keyboard,
    mark: (id: string) => slicerMenu && selected.has(id) && (
      <span aria-hidden="true" className="inline-flex rounded-full p-0.5 bg-[var(--accent)] text-[var(--accent-ink)]"><Icon name="check" size={14} /></span>
    ),
    action: slicerMenu && (
      <div className="min-h-10 flex items-center">
        {ids.length > 0 && <button type="button" className="px-2.5 py-1 rounded-[5px] bg-[var(--accent)] text-[var(--accent-ink)] text-small font-semibold cursor-pointer"
          onClick={() => onOpenInSlicer(ids)}>{label(ids.length)}</button>}
      </div>
    ),
    menu: slicerMenu && menu && targets.length > 0 && (
      <CatalogSurfaceMenu x={menu.x} y={menu.y} label={t('bundleMemberMenu')} onClose={() => setMenu(null)}
        entries={[{ label: targets.length > 1 ? label(targets.length) : t('viewerOpenSlicer'), action: () => onOpenInSlicer(targets) }]} />
    ),
  };
}
