import { useEffect, useRef } from 'react';

interface Props {
  checked: boolean;
  onToggle: () => void;
  className?: string;
  // Lets a list row expose the checkbox column as a grid cell without an extra wrapper element.
  role?: string;
  // Part of a group is marked: shown as a dash and announced as "mixed". `checked` stays false then.
  mixed?: boolean;
  // Accessible name for a box that has no row text next to it (a header box).
  label?: string;
}

export function BulkCheckbox({ checked, onToggle, className = '', role, mixed = false, label }: Props) {
  const input = useRef<HTMLInputElement>(null);
  // The `indeterminate` state exists only as a DOM property.
  useEffect(() => { if (input.current) input.current.indeterminate = mixed; }, [mixed]);
  const filled = checked || mixed;
  return (
    <label
      role={role}
      title={label}
      onClick={(e) => e.stopPropagation()}
      className={`flex items-center justify-center w-7 h-7 -m-1.5 shrink-0 cursor-pointer ${className}`}
    >
      <span
        data-filled={filled}
        className={`bulk-checkbox relative flex items-center justify-center w-4 h-4 rounded-[3px] border shadow-[0_1px_2px_rgba(0,0,0,0.4)] focus-within:outline focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-[var(--accent)] ${
          filled
            ? 'bg-[var(--accent)] border-[var(--accent)]'
            : 'bg-[var(--panel)]/90 border-[var(--ink-2)] hover:border-[var(--accent)]'
        }`}
      >
        {/* Keep the absolutely positioned accessible input inside the visible checkbox. */}
        <input ref={input} type="checkbox" checked={checked} onChange={onToggle} aria-label={label}
          {...(mixed ? { 'aria-checked': 'mixed' as const } : {})} className="sr-only" />
        {mixed ? (
          <svg viewBox="0 0 16 16" className="w-2.5 h-2.5" fill="none" aria-hidden="true">
            <path d="M3.5 8h9" stroke="var(--accent-ink)" strokeWidth="2" strokeLinecap="round" />
          </svg>
        ) : checked && (
          <svg viewBox="0 0 16 16" className="w-2.5 h-2.5" fill="none">
            <path
              d="M3 8l3 3 7-7"
              stroke="var(--accent-ink)"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        )}
      </span>
    </label>
  );
}
