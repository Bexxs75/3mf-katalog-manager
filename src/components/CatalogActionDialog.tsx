import { useModalDialog } from '../hooks/useModalDialog';
import { useId, type ReactNode, type RefObject } from 'react';
import { createPortal } from 'react-dom';

/** Shared keyboard boundary for catalog-only confirmations. */
export function CatalogActionDialog({ title, children, onClose, returnFocus, busy, wide, footer, closeLabel }: {
  title: string;
  children: ReactNode;
  onClose: () => void;
  returnFocus?: RefObject<HTMLElement | null>;
  /** While true, Escape and a backdrop click do not close the dialog. */
  busy?: boolean;
  /** Wider panel for table content; `xl` for a window with a 3D view next to its tools. */
  wide?: boolean | 'xl';
  /** Optional fixed footer below a scrollable body. */
  footer?: ReactNode;
  closeLabel?: string;
}) {
  const ref = useModalDialog({ open: true, onClose, busy, returnFocus, initialFocus: '[data-initial-focus]' });
  const titleId = useId();
  return createPortal(
    <div className="fixed inset-0 z-[100] bg-black/45 flex items-center justify-center p-4" onMouseDown={(e) => { if (e.target === e.currentTarget && !busy) onClose(); }}>
      <div ref={ref} role="dialog" aria-modal="true" aria-labelledby={titleId} tabIndex={-1}
        className={`w-full ${wide === 'xl' ? 'max-w-[1180px]' : wide ? 'max-w-[760px]' : 'max-w-[540px]'} max-h-[90vh] ${footer ? 'flex flex-col overflow-hidden' : 'overflow-auto'} rounded-lg border border-[var(--line)] bg-[var(--panel)] text-[var(--ink)] p-5 shadow-[var(--shadow)] text-body space-y-4`}>
        <div className="flex items-start gap-3 shrink-0">
          <h2 id={titleId} className="text-title font-semibold flex-1">{title}</h2>
          {closeLabel && <button type="button" aria-label={closeLabel} disabled={busy} onClick={onClose} className="text-title text-[var(--ink-2)] hover:text-[var(--ink)]">×</button>}
        </div>
        {footer ? <><div className="min-h-0 overflow-y-auto space-y-4">{children}</div><div className="shrink-0">{footer}</div></> : children}
      </div>
    </div>, document.body,
  );
}

// Shape only; colour comes from one of the two variants below so Tailwind never
// has to pick between two background classes on the same button.
export const catalogActionBase = 'h-8 px-3 rounded-[3px] border text-small font-semibold cursor-pointer disabled:opacity-50 disabled:cursor-default';
export const catalogActionButton = `${catalogActionBase} border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] hover:border-[var(--accent)]`;
