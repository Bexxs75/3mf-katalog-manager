import { screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { VolumesNotice } from './VolumesNotice';
import rustCommands from '../../../src-tauri/src/commands/splitter.rs?raw';
import { detailKeys, SplitErrorText } from './useSplitOperation';
import { show } from './testSupport';
import { de } from '../../i18n/de';
import { en } from '../../i18n/en';
import { es } from '../../i18n/es';
import { fr } from '../../i18n/fr';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), warn: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined), debug: vi.fn().mockResolvedValue(undefined) }));

describe('VolumesNotice', () => {
  it('counts the volumes of every figure and says what happens to them', () => {
    show(<VolumesNotice figures={[{ objectId: 1, name: 'Bär', plate: 1, negativeVolumes: 2 }, { objectId: 2, name: 'Panda', plate: 1, negativeVolumes: 2, modifierVolumes: 1 }]} />);
    const note = screen.getByRole('note');
    expect(note).toHaveTextContent(de.splitModifiersLeftOut.replace('{0}', '1'));
    expect(note).toHaveTextContent(de.splitNegativeVolumesApplied.replace('{0}', '4'));
  });

  it('says nothing for a file without such volumes or an older engine', () => {
    show(<VolumesNotice figures={[{ objectId: 1, name: 'A', plate: null }, { objectId: 2, name: 'B', plate: null, modifierVolumes: null }]} />);
    expect(screen.queryByRole('note')).toBeNull();
  });

  it('a negative volume the engine could not take away gets its own reason and way out', () => {
    show(<SplitErrorText error={{ message: 'splitterFailed', unexpected: false, params: ['splitterErrNegativeVolume'] }} />);
    expect(screen.getByText(de.splitterErrNegativeVolume)).toBeInTheDocument();
  });

  it('suggests the patch method for likely closed cavities in a layer split', () => {
    show(<SplitErrorText error={{ message: 'splitterFailed', unexpected: false, params: ['splitterErrLayerCavities'] }} />);
    expect(screen.getByText(/geschlossene Hohlräume/)).toHaveTextContent(de.splitColorMethodPatch);
  });

  it('uses the same detail keys as the Rust engine error mapping', () => {
    const mapping = rustCommands.match(/match e\.detail\.as_deref\(\)\s*\{([\s\S]*?)_ => e\.message_key/);
    const keys = Array.from(mapping?.[1].matchAll(/"(splitterErr\w+)"/g) ?? [], match => match[1]);
    expect([...detailKeys].sort()).toEqual([...new Set(keys)].sort());
  });

  it('uses the usual form of address for the layer fallback', () => {
    expect(de.splitterErrLayerCavities).toContain('Verwende „');
    expect(es.splitterErrLayerCavities).toContain('Usa «');
    expect(fr.splitterErrLayerCavities).toContain('Utilisez «');
  });

  it('has its texts in every language', () => {
    for (const dict of [de, en, fr, es]) {
      for (const key of ['splitModifiersLeftOut', 'splitNegativeVolumesApplied', 'splitterErrNegativeVolume'] as const) expect(dict[key], key).toBeTruthy();
      expect(dict.splitModifiersLeftOut).toContain('{0}');
      expect(dict.splitNegativeVolumesApplied).toContain('{0}');
    }
  });
});
