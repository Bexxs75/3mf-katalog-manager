import { act, render } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useRef } from 'react';
import { useModelWindow } from './useModelWindow';

const ids = Array.from({ length: 62 }, (_, index) => `m${index}`);
const tall = (id: string) => /[37]$/.test(id);

function Harness({ fallbackHeight = 45 }: { fallbackHeight?: number }) {
  const scrollerRef = useRef<HTMLDivElement>(null);
  return <div ref={scrollerRef} data-testid="scroller">
    <Section scrollerRef={scrollerRef} fallbackHeight={fallbackHeight} />
  </div>;
}
function Section({ scrollerRef, fallbackHeight }: { scrollerRef: React.RefObject<HTMLDivElement | null>; fallbackHeight: number }) {
  const w = useModelWindow({ ids, containerRef: scrollerRef, gap: 0, fallbackHeight });
  return <div ref={w.rootRef} data-testid="root">
    <div style={{ height: w.topSpacer }} />
    {ids.slice(w.startIndex, w.endIndex).map(id => <div key={id} data-model-id={id}>{id}</div>)}
    <div style={{ height: w.bottomSpacer }} />
  </div>;
}

describe('useModelWindow', () => {
  beforeEach(() => {
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      const id = this.getAttribute('data-model-id');
      const height = id ? (tall(id) ? 80 : 45) : 0;
      const width = this.dataset.testid === 'root' ? 800 : 0;
      // The section sits at the top of the scroller, so scrolling moves it up.
      const top = this.dataset.testid === 'root' ? -(this.parentElement?.scrollTop ?? 0) : 0;
      return { x: 0, y: top, top, left: 0, right: width, bottom: top + height, width, height, toJSON: () => ({}) } as DOMRect;
    });
    vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(600);
  });
  afterEach(() => vi.restoreAllMocks());

  it('does not loop when cards have different heights while scrolling', async () => {
    const errors = vi.spyOn(console, 'error').mockImplementation(() => {});
    const { getByTestId } = render(<Harness />);
    const scroller = getByTestId('scroller');
    await act(async () => {
      scroller.scrollTop = 2475;
      scroller.dispatchEvent(new Event('scroll'));
      await new Promise(resolve => setTimeout(resolve, 50));
    });
    for (const top of [2475, 2430]) {
      await act(async () => {
        scroller.scrollTop = top;
        scroller.dispatchEvent(new Event('scroll'));
        await new Promise(resolve => setTimeout(resolve, 30));
      });
    }
    expect(errors.mock.calls.flat().join(' ')).not.toMatch(/Maximum update depth/);
    expect(getByTestId('root').querySelectorAll('[data-model-id]').length).toBeGreaterThan(0);
  });

  it('measures again when the column count changes, so a narrow start leaves no oversized rows (#263)', async () => {
    let width = 300;
    const observers = new Set<() => void>();
    vi.stubGlobal('ResizeObserver', class { constructor(private callback: () => void) {} observe() { observers.add(this.callback); } disconnect() { observers.delete(this.callback); } });
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      // The measurement right after widening still sees stretched cards: the DOM keeps the old column count.
      const columns = Number(this.parentElement?.dataset.columns ?? 1);
      const height = this.hasAttribute('data-model-id') ? (width === 300 ? 150 : columns < 4 ? 600 : 280) : 0;
      // Below four columns the test cards stretch over the row, like the real tiles below three.
      const w = this.dataset.testid === 'grid' ? width : this.hasAttribute('data-model-id') ? (columns < 4 ? Math.round(width / columns) : 190) : 0;
      return { x: 0, y: 0, top: 0, left: 0, right: w, bottom: height, width: w, height, toJSON: () => ({}) } as DOMRect;
    });
    function Grid() {
      const scrollerRef = useRef<HTMLDivElement>(null);
      return <div ref={scrollerRef}><Cards scrollerRef={scrollerRef} /></div>;
    }
    function Cards({ scrollerRef }: { scrollerRef: React.RefObject<HTMLDivElement | null> }) {
      const w = useModelWindow({ ids, containerRef: scrollerRef, minWidth: 190, gap: 14, fallbackHeight: 265 });
      return <div ref={w.rootRef} data-testid="grid" data-columns={w.columns}>
        {ids.slice(w.startIndex, w.endIndex).map(id => <div key={id} data-model-id={id}>{id}</div>)}
        <div data-testid="rest" style={{ height: w.bottomSpacer }} />
      </div>;
    }
    const { getByTestId } = render(<Grid />);
    await act(async () => { await new Promise(resolve => setTimeout(resolve, 30)); });
    width = 1300;
    await act(async () => { observers.forEach(callback => callback()); await new Promise(resolve => setTimeout(resolve, 30)); });
    const rest = parseFloat(getByTestId('rest').style.height);
    expect(rest).toBeGreaterThan(0);
    expect(rest % 294).toBe(0);
    vi.unstubAllGlobals();
  });

  it('drops the stretched height also when the window is empty right after widening far down the list (#263)', async () => {
    let width = 300;
    const observers = new Set<() => void>();
    vi.stubGlobal('ResizeObserver', class { constructor(private callback: () => void) {} observe() { observers.add(this.callback); } disconnect() { observers.delete(this.callback); } });
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      const card = this.hasAttribute('data-model-id');
      const columns = Number(this.parentElement?.dataset.columns ?? 1);
      // Stretched tiles (below three columns) are as tall as they are wide, fixed ones 280px.
      const w = card ? (columns < 3 ? Math.round(width / columns) : 190) : this.dataset.testid === 'grid' ? width : 0;
      const height = card ? (columns < 3 ? w + 90 : 280) : 0;
      // The grid sits at the top of the scroller, so scrolling moves it up.
      const top = this.dataset.testid === 'grid' ? -(this.parentElement?.scrollTop ?? 0) : 0;
      return { x: 0, y: top, top, left: 0, right: w, bottom: top + height, width: w, height, toJSON: () => ({}) } as DOMRect;
    });
    function Grid() {
      const scrollerRef = useRef<HTMLDivElement>(null);
      return <div ref={scrollerRef} data-testid="scroller"><Cards scrollerRef={scrollerRef} /></div>;
    }
    function Cards({ scrollerRef }: { scrollerRef: React.RefObject<HTMLDivElement | null> }) {
      const w = useModelWindow({ ids, containerRef: scrollerRef, minWidth: 190, gap: 14, fallbackHeight: 265 });
      return <div ref={w.rootRef} data-testid="grid" data-columns={w.columns} data-total={w.emptyHeight ?? ''}>
        <div data-testid="top" style={{ height: w.topSpacer }} />
        {ids.slice(w.startIndex, w.endIndex).map(id => <div key={id} data-model-id={id}>{id}</div>)}
        <div data-testid="rest" style={{ height: w.bottomSpacer }} />
      </div>;
    }
    const { getByTestId } = render(<Grid />);
    const scroller = getByTestId('scroller');
    const wait = () => act(async () => { await new Promise(resolve => setTimeout(resolve, 30)); });
    const scrollTo = async (top: number) => { await act(async () => { scroller.scrollTop = top; scroller.dispatchEvent(new Event('scroll')); }); await wait(); };
    const shown = () => getByTestId('grid').querySelectorAll('[data-model-id]').length;
    await wait();
    // One column of 300px: rows of 404px, 62 of them; far down.
    await scrollTo(22000);
    expect(shown()).toBeGreaterThan(0);
    width = 1300;
    await act(async () => { observers.forEach(callback => callback()); });
    await wait();
    // Six columns: the old position lies behind the new end, so no card is rendered and none can be measured.
    expect(getByTestId('grid').dataset.columns).toBe('6');
    expect(shown()).toBe(0);
    // The browser clamps the scroll position to the content; cards appear again and are measured.
    await scrollTo(Math.max(0, Number(getByTestId('grid').dataset.total) - 600));
    await act(async () => { observers.forEach(callback => callback()); });
    await wait();
    await scrollTo(0);
    // 11 rows of 280 + 14px; with the stretched height kept it would be a multiple of 1404.
    expect(shown() / 6 * 294 + parseFloat(getByTestId('rest').style.height)).toBe(11 * 294);
    vi.unstubAllGlobals();
  });
});
