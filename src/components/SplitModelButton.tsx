import { useT } from '../i18n/LanguageContext';
import { useImportLock } from '../hooks/ImportLockContext';
import { useOpenSplitterArea } from '../hooks/SplitterNavigationContext';

/** Models the splitter can read. */
export const isSplittableType = (fileType?: string) => !fileType || fileType === '3mf' || fileType === 'stl' || fileType === 'obj';

/** "Edit with AI in the splitter" (button and menu entry): exactly one model, one the splitter can read. */
export const canSplitWithAi = (count: number, fileType?: string) => count === 1 && isSplittableType(fileType);

/** "Split model": opens the splitter area with this model preselected. Renders nothing where there is no splitter area. */
export function SplitModelButton({ model, className }: { model: { id: string; name: string; fileType?: string }; className: string }) {
  const t = useT();
  const open = useOpenSplitterArea();
  const { lockProps } = useImportLock();
  if (!open || !isSplittableType(model.fileType)) return null;
  return <button type="button" {...lockProps} onClick={() => open({ id: model.id, name: model.name })} className={className}>{t('splitTitle')}</button>;
}
