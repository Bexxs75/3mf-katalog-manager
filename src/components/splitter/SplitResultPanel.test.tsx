import { createRef } from 'react';
import { fireEvent, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { initialSelection, SplitResultPanel } from './SplitResultPanel';
import { show } from './testSupport';
import { de } from '../../i18n/de';
import { en } from '../../i18n/en';
import { fr } from '../../i18n/fr';
import { es } from '../../i18n/es';
import { colorSplitResult } from './ColorSplitPanel';
import type { SavedParts } from '../../lib/api/splitter';

it('shows the no-clearance fallback warning from the engine and keeps its output selectable', () => {
  const result = colorSplitResult({ sessionId: 's', files: ['part-01.3mf'], result: {
    runId: 'r', parts: [], cuts: [], warnings: ['clearance_skipped'],
    warningDetails: [{ code: 'clearance_skipped', objectId: 42, reason: 'face_limit' }],
  } })!;
  show(<SplitResultPanel headingRef={createRef()} result={result} chosen={new Set([0])}
    onChosen={vi.fn()} saving={null} saved={null} error={null} />);
  expect(screen.getByRole('note')).toHaveTextContent(de.splitWarnClearanceSkipped);
  expect(screen.getByRole('checkbox')).toBeChecked();
  for (const language of [de, en, fr, es]) expect(language.splitWarnClearanceSkipped.length).toBeGreaterThan(30);
});

it('uses files order for selection and does not fabricate mesh statistics', () => {
  const onChosen = vi.fn();
  show(<SplitResultPanel headingRef={createRef()} result={{ sessionId: 's', files: ['z.3mf', 'a.3mf'], connectorParts: [] }} chosen={new Set([0, 1])} onChosen={onChosen} saving={null} saved={null} error={null} />);
  fireEvent.click(screen.getByRole('checkbox', { name: /^Teil 1/ }));
  expect(onChosen).toHaveBeenCalledWith(new Set([1]));
  // The engine's working names (part-01.3mf, z.3mf) never show: a part is "Teil n", saved as Name_Teil0n.
  expect(screen.queryByText(/z\.3mf/)).toBeNull();
  expect(document.body).toHaveTextContent(de.splitResultNamesHint);
  // Name, folder and bundle are asked in the save dialog, not here.
  expect(screen.queryByRole('textbox')).toBeNull();
  expect(screen.queryByText(de.splitPartOpen)).toBeNull();
  expect(screen.queryByText(de.splitResultNotExact)).toBeNull();
});

it('shows the filament of every colour part and the notes about the result', () => {
  show(<SplitResultPanel headingRef={createRef()} result={{ sessionId: 's', files: ['part-01.3mf', 'part-02.3mf'], connectorParts: [], notes: ['splitWarnFlatDropped'],
    partColors: { 'part-01.3mf': { filament: 1, color: '#844200', name: 'Bambu PLA Matte' }, 'part-02.3mf': { filament: 4 } } }}
  chosen={new Set([0, 1])} onChosen={vi.fn()} saving={null} saved={null} error={null} />);
  expect(screen.getByRole('checkbox', { name: 'Teil 1 · Filament 1 · Bambu PLA Matte' })).toBeInTheDocument();
  expect(screen.getByRole('checkbox', { name: 'Teil 2 · Filament 4' })).toBeInTheDocument();
  expect(screen.queryByText(/part-0/)).toBeNull();
  expect(screen.getByRole('note')).toHaveTextContent(de.splitWarnFlatDropped);
  const swatch = screen.getByRole('checkbox', { name: /^Teil 1/ }).nextElementSibling as HTMLElement;
  expect(swatch.style.background).toBe('rgb(132, 66, 0)');
});

it('lists colour layers by colour with weight, solids and thinnest spot, and warns about thin ones', () => {
  show(<SplitResultPanel headingRef={createRef()} chosen={new Set([0, 1, 2])} onChosen={vi.fn()} saving={null} saved={null} error={null} result={{
    sessionId: 's', files: ['part-01.3mf', 'part-02.3mf', 'part-03.3mf'], connectorParts: [], minWallMm: 0.8,
    partColors: { 'part-01.3mf': { filament: 1, color: '#ffffff', name: 'PLA' }, 'part-02.3mf': { filament: 3, color: '#c0392b' }, 'part-03.3mf': { filament: 4, color: '#2e86de' } },
    labels: { 'part-01.3mf': 'Farbe 1 (Weiß)', 'part-02.3mf': 'Farbe 3 (Rot)', 'part-03.3mf': 'Farbe 4 (Blau)' },
    partDetails: { 'part-01.3mf': { role: 'base', volumeMm3: 29192, solids: 4, minThicknessMm: 0.56, thinAreaMm2: 1377 }, 'part-02.3mf': { role: 'color', volumeMm3: 19181, solids: 5, minThicknessMm: 1.2, thinAreaMm2: 109 },
      'part-03.3mf': { role: 'color', volumeMm3: 400, solids: 1, minThicknessMm: 0.5, thinAreaMm2: 300,
        bodies: [{ name: 'Giebelhaus', minThicknessMm: 0.5, model: false }, { name: 'Kapelle', minThicknessMm: 0.6, model: true }, { name: 'Stuga', minThicknessMm: 1.3, model: false }] } },
  }} />);
  const base = screen.getByRole('checkbox', { name: /^Farbe 1 \(Weiß\) · Grundteil · PLA/ });
  // The base's thin spots are the model's own details: shown, not flagged.
  expect(base.closest('label')).toHaveTextContent('ca. 36,2 g · 4 Körper · dünnste Stelle 0,6 mm');
  expect(base.closest('label')).not.toHaveTextContent('dünner als');
  const blue = screen.getByRole('checkbox', { name: /^Farbe 4 \(Blau\)/ }).closest('label');
  expect(blue).toHaveTextContent('dünnste Stelle 0,5 mm (dünner als 0,8 mm)');
  // The thin objects by name, and why: the model itself or the colour border; thick enough ones are not named.
  expect(blue).toHaveTextContent(`Dünn: Giebelhaus 0,5 mm (${de.splitPartThinCut}); Kapelle 0,6 mm (${de.splitPartThinModel})`);
  expect(blue).not.toHaveTextContent('Stuga');
  const red = screen.getByRole('checkbox', { name: /^Farbe 3 \(Rot\)/ });
  expect(red.closest('label')).toHaveTextContent('ca. 23,8 g · 5 Körper · dünnste Stelle 1,2 mm');
  expect(red.closest('label')).not.toHaveTextContent('dünner als');
  expect(screen.queryByText(/Teil 1/)).toBeNull();
  expect(document.body).toHaveTextContent(de.splitResultNamesColorHint);
  expect((red.nextElementSibling as HTMLElement).style.background).toBe('rgb(192, 57, 43)');
});

it('names each divergent paint colour and its area with a colour chip', () => {
  show(<SplitResultPanel headingRef={createRef()} chosen={new Set([0])} onChosen={vi.fn()} saving={null} saved={null} error={null}
    result={{ sessionId: 's', files: ['painted.3mf'], connectorParts: [], paintDifferences: [
      { filament: 3, name: 'Dachrot', color: '#ff0000', previewMm2: 2202.4, appliedMm2: 805.4 },
      { filament: 4, color: '#0000ff', previewMm2: 0, appliedMm2: 50 },
    ] }} />);
  const note = screen.getByRole('note');
  expect(note).toHaveTextContent('Filament 3 · Dachrot: 1.397 mm²');
  expect(note).toHaveTextContent('Vorschau 2.202,4 mm², übernommen 805,4 mm²');
  expect(note).toHaveTextContent('Filament 4 · Blau: 50 mm²');
  expect((note.querySelector('span') as HTMLElement).style.backgroundColor).toBe('rgb(255, 0, 0)');
});


it('shows placed pegs and islands without pegs, including zero counts', () => {
  show(<SplitResultPanel headingRef={createRef()} result={{ sessionId: 's', files: ['part.3mf'], connectorParts: [], pegs: { placed: 0, islandsWithout: 2 } }}
    chosen={new Set([0])} onChosen={vi.fn()} saving={null} saved={null} error={null} />);
  expect(screen.getByRole('note')).toHaveTextContent('0 Zapfen · 2 Farbflächen ohne Zapfen');
  for (const language of [de, en, fr, es]) {
    expect(language.splitPegsResult).toContain('{placed}');
    expect(language.splitPegsResult).toContain('{without}');
    expect(language.splitPegsHint.length).toBeGreaterThan(30);
  }
});

it('explains each unpinned island and distinguishes zero thickness from unavailable measurements', () => {
  show(<SplitResultPanel headingRef={createRef()} result={{ sessionId: 's', files: ['part.3mf'], connectorParts: [], pegs: {
    placed: 0, islandsWithout: 2, diagnostics: [
      { objectId: 4, color: 3, island: 0, reason: 'base_too_thin', rejectionCounts: { base_too_thin: 2 }, baseThicknessMm: 0, normalDeviationDeg: 12.5 },
      { objectId: 4, color: 3, island: 1, reason: 'no_floor', rejectionCounts: { no_floor: 1 } },
    ],
  } }} chosen={new Set([0])} onChosen={vi.fn()} saving={null} saved={null} error={null} />);
  expect(screen.getByText(/Objekt 4, Farbe 3, Insel 1/)).toHaveTextContent(de.splitPegBaseTooThin);
  expect(screen.getByText(/Objekt 4, Farbe 3, Insel 1/)).toHaveTextContent('Dicke an der Messstelle: 0 mm');
  expect(screen.getByText(/Objekt 4, Farbe 3, Insel 1/)).toHaveTextContent('12,5°');
  expect(screen.getByText(/Objekt 4, Farbe 3, Insel 2/)).toHaveTextContent(de.splitPegNoFloor);
  expect(screen.getByText(/Objekt 4, Farbe 3, Insel 2/)).not.toHaveTextContent('Dicke');
  for (const language of [de, en, fr, es]) {
    expect(language.splitPegThickness).toContain('{value}');
    expect(language.splitPegDeviation).toContain('{value}');
    expect(language.splitPegNoFloor.length).toBeGreaterThan(10);
  }
});

it('counts connection islands rather than individual pegs and explains unconnected islands', () => {
  const result = colorSplitResult({ sessionId: 's', files: ['part.3mf'], result: {
    runId: 'r', parts: [], cuts: [], warnings: ['access_unchecked', 'rebate_skipped'], pegsPlaced: 9, rebatesPlaced: 1,
    connectionByIsland: [
      { objectId: 1, color: 2, island: 0, kind: 'peg' },
      { objectId: 1, color: 2, island: 1, kind: 'rebate' },
      { objectId: 1, color: 3, island: 0, kind: 'none', reason: 'no_access', accessCheck: 'b' },
      { objectId: 1, color: 3, island: 1, kind: 'none', reason: 'rebate_conflict' },
    ],
  } })!;
  show(<SplitResultPanel headingRef={createRef()} result={result} chosen={new Set([0])}
    onChosen={vi.fn()} saving={null} saved={null} error={null} />);
  expect(screen.getByText(de.splitConnectionResult.replace('{peg}', '1').replace('{rebate}', '1').replace('{none}', '2'))).toBeInTheDocument();
  expect(screen.getByText(new RegExp(de.splitRebateConflict))).toBeInTheDocument();
  expect(screen.getByText(de.splitWarnAccessUnchecked)).toBeInTheDocument();
  expect(screen.getByText(de.splitWarnRebateSkipped)).toBeInTheDocument();
  for (const language of [de, en, fr, es]) {
    expect(language.splitConnectionResult).toContain('{rebate}');
    expect(language.splitRebateNoAccessB).toContain('(b)');
    expect(language.splitRebateHint.length).toBeGreaterThan(30);
  }
});

it('shows physical rib count and per-island rejection reasons', () => {
  const result = colorSplitResult({ sessionId: 's', files: ['part.3mf'], result: {
    runId: 'r', parts: [], cuts: [], warnings: ['ribs_skipped', 'glue_recommended'], ribsPlaced: 3, ribsIslandsWithout: 1,
    connectionByIsland: [
      { objectId: 4, color: 2, island: 0, kind: 'rib', reason: 'requested' },
      { objectId: 4, color: 2, island: 1, kind: 'none', reason: 'rib_near_edge' },
    ],
  } })!;
  show(<SplitResultPanel headingRef={createRef()} result={result} chosen={new Set([0])}
    onChosen={vi.fn()} saving={null} saved={null} error={null} />);
  expect(screen.getByText(de.splitRibsResult.replace('{placed}', '3').replace('{without}', '1'))).toBeInTheDocument();
  expect(screen.getByText(new RegExp(de.splitRibNearEdge))).toBeInTheDocument();
  expect(screen.getByText(de.splitWarnRibsSkipped)).toBeInTheDocument();
  expect(screen.getByText(de.splitWarnGlueRecommended)).toBeInTheDocument();
  for (const language of [de, en, fr, es]) {
    expect(language.splitRibsResult).toContain('{placed}');
    expect(language.splitRibConflict.length).toBeGreaterThan(20);
  }
});

const saved = (patch: Partial<SavedParts> = {}): SavedParts => ({ folder: '/k', fileNames: ['Haus_Teil01.3mf', 'Haus_Teil02.3mf'], fileIds: ['11', '12'], bundleId: null, imported: null, ...patch });
const slicerPanel = (props: { saved: SavedParts | null; onOpenInSlicer?: (ids: string[]) => void }) => show(
  <SplitResultPanel headingRef={createRef()} result={{ sessionId: 's', files: ['a.3mf', 'b.3mf'], connectorParts: [] }} chosen={new Set([0, 1])}
    onChosen={vi.fn()} saving={null} error={null} {...props} />);

it('lists the saved parts for the slicer once they are in the catalog, and opens them by catalog id', () => {
  const onOpenInSlicer = vi.fn();
  slicerPanel({ saved: saved(), onOpenInSlicer });
  expect(screen.getByRole('listbox')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('option', { name: /Haus_Teil02\.3mf/ }));
  fireEvent.click(screen.getByRole('button', { name: de.openSelectionInSlicer }));
  expect(onOpenInSlicer).toHaveBeenCalledWith(['12']);
  expect(screen.queryByText(de.splitOpenNeedsSave)).toBeNull();
});

it('falls back to numbered names when the saved names do not line up with the saved ids', () => {
  slicerPanel({ saved: saved({ fileNames: ['x.3mf'] }), onOpenInSlicer: vi.fn() });
  expect(screen.getByRole('option', { name: /Teil 1/ })).toBeInTheDocument();
  expect(screen.getByRole('option', { name: /Teil 2/ })).toBeInTheDocument();
});

it('keeps the slicer button disabled and says why while the parts are not saved to the catalog', () => {
  const onOpenInSlicer = vi.fn();
  slicerPanel({ saved: null, onOpenInSlicer });
  const button = screen.getByRole('button', { name: de.splitOpenAllInSlicer });
  expect(button).toBeDisabled();
  expect(button).toHaveAccessibleDescription(de.splitOpenNeedsSave);
  fireEvent.click(button);
  expect(onOpenInSlicer).not.toHaveBeenCalled();
});

it('treats parts exported to a folder like unsaved ones: they are not in the catalog', () => {
  slicerPanel({ saved: saved({ fileIds: [] }), onOpenInSlicer: vi.fn() });
  expect(screen.getByRole('button', { name: de.splitOpenAllInSlicer })).toBeDisabled();
  expect(screen.queryByRole('listbox')).toBeNull();
});

it('leaves the slicer section out when the caller cannot open slicers', () => {
  slicerPanel({ saved: saved() });
  expect(screen.queryByRole('listbox')).toBeNull();
  expect(screen.queryByText(de.splitOpenNeedsSave)).toBeNull();
});

it('says how many of the parts will be saved, so "Fertig: 8 Teile" and 4 saved files do not contradict', () => {
  const files = ['a', 'b', 'c', 'd'].map(n => `${n}.3mf`);
  show(<SplitResultPanel headingRef={createRef()} result={{ sessionId: 's', files, connectorParts: [] }} chosen={new Set([0, 1])} onChosen={vi.fn()} saving={null} saved={null} error={null} />);
  expect(screen.getByText(de.splitResultChosen.replace('{0}', '2').replace('{1}', '4'))).toBeInTheDocument();
});

it('shows no chosen-count line while every part is chosen, and no engine file name as tooltip', () => {
  show(<SplitResultPanel headingRef={createRef()} result={{ sessionId: 's', files: ['part-01.3mf', 'part-02.3mf'], connectorParts: [] }} chosen={new Set([0, 1])} onChosen={vi.fn()} saving={null} saved={null} error={null} />);
  expect(screen.queryByText(/von 2 Teilen/)).toBeNull();
  expect(document.querySelector('[title*="part-0"]')).toBeNull();
});

const cutPart = (index: number, file: string, side: number) => ({ index, file, triangles: 12, volumeMm3: 500, bboxMin: [0, 0, 0] as [number, number, number], bboxMax: [10, 10, 5] as [number, number, number], sides: [side], watertight: true });
const cutPanel = (parts: ReturnType<typeof cutPart>[]) => show(
  <SplitResultPanel headingRef={createRef()} result={{ sessionId: 's', parts, backend: 'test', exact: true, capped: true }} chosen={new Set(parts.map(p => p.index))}
    onChosen={vi.fn()} saving={null} saved={null} error={null} />);

it('says how many files the parts become when parts on one side of the cut share a file', () => {
  // Three figures cut in two: six parts, one file per side.
  cutPanel([0, 1, 2, 3, 4, 5].map(i => cutPart(i, i < 3 ? 'part-01.3mf' : 'part-02.3mf', i < 3 ? 1 : -1)));
  expect(screen.getByRole('heading')).toHaveTextContent('Fertig: 6 Teile in 2 Dateien');
  expect(document.body).toHaveTextContent(de.splitResultNamesSharedHint);
  expect(screen.getAllByRole('checkbox')).toHaveLength(6);
  for (const language of [de, en, fr, es]) {
    for (const form of [language.splitResultTitleFiles.one, language.splitResultTitleFiles.other]) {
      expect(form).toContain('{parts}');
      expect(form).toContain('{count}');
    }
    expect(language.splitResultNamesSharedHint).toContain('_Teil01');
  }
});

it('keeps the plain title and names hint while every part has its own file', () => {
  cutPanel([cutPart(0, 'part-01.stl', 1), cutPart(1, 'part-02.stl', -1)]);
  expect(screen.getByRole('heading')).toHaveTextContent(/^Fertig: 2 Teile$/);
  expect(document.body).toHaveTextContent(de.splitResultNamesHint);
  expect(document.body).not.toHaveTextContent(de.splitResultNamesSharedHint);
});

it('keeps both tops for bounded faces, preserving first-plane selection otherwise', () => {
  const parts = [[1, -1], [-1, 1], [-1, -1]].map((sides, i) => ({ ...cutPart(i, String(i), sides[0]), sides }));
  expect([...initialSelection(parts, 'a', true)]).toEqual([0, 1]);
  expect([...initialSelection(parts, 'b', true)]).toEqual([2]);
  expect([...initialSelection(parts, 'a')]).toEqual([0]);
});

it('labels and selects the three stacked cut files as A and the remainder as B', () => {
  const parts = [[1, 1, 1], [1, 1, -1], [1, -1, -1], [-1, -1, -1]].map((sides, i) => ({
    ...cutPart(i, `part-${i + 1}.3mf`, sides[0]), sides,
  }));
  const chosen = initialSelection(parts, 'a', true);
  expect([...chosen]).toEqual([0, 1, 2]);
  expect([...initialSelection(parts, 'b', true)]).toEqual([3]);
  show(<SplitResultPanel bounded headingRef={createRef()} result={{ sessionId: 's', parts, backend: 'test', exact: true, capped: true }}
    chosen={chosen} onChosen={vi.fn()} saving={null} saved={null} error={null} />);
  expect(screen.getAllByRole('checkbox', { name: /\(A\)/, checked: true })).toHaveLength(3);
  expect(screen.getByRole('checkbox', { name: /\(B\)/, checked: false })).toBeInTheDocument();
});

it('warns about mesh defects without claiming that every failed edge check is an opening', () => {
  cutPanel([{ ...cutPart(0, 'rest.3mf', -1), watertight: false }]);
  expect(screen.getByText(de.splitPartOpen)).toHaveTextContent(/Netz/);
  for (const language of [de, en, fr, es]) {
    expect(language.splitPartOpen).not.toMatch(/offen|open|ouverte|abierta/i);
  }
});
