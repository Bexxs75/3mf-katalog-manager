import { useCallback, useEffect, useRef, useState, type MutableRefObject, type PointerEvent as ReactPointerEvent } from 'react';
import { useT } from '../i18n/LanguageContext';
import { resolveDisplayImage } from '../lib/resolveDisplayImage';
import { useModelImages } from '../hooks/useModelImages';
import { useAiAccess } from '../hooks/AiAccessContext';
import type { SavedParts } from '../lib/api/splitter';
import { leaveKind, planLeave, registerSplitterCloseGuard, type LeaveChoice, type LeaveGuard, type SplitterControl, type SplitterGuardState } from '../lib/splitterGuard';
import type { Folder, ModelFile } from '../types';
import { SplitterWorkspace } from './SplitterWorkspace';
import { SplitterLeaveDialog } from './splitter/SplitterLeaveDialog';
import { useModelPicker } from '../hooks/useModelPicker';
import { ModelChooserDialog } from './splitter/ModelChooserDialog';
import { SplitToolTiles, TASKS } from './splitter/SplitTaskTiles';
import type { Tool } from './splitter/ToolAction';
import { Icon } from './Icon';

type Chosen = { id: string; name: string };
type Pending = { kind: 'running' | 'unsaved'; proceed: () => void };

interface Props {
  models: ModelFile[];
  folders: Folder[];
  /** Model chosen by "Open in splitter" in the catalog. */
  initialModel?: Chosen | null;
  /** Opened with "Edit with AI in the splitter": hints at connecting an AI program while none is connected. */
  aiMarker?: boolean;
  onSaved?: (saved: SavedParts) => void;
  /** After saving to the catalog: show the new models there. */
  onShowInCatalog?: (fileIds: string[]) => void;
  onOpenInSlicer?: (fileIds: string[]) => void;
  /** The area registers its leave question here; App asks it before switching to another area. */
  leaveGuardRef?: MutableRefObject<LeaveGuard | null>;
}

/**
 * The splitter as its own area. It works on one model: opened from the catalog ("Open in splitter")
 * or chosen here. Without a model it shows a large empty 3D area with the picker
 * button and the tools greyed out. Changing the model or leaving with a running calculation or an
 * unsaved result asks first.
 */
export function SplitterView({ models, folders, initialModel, aiMarker, onSaved, onShowInCatalog, onOpenInSlicer, leaveGuardRef }: Props) {
  const t = useT();
  const ai = useAiAccess();
  const [selected, setSelected] = useState<Chosen | null>(initialModel ?? null);
  useEffect(() => { if (initialModel) setSelected(initialModel); }, [initialModel]);
  const pickButton = useRef<HTMLButtonElement>(null);

  const control = useRef<SplitterControl | null>(null);
  const guardState = useRef<SplitterGuardState>({ running: false, unsaved: false });
  const onGuardChange = useCallback((state: SplitterGuardState) => { guardState.current = state; }, []);
  const [pending, setPending] = useState<Pending | null>(null);
  const [leaving, setLeaving] = useState(false);

  /** Runs `proceed` now, or after the user's answer. True when the question was asked. */
  const requestLeave = useCallback<LeaveGuard>(proceed => {
    const kind = leaveKind(guardState.current);
    if (kind === 'none') { proceed(); return false; }
    setPending({ kind, proceed });
    return true;
  }, []);
  useEffect(() => registerSplitterCloseGuard(proceed => {
    if (!guardState.current.unsaved) return false;
    // A repeated close must not replace the action behind an open dialog or save.
    setPending(current => current ?? { kind: 'unsaved', proceed });
    return true;
  }), []);

  useEffect(() => {
    if (!leaveGuardRef) return;
    leaveGuardRef.current = requestLeave;
    return () => { leaveGuardRef.current = null; };
  }, [leaveGuardRef, requestLeave]);

  const choose = async (choice: LeaveChoice) => {
    if (!pending) return;
    const plan = planLeave(pending.kind, choice);
    if (!plan.proceed) { setPending(null); return; }
    if (plan.save) {
      setLeaving(true);
      const saved = await control.current?.save().catch(() => false);
      setLeaving(false);
      if (!saved) { setPending(null); return; }
    }
    // The calculation finished while its question was open: now there is a result to lose, so ask about that.
    if (pending.kind === 'running' && leaveKind(guardState.current) === 'unsaved') { setPending({ ...pending, kind: 'unsaved' }); return; }
    if (plan.cancelRun) control.current?.cancelRun();
    const { proceed } = pending;
    setPending(null);
    proceed();
  };

  const pick = (model: Chosen) => {
    if (selected?.id === model.id || pending) return;
    requestLeave(() => setSelected(model));
  };

  const picker = useModelPicker({ models, folders, currentId: selected?.id, onPick: pick });
  // The window for the choice can open under the resting pointer, so the page never hears that it left the area:
  // no hover colour from the click until the pointer moves over the area again.
  const [hoverOff, setHoverOff] = useState(false);
  // A window opening over the area makes the web view report a move at the unchanged position (with or without
  // the focus still here), which must not count as the pointer coming back.
  const pointerAt = useRef('');
  const pointerMoved = (event: ReactPointerEvent) => {
    const at = `${event.screenX},${event.screenY}`;
    const moved = at !== pointerAt.current;
    pointerAt.current = at;
    if (moved && document.hasFocus()) setHoverOff(false);
  };
  // The pointer may still move between the click and the window; losing the focus to it drops the colour again.
  useEffect(() => {
    const onBlur = () => setHoverOff(true);
    window.addEventListener('blur', onBlur);
    return () => window.removeEventListener('blur', onBlur);
  }, []);
  // A question is about the state it was asked in: no second choice may come in behind it.
  const { close: closePicker } = picker;
  useEffect(() => { if (pending) closePicker(); }, [pending, closePicker]);

  const current = selected ? models.find(m => m.id === selected.id) : undefined;
  const images = useModelImages(selected ? [selected.id] : []);
  const image = current ? resolveDisplayImage(current, 'thumbnail', images.get(current.id)) : null;
  const noModel = Object.fromEntries(TASKS.map(task => [task.id, 'splitToolNeedsModel'])) as Record<Tool, 'splitToolNeedsModel'>;

  return (
    <div className="relative flex-1 min-h-0 flex flex-col">
      {aiMarker && ai.active && ai.status?.connections === 0 && <p role="status" className="m-0 flex-none border-b border-[var(--line)] bg-[var(--accent-soft)] px-4 py-2 text-small">{t('splitterAiConnectHint')}</p>}
      {!selected
        ? <div className="flex-1 min-h-0 flex flex-col overflow-y-auto min-[900px]:flex-row min-[900px]:overflow-hidden">
          <section aria-labelledby="splitter-empty" className="relative flex-none min-h-[360px] min-[900px]:flex-1 min-[900px]:min-h-0 p-4 flex bg-[var(--plate,var(--panel-2))]">
            <button ref={pickButton} type="button" onClick={() => { setHoverOff(true); picker.open(); }} onPointerMove={pointerMoved} aria-describedby="splitter-empty-text"
              className={`${hoverOff ? '' : 'group ui-icon-accent-hover hover:border-[var(--accent)] hover:bg-[var(--accent-soft)] '}flex-1 min-h-0 flex flex-col items-center justify-center gap-4 p-6 rounded-[6px] border-2 border-dashed border-[var(--line-strong)] bg-transparent text-center cursor-pointer focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent)]`}>
              <span className="inline-flex text-[var(--ink-3)] group-hover:text-[var(--accent)]"><Icon name="split" size={64} strokeWidth={1.2} /></span>
              <span id="splitter-empty" className="block text-title font-semibold text-[var(--ink)]">{t('splitterAreaEmptyTitle')}</span>
              <span id="splitter-empty-text" className="block max-w-[520px] text-small text-[var(--ink-2)]">{t('splitterAreaEmptyText')}</span>
              <span className="inline-flex items-center h-10 px-5 rounded-[3px] border border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink,white)] text-body font-semibold">{t('splitterPickFromCatalog')}</span>
              <span className="block text-caption text-[var(--ink-2)]">{t('splitterEmptyOrHint')}</span>
            </button>
          </section>
          <aside aria-label={t('splitSidebarLabel')} className="flex-none p-3 space-y-4 min-[900px]:w-[360px] border-t min-[900px]:border-t-0 min-[900px]:border-l border-[var(--line)] bg-[var(--panel)]">
            <SplitToolTiles selected={null} onPick={() => {}} locked={noModel} />
          </aside>
        </div>
        : <SplitterWorkspace key={selected.id} fileId={selected.id} modelName={selected.name} modelImage={image} onSaved={onSaved}
            printProfile={{ nozzleMm: current?.printFacts?.nozzleMm ?? current?.printInfo?.nozzleMm.value ?? undefined, layerHeightMm: current?.printFacts?.layerHeightMm ?? current?.printInfo?.layerHeightMm ?? undefined }}
            controlRef={control} onGuardChange={onGuardChange} onLeaveRequest={requestLeave} onShowInCatalog={onShowInCatalog} onOpenInSlicer={onOpenInSlicer} onChangeModel={picker.open} />}
      {picker.dialogOpen && <ModelChooserDialog models={models} folders={folders} currentId={selected?.id} onPick={model => { picker.close(); pick(model); }} onClose={picker.close} />}
      {/* While saving, the save dialog asks for name and folder; the question waits behind it. */}
      {pending && !leaving && <SplitterLeaveDialog kind={pending.kind} busy={leaving} onChoose={choice => void choose(choice)} />}
    </div>
  );
}
