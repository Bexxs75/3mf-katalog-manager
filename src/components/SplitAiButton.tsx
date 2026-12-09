import { useT } from '../i18n/LanguageContext';
import { useImportLock } from '../hooks/ImportLockContext';
import { useAiAccess } from '../hooks/AiAccessContext';
import { useOpenSplitterArea } from '../hooks/SplitterNavigationContext';
import { offerAiModel } from '../lib/api/splitter';
import { isSplittableType } from './SplitModelButton';

/**
 * Offers the model to the AI and opens the splitter with it. Never switches the AI access on; a new offer replaces the
 * earlier model (the app offers one model at a time). Renders nothing in the web build, without a running access or for
 * models the splitter cannot read.
 */
export function SplitAiButton({ model, className }: { model: { id: string; name: string; fileType?: string }; className: string }) {
  const t = useT();
  const open = useOpenSplitterArea();
  const { active } = useAiAccess();
  const { lockProps } = useImportLock();
  if (import.meta.env.VITE_TARGET === 'web' || !active || !open || !isSplittableType(model.fileType)) return null;
  const start = async () => {
    try { await offerAiModel(model.id); } catch { /* The splitter offers the open model itself as well. */ }
    open({ id: model.id, name: model.name }, { ai: true });
  };
  return <button type="button" {...lockProps} onClick={() => { void start(); }} className={className}>{t('splitterMenuSplitAi')}</button>;
}
