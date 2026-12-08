import { beforeEach } from 'vitest';
import { resetUiSettings } from '../lib/uiSettings';
import '@testing-library/jest-dom/vitest';
import { configure } from '@testing-library/react';

// The ceiling of waitFor and findBy*, not a wait: a query that succeeds returns at once. The default of one
// second is too tight for role queries on a large jsdom tree when the whole suite shares few cores.
configure({ asyncUtilTimeout: 5000 });

// The web settings page lives in the address (#einstellungen); a test must not start on the previous test's page.
beforeEach(() => { resetUiSettings(); window.history.replaceState(null, '', '/'); });

// jsdom has no matchMedia - useTheme.ts (system preference) needs it.
if (!window.matchMedia) {
  window.matchMedia = (query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addEventListener: () => {},
    removeEventListener: () => {},
    addListener: () => {},
    removeListener: () => {},
    dispatchEvent: () => false,
  }) as unknown as MediaQueryList;
}
