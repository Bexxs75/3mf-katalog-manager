import { describe, expect, it } from 'vitest';
import { leaveKind, planLeave } from './splitterGuard';

describe('leaveKind', () => {
  it('asks nothing while nothing would be lost', () => {
    expect(leaveKind({ running: false, unsaved: false })).toBe('none');
  });
  it('asks about a running calculation before an unsaved result', () => {
    expect(leaveKind({ running: true, unsaved: true })).toBe('running');
    expect(leaveKind({ running: true, unsaved: false })).toBe('running');
  });
  it('asks about an unsaved result', () => {
    expect(leaveKind({ running: false, unsaved: true })).toBe('unsaved');
  });
});

describe('planLeave', () => {
  it('goes on without a question when nothing is at stake', () => {
    expect(planLeave('none', 'stay')).toEqual({ proceed: true, save: false, cancelRun: false });
  });
  it('stays when the user cancels the question', () => {
    expect(planLeave('unsaved', 'stay')).toEqual({ proceed: false, save: false, cancelRun: false });
    expect(planLeave('running', 'stay')).toEqual({ proceed: false, save: false, cancelRun: false });
  });
  it('discarding a running calculation stops it first', () => {
    expect(planLeave('running', 'discard')).toEqual({ proceed: true, save: false, cancelRun: true });
  });
  it('discarding an unsaved result just goes on', () => {
    expect(planLeave('unsaved', 'discard')).toEqual({ proceed: true, save: false, cancelRun: false });
  });
  it('saving goes on only after the save, and is not possible during a calculation', () => {
    expect(planLeave('unsaved', 'save')).toEqual({ proceed: true, save: true, cancelRun: false });
    expect(planLeave('running', 'save').proceed).toBe(false);
  });
});
