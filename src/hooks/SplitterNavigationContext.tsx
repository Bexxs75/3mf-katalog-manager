import { createContext, useContext } from 'react';

/** `ai`: the user chose "Edit with AI in the splitter" (the splitter then hints at connecting an AI program when none is). */
export interface OpenSplitterOptions { ai?: boolean }

/** Opens the splitter area with a model preselected; absent where there is no splitter (web build, tests). */
export const SplitterNavigationContext = createContext<((model: { id: string; name: string }, options?: OpenSplitterOptions) => void) | undefined>(undefined);

export const useOpenSplitterArea = () => useContext(SplitterNavigationContext);
