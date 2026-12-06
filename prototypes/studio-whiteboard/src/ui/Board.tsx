import { Background, Controls, MiniMap, ReactFlow, useNodesState, useReactFlow, type Edge } from '@xyflow/react';
import { useEffect, useMemo, useState } from 'react';
import type { Tree } from '../contract/tree';
import type { Change } from '../views/changes';
import { layout, type Box } from '../views/layout';
import type { Card, Diagram } from '../views/project';
import { nodeTypes, type CardNode } from './cards';

interface Props {
  tree: Tree;
  diagram: Diagram;
  saved: Map<string, { x: number; y: number }>;
  changeOf: (cardId: string) => Change | undefined;
  selectedCard: string | null;
  arrangeTick: number;
  onSelect: (card: Card) => void;
  onDrill: (id: string) => void;
  onPlace: (positions: { id: string; x: number; y: number }[]) => void;
}

function toNodes(p: Props, boxes: Map<string, Box>): CardNode[] {
  return p.diagram.cards.map((card) => {
    const b = boxes.get(card.id) ?? { x: 0, y: 0, w: 250, h: 116 };
    const parent = card.kind === 'component' ? card.parent : undefined;
    return {
      id: card.id,
      type: card.kind,
      position: { x: b.x, y: b.y },
      ...(parent ? { parentId: parent, extent: 'parent' as const } : {}),
      style: { width: b.w, height: b.h },
      zIndex: card.kind === 'frame' ? -1 : 1,
      data: { card, tree: p.tree, change: p.changeOf(card.id), selected: p.selectedCard === card.id, drill: p.onDrill },
    };
  });
}

export function Board(p: Props) {
  const [boxes, setBoxes] = useState<Map<string, Box>>(new Map());
  const [nodes, setNodes, onNodesChange] = useNodesState<CardNode>([]);
  const flow = useReactFlow();

  // Layout runs when the diagram's structure changes, not on every text edit.
  const shape = useMemo(
    () => JSON.stringify([p.diagram.view, p.diagram.scope, p.diagram.cards.map((c) => c.id), p.diagram.edges.map((e) => e.id), p.arrangeTick]),
    [p.diagram, p.arrangeTick],
  );
  useEffect(() => {
    let live = true;
    layout(p.tree, p.diagram, p.saved).then((b) => {
      if (!live) return;
      setBoxes(b);
      requestAnimationFrame(() => flow.fitView({ padding: 0.15, duration: 250, maxZoom: 1 }));
    });
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shape]);

  useEffect(() => setNodes(toNodes(p, boxes)), [boxes, p.tree, p.diagram, p.selectedCard, p.changeOf]); // eslint-disable-line react-hooks/exhaustive-deps

  const edges = useMemo(() => edgesOf(p.diagram), [p.diagram]);

  return (
    <ReactFlow
      nodes={nodes}
      edges={edges}
      nodeTypes={nodeTypes}
      onNodesChange={onNodesChange}
      onNodeClick={(_, n) => p.onSelect(n.data.card)}
      onNodeDoubleClick={(_, n) => n.data.card.kind === 'component' && p.onDrill(n.data.card.node)}
      onNodeDragStop={(_, n) => {
        if (n.data.card.kind === 'component' && !n.data.card.parent) p.onPlace([{ id: n.id, x: Math.round(n.position.x), y: Math.round(n.position.y) }]);
      }}
      minZoom={0.15}
      fitView
      proOptions={{ hideAttribution: true }}
    >
      <svg style={{ position: 'absolute', width: 0, height: 0 }}>
        <defs>
          <marker id="uml-realize" viewBox="0 0 12 12" refX="11" refY="6" markerWidth="14" markerHeight="14" orient="auto-start-reverse">
            <path d="M0,0 L12,6 L0,12 z" fill="var(--bg)" stroke="var(--line)" />
          </marker>
          <marker id="uml-depend" viewBox="0 0 12 12" refX="11" refY="6" markerWidth="12" markerHeight="12" orient="auto-start-reverse">
            <path d="M0,0 L12,6 L0,12" fill="none" stroke="var(--line)" strokeWidth="1.5" />
          </marker>
        </defs>
      </svg>
      <Background gap={22} size={1} color="#2a3242" />
      <MiniMap pannable zoomable className="minimap" nodeColor="#2a3550" maskColor="rgba(10,12,18,0.7)" />
      <Controls showInteractive={false} />
    </ReactFlow>
  );
}

function edgesOf(d: Diagram): Edge[] {
  const sideways = d.view === 'interface';
  return d.edges.map((e) => ({
    id: e.id,
    source: e.source,
    target: e.target,
    ...(sideways ? { sourceHandle: 'r', targetHandle: 'l' } : {}),
    type: 'smoothstep',
    label: e.kind === 'dependency' ? `${e.required ? '«requires» ' : ''}${e.label}` : undefined,
    markerEnd: e.kind === 'realization' ? 'uml-realize' : e.kind === 'dependency' ? 'uml-depend' : undefined,
    className: `edge-${e.kind}${e.required ? ' required' : ''}${e.planned ? ' planned' : ''}`,
    labelBgPadding: [6, 3] as [number, number],
    labelBgBorderRadius: 3,
    labelStyle: { fill: '#c8d0e0', fontSize: 11 },
    labelBgStyle: { fill: '#141924' },
  }));
}
