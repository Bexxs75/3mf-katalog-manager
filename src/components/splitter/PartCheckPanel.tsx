import { useState } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { meshVerdict, type MeshVerdict } from '../../lib/splitMeshVerdict';
import { catalogActionButton } from '../CatalogActionDialog';
import { useNumberFormat } from './useFormat';
import { fileResult, OperationStatus, useSplitOperation, type ToolProps } from './useSplitOperation';

const dotClass = { green: 'bg-green-600', yellow: 'bg-amber-500', red: 'bg-red-600' } as const;

/**
 * Check (and repair) the parts of a result. Works on the files the engine wrote, named as `session:<id>/<file>`;
 * the interface never sends a path. A repair continues with that one repaired part, as the engine writes one session per run.
 */
export function PartCheckPanel({ fileId, sessionId, files, onResult, onBusy, disabled }: ToolProps & { sessionId: string; files: string[]; disabled: boolean }) {
  const t = useT();
  const num = useNumberFormat();
  const operation = useSplitOperation(fileId, onBusy);
  const [verdicts, setVerdicts] = useState<Record<string, MeshVerdict | null>>({});
  const input = (file: string) => `session:${sessionId}/${file}`;
  async function check() {
    setVerdicts({});
    for (const file of files) {
      const response = await operation.run('check_mesh', { input: input(file) });
      if (!response) return;
      setVerdicts(previous => ({ ...previous, [file]: meshVerdict(response.result) }));
    }
  }
  async function repair(file: string) {
    const response = await operation.run('repair_mesh', { input: input(file), holeFill: 'all', minPartVolume: null });
    if (response) { const result = fileResult(response); if (result) onResult(result); }
  }
  return <section className="space-y-2 text-small" aria-label={t('splitPartsCheck')}>
    <button type="button" className={catalogActionButton} disabled={disabled || operation.busy} onClick={() => void check()}>{t('splitPartsCheck')}</button>
    <OperationStatus {...operation} />
    {Object.keys(verdicts).length > 0 && <ul className="m-0 p-0 list-none space-y-1">
      {files.filter(file => file in verdicts).map(file => {
        const verdict = verdicts[file];
        return <li key={file} className="flex flex-wrap items-start gap-2 px-2 py-1.5 rounded-[3px] border border-[var(--line)]">
          <span aria-hidden="true" className={`mt-1 w-3 h-3 shrink-0 rounded-full border border-current ${verdict ? dotClass[verdict.level] : 'bg-[var(--ink-3)]'}`} />
          <span className="min-w-0 flex-1 break-words"><span className="font-semibold">{file}</span><br />
            {!verdict ? t('splitCheckEmpty')
              : verdict.level === 'green' ? t('splitPartStatusOk')
                : verdict.unclean ? t('splitCheckUnclean')
                : t('splitPartStatusIssues').replace('{0}', num(verdict.holes)).replace('{1}', num(verdict.openEdges)).replace('{2}', num(verdict.looseParts))}</span>
          {verdict && verdict.level !== 'green' && <button type="button" className={catalogActionButton} disabled={disabled || operation.busy} title={t('splitRepairPartHint')} onClick={() => void repair(file)}>{t('splitRepairPart')}</button>}
        </li>;
      })}
    </ul>}
  </section>;
}
