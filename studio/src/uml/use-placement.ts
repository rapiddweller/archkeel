import { createContext, useContext, useEffect, useState } from "react";
import type { ElkNode } from "elkjs";
import { layoutGraph } from "./layout-engine.js";
import { readLayout, type Placement } from "./placement.js";

// The port of the layout engine: Studio gives the real engine; a test can give another.
export type LayoutPort = (graph: ElkNode) => Promise<ElkNode>;
export const LayoutContext = createContext<LayoutPort>(layoutGraph);

// `undefined` while ELK arranges the graph, `null` when it failed. A new graph restarts the request.
export function usePlacement(graph: ElkNode | null): Placement | null | undefined {
  const layoutOf = useContext(LayoutContext);
  const [result, setResult] = useState<{ graph: ElkNode; placement: Placement | null }>();
  useEffect(() => {
    if (graph === null) return;
    let active = true;
    async function place(input: ElkNode) {
      try {
        const output = await layoutOf(input);
        if (active) setResult({ graph: input, placement: readLayout(output) });
      } catch {
        if (active) setResult({ graph: input, placement: null });
      }
    }
    void place(graph);
    return () => { active = false; };
  }, [graph, layoutOf]);
  return result?.graph === graph ? result.placement : undefined;
}
