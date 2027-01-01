import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Background, Handle, MarkerType, Position, ReactFlow, type Edge, type Node, type NodeProps } from "@xyflow/react";
import type { Evidence } from "./call-evidence.js";

export interface Card {
  id: string;
  evidence: Evidence | "group";
  content: ReactNode;
}

type Tile = Node<{ side: "in" | "out" | "focus"; content: ReactNode }, "call">;

function CallNode({ data }: NodeProps<Tile>) {
  return <div className={"call-node call-" + data.side}>
    {data.side !== "in" && <Handle type="target" position={Position.Left} isConnectable={false} />}
    {data.content}
    {data.side !== "out" && <Handle type="source" position={Position.Right} isConnectable={false} />}
  </div>;
}

const nodeTypes = { call: CallNode };
const dash = { direct: "", partial: "10 3 2 3", snapshot: "7 4", index: "2 4", candidate: "8 4 2 4", unknown: "2 5", group: "" };

export function CallDiagram({ incoming, outgoing, focus, zoom = 1 }: {
  incoming: Card[]; outgoing: Card[]; focus: ReactNode; zoom?: number;
}) {
  const board = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const el = board.current;
    if (!el) return;
    const observer = new ResizeObserver(([entry]) => setSize(entry.contentRect));
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  const { width, height } = size;
  const w = Math.floor(width * 0.294);
  const gap = Math.floor(width * 0.056);
  const centerWidth = width - 2 * (w + gap);
  const nodes: Tile[] = [];
  const edges: Edge[] = [];
  if (width > 0) {
    nodes.push({
      id: "focus", type: "call", position: { x: w + gap, y: 0 },
      width: centerWidth, height, data: { side: "focus", content: focus },
    });
    function column(side: "in" | "out", cards: Card[]) {
      if (!cards.length) return;
      const left = side === "in";
      const step = Math.min(87, height / cards.length);
      cards.forEach(({ id, evidence, content }, i) => {
        const node = side + "-" + id;
        const color = "var(--call-" + evidence + ")";
        nodes.push({
          id: node, type: "call", position: { x: left ? 0 : width - w, y: (height - cards.length * step) / 2 + i * step + 3 },
          width: w, height: step - 6, data: { side, content },
        });
        edges.push({
          id: node, source: left ? node : "focus", target: left ? "focus" : node,
          style: { stroke: color, strokeWidth: 1.8, strokeDasharray: dash[evidence] },
          markerEnd: { type: MarkerType.ArrowClosed, color, width: 12, height: 12 },
        });
      });
    }
    column("in", incoming);
    column("out", outgoing);
  }
  // Scale down cleanly below 100% (without minHeight clamping) so 85% actually shrinks.
  const pct = `${Math.round(zoom * 100)}%`;
  const innerStyle = {
    width: pct,
    height: pct,
    ...(zoom < 1 ? { minHeight: 0, marginInline: "auto" } : {}),
  };
  return <div className="call-canvas" data-zoom={Math.round(zoom * 100)}>
    <div className="call-canvas-inner" ref={board} style={innerStyle}>
    {width > 0 && <ReactFlow nodes={nodes} edges={edges} nodeTypes={nodeTypes}
      nodesDraggable={false} nodesConnectable={false} elementsSelectable={false}
      nodesFocusable={false} edgesFocusable={false} panOnDrag={false} zoomOnScroll={false}
      zoomOnDoubleClick={false} zoomOnPinch={false} preventScrolling={false} panOnScroll={false}>
      <Background gap={17} color="var(--line-strong)" size={0.75} />
    </ReactFlow>}
    </div>
  </div>;
}
