import { createContext } from 'react';

/**
 * The figures (object ids) the tools work on, or nothing for the whole model. Every operation on
 * the opened model sends them along; operations on the parts of a result ignore them.
 */
export const FigureScopeContext = createContext<number[] | undefined>(undefined);
