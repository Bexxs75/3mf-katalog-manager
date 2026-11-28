import { createContext, useContext } from 'react';

/** Opens the splitter area with a model preselected; absent where there is no splitter (web build, tests). */
export const SplitterNavigationContext = createContext<((model: { id: string; name: string }) => void) | undefined>(undefined);

export const useOpenSplitterArea = () => useContext(SplitterNavigationContext);
