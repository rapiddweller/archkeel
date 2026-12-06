import ELK, { type ElkNode } from 'elkjs/lib/elk.bundled.js';
import type { Operation } from '../contract/model';
import { resolveType, type Tree } from '../contract/tree';
import { umlType } from '../contract/typeexpr';
import type { Card, Diagram } from './project';

// ELK places the cards; a stored position (.archkeel.layout.json) wins for a
// component card. Sizes follow the text that a card shows, so ELK sees real boxes.

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

const elk = new ELK();
export const FIELD_LIMIT = 6;
const LINE = 18;

export function operationLabel(op: Operation): string {
  if (!op.signature) return `${op.name}(…)`;
  const params = op.signature.parameters.map((p) => `${p.name}${p.omittable ? '?' : ''}: ${umlType(p.type)}`).join(', ');
  const ret = umlType(op.signature.returns);
  return `${op.name}(${params}): ${op.async ? `Promise<${ret}>` : ret}`;
}

function size(tree: Tree, card: Card): { w: number; h: number } {
  switch (card.kind) {
    case 'component':
    case 'frame':
      return { w: 250, h: 116 };
    case 'interface': {
      const ops = tree.byId.get(card.owner)?.doc.provides?.find((i) => i.id === card.iface)?.operations ?? [];
      const lines = ops.reduce((n, op) => n + (operationLabel(op).length > 46 ? 2 + (op.signature?.parameters.length ?? 0) : 1) + (op.errors ? 1 : 0), 0);
      return { w: 340, h: 64 + LINE * Math.max(lines, 1) };
    }
    case 'datatype': {
      const t = resolveType(tree, card.owner, card.name)?.type;
      const rows = !t || t.kind === 'opaque' ? 1 : t.kind === 'record' ? t.fields.length : t.values.length;
      return { w: 270, h: 64 + LINE * Math.min(rows, FIELD_LIMIT) + (rows > FIELD_LIMIT ? LINE : 0) };
    }
  }
}

export async function layout(tree: Tree, d: Diagram, saved: Map<string, { x: number; y: number }>): Promise<Map<string, Box>> {
  const elkNode = (c: Card): ElkNode => {
    const { w, h } = size(tree, c);
    return { id: c.id, width: w, height: h };
  };
  const frame = d.cards.find((c) => c.kind === 'frame');
  const children: ElkNode[] = d.cards
    .filter((c) => c.kind !== 'frame' && !(c.kind === 'component' && c.parent))
    .map(elkNode);
  if (frame) {
    children.push({
      id: frame.id,
      layoutOptions: { 'elk.padding': '[top=64,left=32,bottom=32,right=32]' },
      children: d.cards.filter((c) => c.kind === 'component' && c.parent === frame.id).map(elkNode),
    });
  }
  const graph: ElkNode = {
    id: 'root',
    layoutOptions: {
      'elk.algorithm': 'layered',
      'elk.direction': d.view === 'interface' ? 'RIGHT' : 'DOWN',
      'elk.hierarchyHandling': 'INCLUDE_CHILDREN',
      'elk.spacing.nodeNode': '56',
      'elk.layered.spacing.nodeNodeBetweenLayers': '96',
      'elk.layered.nodePlacement.strategy': 'NETWORK_SIMPLEX',
    },
    children,
    edges: d.edges.map((e) => ({ id: e.id, sources: [e.source], targets: [e.target] })),
  };
  const out = new Map<string, Box>();
  const walk = (n: ElkNode) => {
    for (const c of n.children ?? []) {
      out.set(c.id, { x: c.x ?? 0, y: c.y ?? 0, w: c.width ?? 0, h: c.height ?? 0 });
      walk(c);
    }
  };
  walk(await elk.layout(graph));
  for (const c of d.cards) {
    const p = saved.get(c.id);
    const box = out.get(c.id);
    if (p && box && c.kind === 'component' && !c.parent) out.set(c.id, { ...box, x: p.x, y: p.y });
  }
  return out;
}
