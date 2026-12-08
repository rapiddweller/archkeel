import { createContext, useContext, useEffect, useState } from "react";
import type { ElkNode } from "elkjs";
import { readLayout, type Placement } from "./placement.js";

// The host page provides the layout engine; the application root hands it in through this port.
export type LayoutPort = (graph: ElkNode) => Promise<ElkNode>;
export const LayoutContext = createContext<LayoutPort>(() => Promise.reject(new Error("No layout engine.")));

// `undefined` while ELK arranges the graph, `null` when it failed. A new graph restarts the request.
export function usePlacement(graph: ElkNode | null): Placement | null | undefined {
  const layoutGraph = useContext(LayoutContext);
  const [result, setResult] = useState<{ graph: ElkNode; placement: Placement | null }>();
  useEffect(() => {
    if (graph === null) return;
    let active = true;
    async function place(input: ElkNode) {
      try {
        const output = await layoutGraph(input);
        if (active) setResult({ graph: input, placement: readLayout(output) });
      } catch {
        if (active) setResult({ graph: input, placement: null });
      }
    }
    void place(graph);
    return () => { active = false; };
  }, [graph, layoutGraph]);
  return result?.graph === graph ? result.placement : undefined;
}
