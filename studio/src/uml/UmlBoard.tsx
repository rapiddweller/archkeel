import { Background, Controls, Panel, ReactFlow, type NodeChange, type XYPosition } from "@xyflow/react";
import { useId, useMemo, useState, type ReactNode } from "react";
import "@xyflow/react/dist/style.css";
import "./uml.css";
import type { Placement, Route } from "./placement.js";
import { usePlacement } from "./use-placement.js";
import { interfaceItems, interfaceNotice, type DeclaredHold, type DesignBoardProps } from "../design-model/contracts.js";
import { CardActions, type BoardActions } from "./board-actions.js";
import { boardEdgeTypes, boardNodeTypes, Legend, Markers, type BoardEdge, type BoardNode } from "./uml-elements.js";
import { placeEdgeLabel, rectanglesOverlap, routeHitsCard, routesShareSegment, shiftRoute, type Rectangle } from "./uml-geometry.js";
import { buildInterfaceLayout, buildUmlLayout, cardName, type UmlCard, type UmlDrawing, type UmlLine } from "./uml-layout.js";

type Layout = Placement;
const noPositions: ReadonlyMap<string, XYPosition> = new Map();
const fitOptions = { padding: 0.1, maxZoom: 1.15 };
const zero = { x: 0, y: 0 };

function relationDescription(line: UmlLine, source: string, target: string) {
  switch (line.kind) {
    case "provided": return `${target} provides ${source}`;
    case "classifier-link": return `${target} interface detail`;
    case "type-reference": return `${source} references ${target}`;
    case "surface-link": return `${source} declares the public names ${target}`;
    case "socket": return `${source} uses the ${target} interface`;
    case "declared-dependency":
    case "declared-realization": return undefined;
    case "dependency":
    case "usage": return `${source} uses ${target}${line.label ? `: ${line.label}` : ""}`;
  }
}

function drawingGeometry(drawing: UmlDrawing, layout: Layout, positions: ReadonlyMap<string, XYPosition>, named: boolean) {
  const moved = new Map<string, XYPosition>();
  const boxes = new Map<string, Rectangle>();
  const offsets = new Map<string, XYPosition>();
  const nodes: BoardNode[] = [];
  for (const { id, position: start, parentId, width, height } of layout.nodes) {
    const card = drawing.cards.get(id);
    const position = positions.get(id) ?? start;
    const frame = parentId ? offsets.get(parentId) ?? zero : zero;
    const placed = { x: position.x + frame.x, y: position.y + frame.y };
    offsets.set(id, placed);
    if (!card) continue;
    moved.set(id, { x: position.x - start.x, y: position.y - start.y });
    boxes.set(id, { ...placed, width, height });
    const background = card.kind === "package" || card.kind === "interface-row";
    nodes.push({
      id, position: parentId && !drawing.cards.has(parentId) ? placed : position,
      parentId: parentId && drawing.cards.has(parentId) ? parentId : undefined,
      width, height, type: "umlCard", data: { card },
      draggable: !named && !background, selectable: false,
      zIndex: background ? 0 : 4,
      style: background ? { pointerEvents: "none" } : undefined,
    });
  }
  const routes = new Map<string, Route>();
  for (const line of drawing.lines) {
    const route = layout.routes.get(line.id);
    if (!route) continue;
    if (line.kind === "classifier-link") {
      const joint = boxes.get(line.joint);
      const card = drawing.cards.get(line.joint);
      const [first, ...rest] = route;
      const [entry] = first ?? [];
      if (joint && entry && card?.kind === "joint") {
        const x = joint.x + joint.width / 2;
        const y = joint.y + joint.height / 2 + (card.sockets[0]?.radius ?? 11);
        routes.set(line.id, [[{ x, y }, { x, y: entry.y }, ...first], ...rest]);
        continue;
      }
    }
    const directed = line.kind === "surface-link" ? [...route].reverse().map(section => [...section].reverse()) : route;
    routes.set(line.id, shiftRoute(directed, moved.get(line.source) ?? zero, moved.get(line.target) ?? zero));
  }
  const occupied = nodes.flatMap(node => {
    const box = boxes.get(node.id);
    if (!box) return [];
    return [node.data.card.kind === "package" ? { ...box, height: 34 } : box];
  });
  const labels = new Map<string, Rectangle>();
  for (const line of drawing.lines) {
    const route = routes.get(line.id);
    const label = route && placeEdgeLabel(line.label, route, occupied);
    if (label) {
      occupied.push(label);
      labels.set(line.id, label);
    }
  }
  return { nodes, boxes, routes, labels };
}

function moveKeepsClear(id: string, geometry: ReturnType<typeof drawingGeometry>, lines: readonly UmlLine[]) {
  const { nodes, boxes, routes } = geometry;
  const card = boxes.get(id);
  if (!card) return false;
  const parentId = nodes.find(node => node.id === id)?.parentId;
  const frame = parentId ? boxes.get(parentId) : undefined;
  if (frame && (card.x < frame.x + 8 || card.y < frame.y + 42 ||
    card.x + card.width > frame.x + frame.width - 8 || card.y + card.height > frame.y + frame.height - 8)) return false;
  for (const [otherId, other] of boxes) {
    if (otherId !== id && otherId !== parentId && rectanglesOverlap(card, other, 4)) return false;
  }
  for (const line of lines) {
    const route = routes.get(line.id);
    if (!route) continue;
    if (line.source === id || line.target === id) {
      for (const node of nodes) {
        const box = boxes.get(node.id);
        if (box && node.data.card.kind !== "package" && routeHitsCard(route, box)) return false;
      }
      for (const other of lines) {
        if (other === line || other.source !== line.source || other.target !== line.target) continue;
        const second = routes.get(other.id);
        if (second && routesShareSegment(route, second)) return false;
      }
    } else if (routeHitsCard(route, card)) return false;
  }
  return true;
}

// What a caller decides about a board: the title, which card holds the selection and the actions.
interface BoardBehavior {
  title: string;
  actions: BoardActions;
  isSelected(card: UmlCard): boolean;
  /** A selected dependency line shows only while no card or interface holds the selection. */
  lineMayShow: boolean;
  clear(): void;
  legend: boolean;
  /** Notes drawn inside the board, for example the proposal banner. */
  notes?: ReactNode;
}

type PlacedProps = {
  drawing: UmlDrawing; layout: Layout; named: boolean; behavior: BoardBehavior;
  /** Where a person moved cards on this page. The caller owns them. */
  positions: ReadonlyMap<string, XYPosition>;
  onMove(card: string, point: XYPosition): void;
};

export function PlacedBoard({ drawing, layout, named, behavior, positions, onMove }: PlacedProps) {
  const { title, isSelected, lineMayShow, clear, legend, notes } = behavior;
  const [selectedLine, setSelectedLine] = useState<string | null>(null);
  const marker = useId();
  const geometry = useMemo(() => drawingGeometry(drawing, layout, positions, named),
    [drawing, layout, positions, named]);
  const { nodes, routes, labels } = geometry;
  const actions: BoardActions = {
    ...behavior.actions,
    onSelect(id) {
      setSelectedLine(null);
      behavior.actions.onSelect?.(id);
    },
  };
  function selectLine(line: UmlLine) {
    if (!line.dependency) return;
    setSelectedLine(line.id);
    actions.onSelectDependency?.(line.dependency);
  }
  function updatePositions(changes: NodeChange<BoardNode>[]) {
    for (const change of changes) {
      if (change.type !== "position" || !change.position) continue;
      const next = new Map(positions).set(change.id, change.position);
      const moved = drawingGeometry(drawing, layout, next, named);
      if (moved.labels.size < labels.size || !moveKeepsClear(change.id, moved, drawing.lines)) continue;
      onMove(change.id, change.position);
    }
  }
  // A new node object makes React Flow drop its edges until it measures the nodes again.
  const flags = nodes.map(node => isSelected(node.data.card));
  const flagKey = flags.join();
  const shownNodes = useMemo(() => nodes.map((node, index) => ({ ...node, selected: flags[index] })),
    [nodes, flagKey]); // `flagKey` stands for `flags`.
  const edges = drawing.lines.flatMap((line): BoardEdge[] => {
    const { id, source, target } = line;
    const route = routes.get(id);
    const from = drawing.cards.get(source);
    const to = drawing.cards.get(target);
    if (!route || !from || !to) return [];
    return [{
      id, source, target, type: "umlLine", selectable: false, focusable: Boolean(line.dependency),
      selected: lineMayShow && selectedLine === id, zIndex: 2,
      ariaRole: line.dependency ? "button" : "img",
      ariaLabel: relationDescription(line, cardName(from), cardName(to)),
      domAttributes: { onKeyDown: event => {
        if (event.key !== "Enter" || !line.dependency) return;
        event.preventDefault();
        selectLine(line);
      } },
      data: { line, route, marker, labelBox: labels.get(id) },
    }];
  });
  function clearSelection() {
    clear();
    actions.onSelect?.(null);
  }
  return <>
    {title ? <div className="ak-uml-bar"><span className="ak-uml-title">{title}</span></div> : null}
    <div className="ak-uml-stage" onKeyDown={event => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      clearSelection();
    }}>
      <Markers id={marker} />
      <CardActions.Provider value={actions}>
        <ReactFlow nodes={shownNodes} edges={edges} nodeTypes={boardNodeTypes} edgeTypes={boardEdgeTypes}
          proOptions={{ hideAttribution: true }}
          onNodesChange={updatePositions} nodesConnectable={false} nodesFocusable={false} deleteKeyCode={null}
          zIndexMode="manual" fitView fitViewOptions={fitOptions} minZoom={0.06} maxZoom={2.5} zoomOnDoubleClick={false}
          onNodeClick={(_, node) => {
            const { card } = node.data;
            if (card.kind === "component" || card.kind === "surface") actions.onSelect?.(card.item.id);
          }}
          onNodeDoubleClick={(_, { data: { card } }) => {
            if (card.kind === "component" && card.item.has_children) actions.onOpenComponent?.(card.item);
          }}
          onEdgeClick={(_, edge) => { if (edge.data) selectLine(edge.data.line); }}
          onPaneClick={clearSelection}>
          <Background gap={19} color="#30343b" />
          <Controls showInteractive={false} fitViewOptions={fitOptions} />
          {legend && <Panel position="bottom-right"><Legend /></Panel>}
          {notes}
        </ReactFlow>
      </CardActions.Provider>
    </div>
  </>;
}

function boardTitle({ view, owner, provider, interfaces }: DesignBoardProps["scope"]) {
  const name = owner.display_name ?? owner.name;
  const first = interfaceItems(interfaces)[0];
  switch (view) {
    case "system": return `${owner.id === "system" ? "System" : name} · UML component diagram`;
    case "components": return `${name} · UML component diagram`;
    case "internal": return `${name} · UML package diagram`;
    case "interface": return `${first?.name ?? provider?.display_name ?? provider?.name ?? name} · UML interface detail`;
  }
}

function designBehavior(props: DesignBoardProps, named: boolean): BoardBehavior {
  const { scope, selectedId, selectedInterfaceId, onSelect, onSelectInterface, onOpenComponent, onSelectDependency } = props;
  const items = interfaceItems(scope.interfaces);
  const proposals = named ? items.filter(definition => definition.proposal) : [];
  return {
    title: boardTitle(scope),
    actions: { onSelect, onSelectInterface, onOpenComponent, onSelectDependency },
    isSelected(card) {
      switch (card.kind) {
        case "classifier":
        case "joint": return card.definition.id === selectedInterfaceId;
        case "component":
        case "surface": return card.item.id === selectedId && selectedInterfaceId == null &&
          (named || scope.view !== "interface" || selectedId !== scope.provider?.id || card.kind === "surface");
        default: return false;
      }
    },
    lineMayShow: selectedId === null && selectedInterfaceId == null,
    clear() { if (selectedInterfaceId != null) onSelectInterface?.(null); },
    legend: !named,
    notes: proposals.length > 0 ? <Panel position="bottom-center" className="ak-uml-proposal">
      {items.length > 1 && `${proposals.map(definition => definition.name).join(", ")}: `}
      Planned interface (declared in the contract, not yet in code). Signature text as declared; it is not verified against the code.
    </Panel> : undefined,
  };
}

function groupHolds(holds: readonly DeclaredHold[]) {
  const groups = new Map<string, DeclaredHold[]>();
  for (const hold of holds) {
    const list = groups.get(hold.capability) ?? [];
    list.push(hold);
    groups.set(hold.capability, list);
  }
  return [...groups.entries()];
}

function HoldsDetails({ holds }: { holds: readonly DeclaredHold[] }) {
  const groups = useMemo(() => groupHolds(holds), [holds]);
  if (holds.length === 0) return null;
  return <details className="ak-uml-count ak-uml-holds" data-holds={holds.length}>
    <summary>{holds.length} declared {holds.length === 1 ? "item is" : "items are"} not yet checked by this version</summary>
    <div className="ak-uml-holds-panel">
      <p className="ak-uml-holds-intro">
        Published declarations read from the contract that this build cannot verify yet. Grouped by capability.
      </p>
      {groups.map(([capability, entries]) => <section key={capability} className="ak-uml-holds-group">
        <h4><strong>{capability}</strong> <span>({entries.length} {entries.length === 1 ? "item" : "items"} · held until {capability})</span></h4>
        <ul>{entries.map(hold => <li key={[hold.capability, hold.component, hold.item, hold.field].join("|")}>
          <code>{hold.component}</code> · <code>{hold.item}</code> <span className="ak-uml-hold-field">({hold.field})</span>
          <span className="ak-uml-hold-reason"> — held until {hold.capability}</span>
        </li>)}</ul>
      </section>)}
    </div>
  </details>;
}

export function UmlBoard(props: DesignBoardProps) {
  const { view, owner, members, context, dependencies, provider, interfaces } = props.scope;
  const items = interfaceItems(interfaces);
  const named = view === "interface" && items.length > 0;
  const drawing = useMemo(() => named
    ? buildInterfaceLayout({ owner, members, context, provider, interfaces: items })
    : buildUmlLayout({ view, owner, members, context, dependencies, provider }),
  [named, view, owner, members, context, dependencies, provider, interfaces]);
  const empty = drawing.cards.size === 0;
  const layout = usePlacement(empty ? null : drawing.graph);
  const storageKey = `${owner.id}:${view}`;
  const noRoute = layout ? drawing.lines.filter(line => !layout.routes.has(line.id)).length : 0;
  const title = boardTitle(props.scope);
  const notice = view === "interface" ? interfaceNotice(interfaces) : null;
  const showBar = Boolean(layout) || notice !== null || props.scope.holds.length > 0 || drawing.dropped > 0 || noRoute > 0;
  return <section className="ak-uml-board" aria-label={title}>
    {showBar && <div className="ak-uml-bar">
      {layout && !empty && <span className="ak-uml-title">{title}</span>}
      <HoldsDetails holds={props.scope.holds} />
      {notice !== null &&
        <p className="ak-uml-count" role="status" data-interface-state={interfaces.state}>{notice}</p>}
      {drawing.dropped > 0 && <p className="ak-uml-count" role="status">
        {named
          ? `${drawing.dropped} interface ${drawing.dropped === 1 ? "participant has" : "participants have"} no component card.`
          : `${drawing.dropped} ${drawing.dropped === 1 ? "dependency has" : "dependencies have"} an endpoint outside this diagram.`}
      </p>}
      {noRoute > 0 && <p className="ak-uml-count" role="status">
        ELK did not route {noRoute} {noRoute === 1 ? "line" : "lines"}.
      </p>}
    </div>}
    {empty ? <p role="status">No components in this diagram.</p>
      : layout === undefined ? <p role="status">Arranging the diagram…</p>
      : layout ? <PlacedBoard key={storageKey} drawing={drawing} layout={layout} named={named}
        behavior={{ ...designBehavior(props, named), title: "" }}
        positions={props.positions.get(storageKey) ?? noPositions}
        onMove={(card, point) => props.onMove(storageKey, card, point)} />
      : <p role="alert">The diagram layout failed.</p>}
  </section>;
}
