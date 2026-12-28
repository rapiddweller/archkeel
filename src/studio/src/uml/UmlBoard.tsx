import { Background, Controls, getViewportForBounds, Panel, ReactFlow, useNodesInitialized, useReactFlow, useStore, type NodeChange, type XYPosition } from "@xyflow/react";
import { useEffect, useId, useMemo, useRef, useState, type ReactNode } from "react";
import "./uml.css";
import { isDenseRelationCount, type Placement, type Route } from "./placement.js";
import { usePlacement } from "./use-placement.js";
import {
  interfaceItems, interfaceNotice, type BoardViewport, type DeclaredHold, type DesignBoardProps,
} from "../design-model/contracts.js";
import { CardActions, type BoardActions } from "./board-actions.js";
import { boardEdgeTypes, boardNodeTypes, Legend, Markers, type BoardEdge, type BoardNode } from "./uml-elements.js";
import { placeEdgeLabel, shiftRoute, type Rectangle } from "./uml-geometry.js";
import { buildInterfaceLayout, buildUmlLayout, cardName, connectionsOf, ownerCoordinates, type UmlCard, type UmlDrawing, type UmlLine } from "./uml-layout.js";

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

function drawingGeometry(drawing: UmlDrawing, layout: Placement, positions: ReadonlyMap<string, XYPosition>, named: boolean, labelFor?: string | null) {
  const moved = new Map<string, XYPosition>();
  const boxes = new Map<string, Rectangle>();
  const offsets = new Map<string, XYPosition>();
  const ownerOffsets = new Map<string, XYPosition>();
  const nodes: BoardNode[] = [];
  for (const { id, position: start, parentId, width, height, ownerOffset } of ownerCoordinates(layout.nodes, drawing.cards, positions)) {
    const card = drawing.cards.get(id);
    const saved = positions.get(id);
    if (ownerOffset) ownerOffsets.set(id, ownerOffset);
    const position = saved && ownerOffset ? { x: saved.x - ownerOffset.x, y: saved.y - ownerOffset.y } : saved ?? start;
    const frame = parentId ? offsets.get(parentId) ?? zero : zero;
    const placed = { x: position.x + frame.x, y: position.y + frame.y };
    offsets.set(id, placed);
    if (!card) continue;
    moved.set(id, { x: position.x - start.x, y: position.y - start.y });
    boxes.set(id, { ...placed, width, height });
    const background = card.kind === "package" || card.kind === "interface-row" || card.kind === "layer";
    const hasParentCard = Boolean(parentId && drawing.cards.has(parentId));
    nodes.push({
      id, position: parentId && !drawing.cards.has(parentId) ? placed : position,
      parentId: hasParentCard ? parentId : undefined,
      extent: hasParentCard ? "parent" : undefined,
      // ELK sizes the fixed cards. Keep React Flow's controlled nodes initialized on layout updates.
      width, height, measured: { width, height }, type: "umlCard", data: { card },
      draggable: !named && !background, selectable: false,
      zIndex: card.kind === "layer" ? 1 : background ? 0 : 4,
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
    return [node.data.card.kind === "package" || node.data.card.kind === "layer" ? { ...box, height: 34 } : box];
  });
  const labels = new Map<string, Rectangle>();
  for (const line of drawing.lines) {
    if (labelFor !== undefined && labelFor !== line.id) continue;
    const route = routes.get(line.id);
    const label = route && placeEdgeLabel(line.label, route, occupied);
    if (label) {
      occupied.push(label);
      labels.set(line.id, label);
    }
  }
  return { nodes, boxes, routes, labels, ownerOffsets };
}

function ViewportSync({
  viewport, viewportRestoreKey = 0, onViewportChange, fitTrigger, fitNode,
}: {
  viewport?: BoardViewport | null;
  viewportRestoreKey?: number;
  onViewportChange?: (viewport: BoardViewport) => void;
  fitTrigger: number;
  fitNode?: string;
}) {
  const initialized = useNodesInitialized();
  const { fitView, setViewport, getViewport, getNode, getNodesBounds } = useReactFlow();
  const width = useStore(state => state.width);
  const height = useStore(state => state.height);
  const didInitRef = useRef(false);
  const lastFitRef = useRef(fitTrigger);

  useEffect(() => {
    if (!initialized || !viewport || viewportRestoreKey === 0) return;
    void setViewport(viewport);
  }, [initialized, setViewport, viewport, viewportRestoreKey]);

  useEffect(() => {
    if (!initialized || didInitRef.current || width === 0 || height === 0) return;
    didInitRef.current = true;
    if (viewport) {
      void setViewport(viewport);
      return;
    }
    void fitView(fitOptions).then(() => {
      onViewportChange?.(getViewport());
    });
  }, [initialized, width, height, viewport, fitView, setViewport, getViewport, onViewportChange]);

  useEffect(() => {
    if (!initialized || fitTrigger === lastFitRef.current) return;
    lastFitRef.current = fitTrigger;
    const node = fitNode && getNode(fitNode);
    if (node) {
      const bounds = getNodesBounds([node]);
      // On a phone, start at the header and let the person pan through a tall layer.
      const { x, y, zoom } = getViewportForBounds(bounds, width, height, 0.85, fitOptions.maxZoom, fitOptions.padding);
      const viewport = {
        x: bounds.width * zoom > width - 24 ? 12 - bounds.x * zoom : x,
        y: bounds.height * zoom > height - 24 ? 12 - bounds.y * zoom : y,
        zoom,
      };
      void setViewport(viewport, { duration: 150 }).then(() => onViewportChange?.(getViewport()));
      return;
    }
    void fitView({ ...fitOptions, duration: 150 }).then(() => {
      onViewportChange?.(getViewport());
    });
  }, [initialized, fitTrigger, fitNode, fitView, getNode, getNodesBounds, getViewport, setViewport, width, height, onViewportChange]);

  return null;
}

// What a caller decides about a board: the title, which card holds the selection and the actions.
interface BoardBehavior {
  changes?: DesignBoardProps["changes"];
  title: string;
  actions: BoardActions;
  isSelected(card: UmlCard): boolean;
  lineMayShow: boolean;
  clear(): void;
  legend: boolean;
  notes?: ReactNode;
}

type PlacedProps = {
  drawing: UmlDrawing; layout: Placement; named: boolean; behavior: BoardBehavior;
  /** Where a person moved cards on this page. The caller owns them. */
  positions: ReadonlyMap<string, XYPosition>;
  onMove(card: string, point: XYPosition): void;
  panMode?: boolean;
  viewport?: BoardViewport | null;
  viewportRestoreKey?: number;
  onViewportChange?(viewport: BoardViewport): void;
  fitTrigger?: number;
  fitNode?: string;
  selectedLabelOnly?: boolean;
};

export function PlacedBoard({
  drawing, layout, named, behavior, positions, onMove, panMode = false, viewport, viewportRestoreKey = 0,
  onViewportChange, fitTrigger = 0, fitNode, selectedLabelOnly,
}: PlacedProps) {
  const { title, isSelected, lineMayShow, clear, legend, notes } = behavior;
  const dense = isDenseRelationCount(drawing.lines.length);
  const [selectedLine, setSelectedLine] = useState<string | null>(null);
  const [dragPositions, setDragPositions] = useState<ReadonlyMap<string, XYPosition> | null>(null);
  const activePositions = dragPositions ?? positions;
  const marker = useId();
  const labelFor = selectedLabelOnly ? selectedLine : undefined;
  const geometry = useMemo(() => drawingGeometry(drawing, layout, activePositions, named, labelFor),
    [drawing, layout, activePositions, named, labelFor]);
  const { nodes, routes, labels } = geometry;
  function ownerPosition(id: string, position: XYPosition) {
    const offset = geometry.ownerOffsets.get(id);
    return offset ? { x: position.x + offset.x, y: position.y + offset.y } : position;
  }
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
    if (named) return;
    let nextDrag: Map<string, XYPosition> | null = null;
    for (const change of changes) {
      if (change.type !== "position" || !change.position) continue;
      if (change.dragging) {
        if (!nextDrag) nextDrag = new Map(activePositions);
        nextDrag.set(change.id, ownerPosition(change.id, change.position));
      } else {
        setDragPositions(null);
      }
    }
    if (nextDrag) setDragPositions(nextDrag);
  }
  // A new node object makes React Flow drop its edges until it measures the nodes again.
  const flags = nodes.map(node => isSelected(node.data.card));
  const flagKey = flags.join();
  const shownNodes = useMemo(() => nodes.map((node, index) => {
    const card = node.data.card;
    const mark = "item" in card && behavior.changes?.cards.get(card.item.id);
    return { ...node, selected: flags[index], className: mark ? `ak-change-${mark}` : undefined };
  }), [nodes, flagKey, behavior.changes]); // `flagKey` stands for `flags`.
  const edges = drawing.lines.flatMap((line): BoardEdge[] => {
    const { id, source, target } = line;
    const route = routes.get(id);
    const from = drawing.cards.get(source);
    const to = drawing.cards.get(target);
    if (!route || !from || !to) return [];
    const dep = line.dependency;
    const mark = dep && behavior.changes?.links.get(dep.source.id)?.get(dep.target.id);
    return [{
      className: mark ? "ak-link-changed" : undefined,
      id, source, target, type: "umlLine", selectable: false, focusable: Boolean(line.dependency),
      selected: lineMayShow && selectedLine === id, zIndex: lineMayShow && selectedLine === id ? 3 : 2,
      ariaRole: line.dependency ? "button" : "img",
      ariaLabel: relationDescription(line, cardName(from), cardName(to)),
      domAttributes: {
        tabIndex: line.dependency ? 0 : undefined,
        onKeyDown: event => {
          if ((event.key !== "Enter" && event.key !== " " && event.key !== "Space" && event.code !== "Space") || !line.dependency) return;
          event.preventDefault();
          event.stopPropagation();
          selectLine(line);
        },
      },
      data: { line, route, marker, labelBox: labels.get(id) },
    }];
  });
  function clearSelection() { clear(); actions.onSelect?.(null); }
  return <>
    {title ? <div className="ak-uml-bar"><span className="ak-uml-title">{title}</span></div> : null}
    <div className={`ak-uml-stage${panMode ? " ak-uml-pan-mode" : ""}${dense ? " ak-dense-lines" : ""}`} onKeyDown={event => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      clearSelection();
    }}>
      <Markers id={marker} />
      <CardActions.Provider value={actions}>
        <ReactFlow nodes={shownNodes} edges={edges} nodeTypes={boardNodeTypes} edgeTypes={boardEdgeTypes}
          proOptions={{ hideAttribution: true }}
          onNodesChange={updatePositions}
          onNodeDragStop={(_, node) => {
            if (named) return;
            setDragPositions(null);
            onMove(node.id, ownerPosition(node.id, node.position));
          }}
          nodesDraggable={!named && !panMode} panOnDrag={true}
          nodesConnectable={false} nodesFocusable={false} deleteKeyCode={null}
          zIndexMode="manual" minZoom={0.06} maxZoom={2.5} zoomOnDoubleClick={false}
          onMoveEnd={(_, nextViewport) => onViewportChange?.(nextViewport)}
          onNodeClick={(_, node) => {
            const { card } = node.data;
            if (card.kind === "component" || card.kind === "surface") actions.onSelect?.(card.item.id);
          }}
          onNodeDoubleClick={(_, { data: { card } }) => {
            if (card.kind === "component" && card.item.has_children) actions.onOpenComponent?.(card.item);
          }}
          onEdgeClick={(_, edge) => { if (edge.data) selectLine(edge.data.line); }}
          onPaneClick={clearSelection}>
          <ViewportSync viewport={viewport} viewportRestoreKey={viewportRestoreKey}
            onViewportChange={onViewportChange} fitTrigger={fitTrigger} fitNode={fitNode} />
          <Background gap={19} color="#30343b" />
          <Controls showInteractive={false} fitViewOptions={fitOptions} />
          {legend && <Panel position="bottom-right"><Legend dense={dense} /></Panel>}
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
    title: boardTitle(scope), changes: props.changes,
    actions: { onSelect, onSelectInterface, onOpenComponent, onSelectDependency, operationStatus: props.operationStatus },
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

export function UmlBoard(input: DesignBoardProps) {
  // A component selection changes the inspector while the same interface stays on the board.
  const [lastInterface, setLastInterface] = useState<string>();
  const { scope, selectedInterfaceId } = input;
  const choices = scope.view === "interface" ? interfaceItems(scope.interfaces) : [];
  const current = choices.find(item => item.id === (selectedInterfaceId ?? lastInterface)) ?? choices[0];
  useEffect(() => { setLastInterface(current?.id); }, [current?.id]);
  const page = useMemo(() => current && choices.length > 1 && "items" in scope.interfaces
    ? { ...scope, interfaces: { ...scope.interfaces, items: [current] } } : scope, [scope, current, choices.length]);
  const props = { ...input, scope: page };
  const { view, owner, members, context, dependencies, provider, interfaces, contracts } = props.scope;
  const items = interfaceItems(interfaces);
  const named = view === "interface" && items.length > 0;
  const drawing = useMemo(() => named
    ? buildInterfaceLayout({ owner, members, context, provider, interfaces: items })
    : buildUmlLayout({ view, owner, members, context, dependencies, provider, contracts }),
  [named, view, owner, members, context, dependencies, provider, interfaces, contracts]);
  const empty = drawing.cards.size === 0;
  const layout = usePlacement(empty ? null : drawing.graph);
  const storageKey = choices.length > 1 ? current.id : `${owner.id}:${view}`;
  const [fitTrigger, setFitTrigger] = useState(0);
  const [fitNode, setFitNode] = useState<string>();
  const [focus, setFocus] = useState<{ page: string; card: string } | null>(null);
  const [allLabels, setAllLabels] = useState(false);
  function fit(id?: string) {
    setFitNode(id);
    setFitTrigger(value => value + 1);
  }
  // Keep last resolved layout for the same scope/view so live contract refreshes update nodes in place
  // without unmounting React Flow or resetting zoom and pan.
  const stableRef = useRef<{ key: string; drawing: UmlDrawing; layout: Placement } | null>(null);
  if (layout && !empty) stableRef.current = { key: storageKey, drawing, layout };
  const activeBoard = layout ? { drawing, layout }
    : (layout === undefined && !empty && stableRef.current?.key === storageKey)
      ? { drawing: stableRef.current.drawing, layout: stableRef.current.layout }
      : null;

  const activeDrawing = activeBoard?.drawing ?? drawing;
  const focused = useRef<typeof input.focusChange>(undefined);
  useEffect(() => {
    if (!input.focusChange || focused.current === input.focusChange || !layout) return;
    const card = [...drawing.cards.values()].find(c => "item" in c && c.item.id === input.focusChange?.id);
    if (card) { focused.current = input.focusChange; fit(card.id); }
  }, [input.focusChange, drawing, layout]);
  const layers = [...activeDrawing.cards.values()].filter(card => card.kind === "layer");
  const activeLayout = activeBoard?.layout ?? layout;
  const activeFocus = layers.length && focus?.page === storageKey ? activeDrawing.cards.get(focus.card) : undefined;
  const selected = layers.length ? [...activeDrawing.cards.values()].find(card =>
    card.kind === "component" && card.item.id === props.selectedId) : undefined;
  const visible = useMemo(() => activeFocus ? { ...activeDrawing, lines: connectionsOf(activeDrawing.lines, activeFocus.id) }
    : activeDrawing, [activeDrawing, activeFocus]);
  const routed = activeDrawing.lines.filter(line => activeLayout?.routes.has(line.id));
  const focusedCount = selected && connectionsOf(routed, selected.id).length;
  const shown = visible.lines.filter(line => activeLayout?.routes.has(line.id));
  const labels = shown.filter(line => line.label).length;
  const noRoute = activeLayout ? activeDrawing.lines.filter(line => !activeLayout.routes.has(line.id)).length : 0;
  const title = boardTitle(props.scope);
  const notice = view === "interface" ? interfaceNotice(interfaces) : null;
  const hasSavedPositions = (props.positions.get(storageKey)?.size ?? 0) > 0;
  const showBar = Boolean(activeLayout) || notice !== null || props.scope.holds.length > 0 || activeDrawing.dropped > 0 || noRoute > 0;
  return <section className="ak-uml-board" aria-label={title}>
    {showBar && <div className="ak-uml-bar">
      {choices.length > 1 ? <label className="ak-uml-choice">Interface
        <select aria-label="Declared interface" value={current.id} onChange={event => props.onSelectInterface?.(event.currentTarget.value)}>
          {choices.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
        </select>
      </label> : activeLayout && !empty && <span className="ak-uml-title">{title}</span>}
      <HoldsDetails holds={props.scope.holds} />
      {notice !== null &&
        <p className="ak-uml-count" role="status" data-interface-state={interfaces.state}>{notice}</p>}
      {activeDrawing.dropped > 0 && <p className="ak-uml-count" role="status">
        {named
          ? `${activeDrawing.dropped} interface ${activeDrawing.dropped === 1 ? "participant has" : "participants have"} no component card.`
          : `${activeDrawing.dropped} ${activeDrawing.dropped === 1 ? "dependency has" : "dependencies have"} an endpoint outside this diagram.`}
      </p>}
      {noRoute > 0 && <p className="ak-uml-count" role="status">
        ELK did not route {noRoute} {noRoute === 1 ? "line" : "lines"}.
      </p>}
      {activeLayout && !empty ? <div className="ak-uml-actions" role="group" aria-label="Diagram layout controls">
        {activeFocus && <><span role="status">{cardName(activeFocus)} · {shown.length} of {routed.length} connections</span>
          <button type="button" className="ak-uml-action" onClick={() => { setFocus(null); fit(); }}>Show all {routed.length}</button></>}
        {selected && selected.id !== activeFocus?.id && <button type="button" className="ak-uml-action"
          onClick={() => { setFocus({ page: storageKey, card: selected.id }); fit(selected.id); }}>Connections of {cardName(selected)} ({focusedCount})</button>}
        {layers.length > 0 && labels > 0 && <select className="ak-uml-action" aria-label="Dependency labels"
          value={allLabels ? "all" : "selection"} onChange={event => setAllLabels(event.currentTarget.value === "all")}>
          <option value="selection">Labels on selection</option><option value="all">All labels ({labels})</option>
        </select>}
        {layers.length > 0 && <select className="ak-uml-action" aria-label="Focus layer" value=""
          onChange={event => fit(event.currentTarget.value)}>
          <option value="" disabled>Focus layer</option>
          {layers.map(layer => <option key={layer.id} value={layer.id}>{layer.name}</option>)}
        </select>}
        {!named ? <button type="button" id="uml-auto-arrange" className="ak-uml-action"
          title="Recompute deterministic ELK positions and fit diagram"
          onClick={() => {
            props.onAutoArrange?.(storageKey);
            fit();
          }}>Auto arrange</button> : null}
        <button type="button" id="uml-fit-view" className="ak-uml-action"
          title="Fit diagram to viewport"
          onClick={() => fit()}>Fit</button>
        {!named ? <button type="button" id="uml-reset-layout" className="ak-uml-action"
          disabled={!hasSavedPositions}
          title="Clear manually positioned cards and reset viewport"
          onClick={() => {
            props.onResetLayout?.(storageKey);
            fit();
          }}>Reset layout</button> : null}
        {layers.length > 0 && <details className="ak-uml-layer-key"><summary className="ak-uml-action">Legend</summary>
          <Legend dense={isDenseRelationCount(visible.lines.length)} />
        </details>}
      </div> : null}
    </div>}
    {empty ? <p role="status">No components in this diagram.</p>
      : activeLayout === undefined ? <p role="status">Arranging the diagram…</p>
      : activeBoard ? <PlacedBoard key={storageKey} drawing={visible} layout={activeBoard.layout} named={named}
        behavior={{ ...designBehavior(props, named), legend: !named && !layers.length, title: "" }}
        positions={props.positions.get(storageKey) ?? noPositions}
        onMove={(card, point) => props.onMove(storageKey, card, point)}
        panMode={props.panMode}
        viewport={choices.length > 1 ? null : props.viewport}
        viewportRestoreKey={props.viewportRestoreKey}
        onViewportChange={choices.length > 1 ? undefined : props.onViewportChange}
        fitTrigger={fitTrigger} fitNode={fitNode} selectedLabelOnly={layers.length > 0 && !allLabels} />
      : <p role="alert">The diagram layout failed.</p>}
  </section>;
}
