import { useEffect, useState } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { getSplitterMemoryAvailable } from '../../lib/api/splitter';
import { estimatedBytes, memoryTight } from '../../lib/splitMemory';
import { useNumberFormat } from './useFormat';

/**
 * A warning before the cut when the model most likely needs more memory than the computer has
 * free; the engine would otherwise be ended by the system halfway through. Silent where the free
 * memory cannot be read.
 */
export function MemoryWarning({ triangles }: { triangles: number }) {
  const t = useT();
  const num = useNumberFormat();
  const [available, setAvailable] = useState<number | null>(null);
  useEffect(() => {
    let current = true;
    // Only a hint: when the question fails, the window simply does not warn.
    Promise.resolve().then(getSplitterMemoryAvailable).then(bytes => { if (current) setAvailable(bytes ?? null); }, () => {});
    return () => { current = false; };
  }, [triangles]);
  if (available === null || !memoryTight(triangles, available)) return null;
  const gb = (bytes: number) => num(bytes / 1e9, 1);
  return (
    <p role="note" className="m-0 rounded-[4px] border border-[var(--warn)] bg-[var(--warn-soft)] p-2 text-small text-[var(--ink)]">
      {t('splitMemoryWarning').replace('{0}', num(triangles)).replace('{1}', gb(estimatedBytes(triangles))).replace('{2}', gb(available))}
    </p>
  );
}
