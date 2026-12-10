import { useT } from '../i18n/LanguageContext';
import { useImportLock } from '../hooks/ImportLockContext';
import { useAiAccess } from '../hooks/AiAccessContext';
import { useOpenSplitterArea } from '../hooks/SplitterNavigationContext';
import { offerAiModel } from '../lib/api/splitter';
import { canSplitWithAi } from './SplitModelButton';

/**
 * Offers the model to the AI and opens the splitter with it. Never switches the AI access on; a new offer replaces the
 * earlier model (the app offers one model at a time). Renders nothing in the web build, without a running access or for
 * models the splitter cannot read, and while more than one model is marked.
 */
export function SplitAiButton({ model, className, selectedCount = 1 }: { model: { id: string; name: string; fileType?: string }; className: string; /** How many models are marked in the catalog; the AI works on exactly one. */ selectedCount?: number }) {
  const t = useT();
  const open = useOpenSplitterArea();
  const { active } = useAiAccess();
  const { lockProps } = useImportLock();
  if (import.meta.env.VITE_TARGET === 'web' || !active || !open || !canSplitWithAi(selectedCount, model.fileType)) return null;
  const start = async () => {
    try { await offerAiModel(model.id); } catch { /* The splitter offers the open model itself as well. */ }
    open({ id: model.id, name: model.name }, { ai: true });
  };
  return <button type="button" {...lockProps} onClick={() => { void start(); }} className={className}>{t('splitterMenuSplitAi')}</button>;
}
