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
});
