import { useEffect, useState } from 'react';
import { useLanguage, useT } from '../../i18n/LanguageContext';
import { formatBytes, formatDate, formatDimensions, formatVolumeCm3 } from '../../i18n/format';
import { displayName } from '../../lib/displayName';
import { isWebGLUnavailable } from '../../lib/webglAvailability';
import { resolveDisplayImage } from '../../lib/resolveDisplayImage';
import { modelFileType } from '../../lib/stlExport';
import { useModelImages } from '../../hooks/useModelImages';
import { useDisplayPreference } from '../../hooks/useDisplayPreference';
import type { ModelFile } from '../../types';
import { Icon } from '../Icon';
import { ModelViewer } from '../ModelViewer';

/** The 3D view loads a model only after the choice rested this long: stepping through the list must not read every file. */
export const VIEW_DELAY_MS = 250;

interface Props {
  model: ModelFile;
  folder: string;
  view: '3d' | 'image';
  compact: boolean;
  onViewChange: (view: '3d' | 'image') => void;
  /** The file of this model is gone, so it cannot be used. */
  onFileMissing: (modelId: string) => void;
}

/** The right side of the chooser: name, large view (3D or picture) and the facts the catalog already knows. */
export function ModelChooserPreview({ model, folder, view, compact, onViewChange, onFileMissing }: Props) {
  const t = useT();
  const { language } = useLanguage();
  const { preference } = useDisplayPreference();
  const images = useModelImages([model.id]);
  const image = resolveDisplayImage(model, preference, images.get(model.id));
  const name = displayName(model.name);

  const [settled, setSettled] = useState<string | null>(null);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(model.id), VIEW_DELAY_MS);
    return () => clearTimeout(timer);
  }, [model.id]);
  const [loaded, setLoaded] = useState<string | null>(null);
  // Without WebGL the viewer shows its explanation at once and never reports a model as loaded.
  const waiting = settled !== model.id || (loaded !== model.id && !isWebGLUnavailable());

  const plates = model.plateDimensions;
  const largest = plates && plates.length > 1
    ? plates.reduce((a, b) => a.dimensionsMm.reduce((v, n) => v * n, 1) >= b.dimensionsMm.reduce((v, n) => v * n, 1) ? a : b) : null;
  const size = largest?.dimensionsMm ?? model.dimensionsMm;
  const is3mf = modelFileType(model) === '3mf';
  const volume = { label: t('metaVolume'), value: model.volumeCm3 == null ? null : formatVolumeCm3(model.volumeCm3, language) };
  const facts: { label: string; value: string | null; extra?: boolean }[] = [
    { label: largest ? t('plateSizeLargest') : t('metaDimensions'), value: size ? formatDimensions(size, language) : null },
    { label: t('metaObjectCount'), value: model.objectCount == null ? null : String(model.objectCount) },
    ...(is3mf ? [{ label: t('metaPlateCount'), value: model.plateCount == null ? null : String(model.plateCount) }, { ...volume, extra: true }] : [volume]),
    { label: t('metaFileSize'), value: formatBytes(model.fileSizeBytes, language), extra: true },
    { label: t('mcModified'), value: model.fileModifiedAt ? formatDate(model.fileModifiedAt, language) : null, extra: true },
  ];

  return <>
    <div className="mc-name">
      <h3>{name}</h3>
      <p title={folder}>{folder}</p>
    </div>
    <div className="mc-view">
      {view === 'image'
        ? image ? <img className="mc-picture" src={image} alt={t('mcPictureOf').replace('{name}', name)} />
          : <div className="mc-note mc-view-fill"><Icon name="model" size={56} strokeWidth={1.2} /><b>{t('mcNoPictureTitle')}</b><span>{t('mcNoPictureText')}</span></div>
        : <>
          {/* Kept from model to model: a new viewer would mean a new WebGL context each time. */}
          {settled && <div className="mc-view-fill" style={{ visibility: waiting ? 'hidden' : undefined }}>
            {/* Without the model on purpose: its error card then only explains and offers no action on the catalog. */}
            <ModelViewer surfaceClassName="flex-1 min-h-0" fileId={settled} needsSnapshot={false} onSnapshotCaptured={() => {}} showRotationControls
              onStatus={(id, status, error) => {
                setLoaded(status === 'loading' ? null : id);
                if (status === 'error' && error?.code === 'notFound') onFileMissing(id);
              }} />
          </div>}
          {waiting && <>
            {image && <img className="mc-picture mc-picture-waiting" src={image} alt="" />}
            <div className="mc-waiting" role="status"><span className="viewer-spinner" aria-hidden="true" />{t('viewerLoading')}</div>
          </>}
        </>}
      <div role="group" aria-label={t('mcView')} className={`viewer-toggle mc-view-choice ${compact ? 'viewer-toggle-compact' : ''}`}>
        <button type="button" aria-pressed={view === '3d'} onClick={() => onViewChange('3d')}>{t('detailViewer3d')}</button>
        <button type="button" aria-pressed={view === 'image'} onClick={() => onViewChange('image')}>{t('displayPreferenceThumbnail')}</button>
      </div>
    </div>
    <dl className="mc-facts">
      {facts.map(fact => <div key={fact.label} className={fact.extra ? 'mc-fact-extra' : undefined}>
        <dt>{fact.label}</dt>
        <dd className={fact.value === null ? 'mc-unknown' : undefined}>{fact.value ?? t('mcUnknown')}</dd>
      </div>)}
    </dl>
  </>;
}
