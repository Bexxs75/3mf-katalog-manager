import { describe, expect, it } from 'vitest';
import { meshVerdict } from './splitMeshVerdict';
import type { CheckMeshResult } from './api/splitter';

const object = (over: Partial<CheckMeshResult['objects'][number]['report']> = {}): CheckMeshResult['objects'][number] => ({
  objectId: 1, report: { holes: [], open_edges: { count: 0 }, parts: [{}], self_intersections: { count: 0 }, watertight: true, ...over },
});

describe('meshVerdict', () => {
  it('has no verdict without checkable objects', () => {
    expect(meshVerdict({ objects: [] })).toBeNull();
  });
  it('is green for a closed, single, clean model', () => {
    expect(meshVerdict({ objects: [object()] })?.level).toBe('green');
  });
  it('is green when self-intersections were not checked', () => {
    expect(meshVerdict({ objects: [object({ self_intersections: null })] })?.level).toBe('green');
  });
  it('is yellow for loose parts or self-intersections on a closed model', () => {
    expect(meshVerdict({ objects: [object({ parts: [{}, {}, {}] })] })).toMatchObject({ level: 'yellow', looseParts: 2 });
    expect(meshVerdict({ objects: [object({ self_intersections: { count: 3 } })] })).toMatchObject({ level: 'yellow', intersections: 3 });
  });
  it('distinguishes a non-watertight mesh without openings', () => {
    expect(meshVerdict({ objects: [object({ watertight: false })] })).toMatchObject({ level: 'red', unclean: true });
  });
  it('is red when holes, open edges or a non-watertight object exist, summed over objects', () => {
    expect(meshVerdict({ objects: [object(), object({ holes: [{}, {}], open_edges: { count: 6 }, watertight: false })] }))
      .toMatchObject({ level: 'red', holes: 2, openEdges: 6 });
    expect(meshVerdict({ objects: [object({ watertight: false })] })?.level).toBe('red');
  });
});
