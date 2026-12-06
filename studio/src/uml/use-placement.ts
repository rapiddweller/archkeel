import { useEffect, useState } from "react";
import type { ElkNode } from "elkjs";
import { readLayout, type Placement } from "./placement.js";

// `undefined` while ELK arranges the graph, `null` when it failed. A new graph restarts the request.
export function usePlacement(graph: ElkNode | null): Placement | null | undefined {
  const [result, setResult] = useState<{ graph: ElkNode; placement: Placement | null }>();
  useEffect(() => {
    if (graph === null) return;
    let active = true;
    async function place(input: ElkNode) {
      try {
        const output = await window.ArchkeelReportPlacement.layout(input);
        if (active) setResult({ graph: input, placement: readLayout(output) });
      } catch {
        if (active) setResult({ graph: input, placement: null });
      }
    }
    void place(graph);
    return () => { active = false; };
  }, [graph]);
  return result?.graph === graph ? result.placement : undefined;
}
