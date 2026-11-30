import { createContext, useContext, useEffect, useRef } from 'react';

export type Tool = 'plane' | 'color' | 'paint' | 'fit' | 'connectors' | 'check';

/** The workspace owns the fixed action bar; each tool panel registers what its main button does. */
export interface ToolActionRegistry {
  register: (tool: Tool, run: () => void) => void;
  unregister: (tool: Tool) => void;
  setDisabled: (tool: Tool, disabled: boolean) => void;
}

export const ToolActionContext = createContext<ToolActionRegistry | null>(null);

/**
 * Hands the panel's main action to the action bar. Returns true when a bar exists; the panel
 * then leaves out its own main button (without a bar, e.g. in a test, it keeps it).
 */
export function useToolAction(tool: Tool, disabled: boolean, run: () => void): boolean {
  const registry = useContext(ToolActionContext);
  const runRef = useRef(run);
  runRef.current = run;
  useEffect(() => {
    registry?.register(tool, () => runRef.current());
    return () => registry?.unregister(tool);
  }, [registry, tool]);
  useEffect(() => { registry?.setDisabled(tool, disabled); }, [registry, tool, disabled]);
  return !!registry;
}
