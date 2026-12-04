import { canvas, cards, details, get, showError, viewport } from "./studio-dom.js";
import { state } from "./studio-state.js";
import { api } from "./studio-api.js";
import type { MapEdge, MapResponse, StudioEdge, StudioItem } from "./studio-model.js";

type LayoutMode = "groups" | "down" | "right";
type Point = { x: number; y: number };
type Size = { width: number; height: number };
type Bounds = { left: number; right: number; top: number; bottom: number };
type RoutedEdge = MapEdge & { target: string };
type LayoutNode = Size & { id: string; children?: LayoutNode[]; layoutOptions?: Record<string, string> };
type LayoutGraph = {
  id: string;
  children: LayoutNode[];
  edges: { id: string; sources: string[]; targets: string[]; labels: (Size & { id: string; text: string })[] }[];
  layoutOptions: Record<string, string>;
};
type ExpectedLayout = { nodeIds: string[]; frameIds: string[]; edgeIds: string[]; labelIds: string[] };
type Route = { d: string };
interface DecodedLayout {
  positions: Record<string, Point>;
  frames: Record<string, Bounds>;
  routes: Map<string, Route>;
}
interface RoutingGeometry {
  positions: Record<string, Point>;
  nodeSizes: Record<string, Size>;
  edges: { id: string; source: string; target: string; relationshipKind: string }[];
  frames: Record<string, Bounds & { header: number }>;
  cardWidth: number;
  gap: number;
  laneGap: number;
  rowGap: number;
}
declare global {
  var ArchkeelReportPlacement: {
    layout(graph: LayoutGraph): Promise<Size>;
    decodeLayout(model: Size, expected: ExpectedLayout): DecodedLayout;
    scopeLayoutOptions(ranked: boolean, edgeCount: number, itemCount: number, mode: LayoutMode): Record<string, string>;
    buildScopeGraph(
      nodes: { id: string; width: number; height: number; layerRank?: number }[],
      edges: { id: string; source: string; target: string; label: string }[],
      ranked: boolean, mode: LayoutMode, rootId: string,
    ): { graph: LayoutGraph; expected: ExpectedLayout };
  };
  var ArchkeelReportLayout: {
    routeUmlRelationships(geometry: RoutingGeometry): (Route & { edgeId: string })[];
  };
}
export type MapLayout = Size & DecodedLayout & {
  graphNodes: LayoutNode[]; edges: RoutedEdge[]; heights: ReadonlyMap<string, number>;
  fitHeight: number;
  margin?: Bounds;
};
export interface MapScene {
  plane: HTMLElement;
  svg: SVGSVGElement;
  layout: MapLayout;
  shown: Set<string>;
}

let mapLayout: LayoutMode = "groups";
export const mapCardWidth = 224;

function mapGraph(response: MapResponse, heights: ReadonlyMap<string, number>, mode: LayoutMode, edgeName: (edge: StudioEdge) => string) {
  const { parent, groups, edges } = response;
  const items = response.items;
  const included = new Set([...items, ...groups].map((node) => node.id));
  const drawn = edges.filter((edge): edge is RoutedEdge => edge.drawn && edge.target !== null);
  const graphEdges = drawn.filter((edge) => edge.scope_class === "internal");
  const ranked = new Set(items.flatMap((item) => item.layer_rank === undefined ? [] : [item.layer_rank])).size > 1;
  if (!groups.length) {
    const built = globalThis.ArchkeelReportPlacement.buildScopeGraph(
      items.map((item) => ({ id: item.id, width: mapCardWidth, height: heights.get(item.id) ?? 0,
        layerRank: item.layer_rank })),
      graphEdges.map((edge) => ({ id: edge.id, source: edge.source, target: edge.target, label: edgeName(edge) })),
      ranked, mode, "map-root",
    );
    return { ...built, edges: drawn, shared: true };
  }
  const compact = !ranked && !graphEdges.length;
  const graphRoot = "map-root";
  const children = new Map<string, LayoutNode[]>();
  const options = globalThis.ArchkeelReportPlacement.scopeLayoutOptions(ranked, graphEdges.length, items.length, mode);
  const nodeId = (id: string) => "node:" + id;
  const groupChildren = (id: string) => {
    const existing = children.get(id);
    if (existing) return existing;
    const nodes: LayoutNode[] = [];
    children.set(id, nodes);
    return nodes;
  };
  const append = (owner: StudioItem["parent"], node: LayoutNode) => {
    const id = owner && owner !== parent && included.has(owner) ? nodeId(owner) : graphRoot;
    groupChildren(id).push(node);
  };
  for (const group of groups) {
    const id = nodeId(group.id);
    const header = heights.get(group.id) ?? 35;
    append(group.parent, {
      id, children: groupChildren(id), width: mapCardWidth, height: 64,
      layoutOptions: {
        ...(compact ? { "elk.algorithm": "rectpacking" } : {}),
        "elk.padding": `[top=${header + 17},left=22,bottom=22,right=22]`, "elk.aspectRatio": "0.8",
        "elk.rectpacking.widthApproximation.targetWidth": "400",
      },
    });
  }
  for (const item of [...items].sort((a, b) => (a.layer_rank ?? Infinity) - (b.layer_rank ?? Infinity) || a.id.localeCompare(b.id))) {
    append(item.parent, {
      id: nodeId(item.id), width: mapCardWidth,
      height: heights.get(item.id) ?? 0,
      layoutOptions: ranked && item.layer_rank !== undefined
        ? { "elk.partitioning.partition": String(item.layer_rank) } : undefined,
    });
  }
  // A stable subset guides dense placement. Every measured edge remains available for focus.
  const represented = (compact ? [] : placementEdges(graphEdges, ranked ? 12 : 24)).map((edge) => {
    const text = edgeName(edge);
    return { id: edge.id, sources: [nodeId(edge.source)], targets: [nodeId(edge.target)],
      labels: graphEdges.length > 8 ? [] : [{ id: "label:" + edge.id, text, width: Math.min(225, text.length * 7 + 16), height: 26 }] };
  });
  return {
    graph: { id: graphRoot, children: children.get(graphRoot) ?? [], edges: represented, layoutOptions: options },
    expected: {
      nodeIds: items.map((item) => nodeId(item.id)), frameIds: groups.map((group) => nodeId(group.id)),
      edgeIds: represented.map(({id}) => id), labelIds: represented.flatMap((edge) => edge.labels?.map(({id}) => id) ?? []),
    },
    edges: drawn, shared: false,
  };
}

function placementEdges(edges: RoutedEdge[], limit: number) {
  if (edges.length <= limit) return edges;
  const degree = new Map<string, number>();
  return [...edges].sort((a, b) => Number(b.origin === "declared") - Number(a.origin === "declared")
      || (b.count ?? 1) - (a.count ?? 1) || a.id.localeCompare(b.id))
    .filter((edge) => {
      const count = degree.get(edge.source) ?? 0;
      if (count === 2) return false;
      degree.set(edge.source, count + 1);
      return true;
    }).slice(0, limit);
}

export async function layoutMap(
  response: MapResponse, heights: ReadonlyMap<string, number>,
  edgeName: (edge: StudioEdge) => string, mode = mapLayout,
): Promise<MapLayout> {
  const { graph, expected, edges, shared } = mapGraph(response, heights, mode, edgeName);
  const placement = globalThis.ArchkeelReportPlacement;
  const model = await placement.layout(graph);
  const graphNodes: LayoutNode[] = [];
  const walk = (item: LayoutNode) => {
    graphNodes.push(item);
    item.children?.forEach(walk);
  };
  graph.children.forEach(walk);
  const decoded = placement.decodeLayout(model, expected);
  if (shared) decoded.routes = new Map([...decoded.routes].map(([id, route]) => [id.slice(5), route]));
  const width = Math.max(model.width, mapCardWidth + 48);
  const fitHeight = model.height;
  if (!response.stubs.length) return { ...decoded, width, height: fitHeight, fitHeight, graphNodes, edges, heights };

  const left = width + 50;
  let y = 52;
  for (const stub of response.stubs) {
    const id = "node:" + stub.id;
    const height = heights.get(stub.id) ?? 0;
    graphNodes.push({ id, height, width: mapCardWidth });
    decoded.positions[id] = { x: left + 14, y };
    y += height + 12;
  }
  const right = left + mapCardWidth + 28;
  const bottom = Math.max(fitHeight, y);
  return { ...decoded, width: right + 24, height: bottom + 12, fitHeight, graphNodes, edges, heights,
    margin: { left, right, top: 24, bottom } };
}

export function mapRoutes(layout: MapLayout, edges: RoutedEdge[]) {
  if (edges.every((edge) => layout.routes.has(edge.id))) return layout.routes;
  const withoutPrefix = (id: string) => id.slice(5);
  const active = new Set(edges.flatMap((edge) => [edge.source, edge.target]));
  const available = (id: string) => !layout.margin || layout.positions[id].x < layout.margin.left || active.has(withoutPrefix(id));
  const positions = Object.fromEntries(Object.entries(layout.positions).filter(([id]) => available(id))
    .map(([id, at]) => [withoutPrefix(id), at]));
  const frames = Object.fromEntries(Object.entries(layout.frames).map(([id, bounds]) => {
    const key = withoutPrefix(id);
    return [key, { ...bounds, header: layout.heights.get(key) ?? 35 }];
  }));
  for (const [id, frame] of Object.entries(frames)) positions[id] = { x: frame.left, y: frame.top };
  const nodeSizes = Object.fromEntries(layout.graphNodes.filter((node) => !node.children && available(node.id)).map(({ id, width, height }) =>
    [withoutPrefix(id), { width, height }]));
  const result = globalThis.ArchkeelReportLayout.routeUmlRelationships({
    positions, nodeSizes, edges: edges.filter((edge) => !layout.routes.has(edge.id))
      .map((edge) => ({ ...edge, relationshipKind: edge.kind === "call" ? "calls" : edge.kind })),
    frames, cardWidth: mapCardWidth, gap: 24, laneGap: 18, rowGap: 34,
  });
  for (const route of result) layout.routes.set(route.edgeId, route);
  return layout.routes;
}

export function showMapLayoutControls(show: boolean) {
  const controls = get("map-layouts");
  controls.hidden = !show;
  for (const button of controls.querySelectorAll("button")) {
    button.setAttribute("aria-pressed", String(button.dataset.mapLayout === mapLayout));
  }
}

export function bindMapLayouts(switchLayout: (mode: LayoutMode, previousMode: LayoutMode, commit: () => void) => Promise<void>) {
  get("map-layouts").addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;
    const mode = event.target.closest("button")?.dataset.mapLayout;
    if (mode === "groups" || mode === "right" || mode === "down") {
      switchLayout(mode, mapLayout, () => { mapLayout = mode; showMapLayoutControls(true); }).catch(showError);
    }
  });
}

export function panMapTo(card: HTMLElement | null | undefined) {
  if (!card) return;
  const box = card.getBoundingClientRect();
  const stage = viewport.getBoundingClientRect();
  viewport.scrollBy(box.x - stage.x - (stage.width - box.width) / 2,
    box.y - stage.y - (stage.height - box.height) / 2);
}
export function placeMapLabel(path: SVGPathElement, label: HTMLButtonElement, obstacles: Bounds[]) {
  const halfWidth = label.offsetWidth / 2;
  const halfHeight = label.offsetHeight / 2;
  const width = path.ownerSVGElement?.width.baseVal.value ?? 0;
  const height = path.ownerSVGElement?.height.baseVal.value ?? 0;
  const length = path.getTotalLength();
  const candidates = [0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8].map((fraction) => {
    const { x, y } = path.getPointAtLength(length * fraction);
    const box = { left: x - halfWidth, top: y - halfHeight,
      right: x + halfWidth, bottom: y + halfHeight };
    const clipped = box.left < 0 || box.top < 0 || box.right > width || box.bottom > height;
    const overlaps = clipped ? Infinity : obstacles.filter((other) => box.left < other.right &&
      box.right > other.left && box.top < other.bottom && box.bottom > other.top).length;
    return { x, y, box, overlaps };
  });
  const at = candidates.reduce((best, next) => next.overlaps < best.overlaps ? next : best);
  if (at.overlaps) {
    label.remove();
    return;
  }
  obstacles.push(at.box);
  mapPosition(label, at.x, at.y);
}

export function mapPosition(node: HTMLElement, x: number, y: number, width?: number, height?: number) {
  node.style.left = x + "px";
  node.style.top = y + "px";
  if (width) node.style.width = width + "px";
  if (height) node.style.height = height + "px";
}

export function zoomMap(delta: number, whole = false) {
  const plane = cards.querySelector<HTMLElement>(".map-plane");
  if (!plane) return false;
  const inset = 2 * parseFloat(getComputedStyle(canvas).paddingInlineEnd);
  const canvasFit = (viewport.clientWidth - inset - 12) / plane.offsetWidth;
  const fitHeight = Number(plane.dataset.fitHeight);
  const scale = delta
    ? Math.max(.12, Math.min(2.4, (parseFloat(plane.style.zoom) || 1) * (delta > 0 ? 1.2 : 1 / 1.2)))
    : Math.max(whole || !details.hidden ? .12 : .58, Math.min(1.24, canvasFit, (viewport.clientHeight - 58) / fitHeight));
  plane.style.zoom = String(scale);
  get("zoom-level").textContent = Math.round(scale * 100) + "%";
  get("zoom-in").disabled = scale >= 2.4;
  get("zoom-out").disabled = scale <= .12;
  if (!delta) viewport.scrollTo(0, 0);
  return true;
}

export async function loadMapScope(current: StudioItem, active: () => boolean): Promise<MapResponse | null> {
  const view = current.id === "system" ? "components" : "hierarchy";
  let scope: MapResponse | undefined;
  let cursor: string | null = null;
  const cursors = new Set<string>();
  do {
    const page: MapResponse = await api<MapResponse>("map", { parent: current.id, view, cursor, limit: 200 });
    if (!active()) return null;
    if (!page.snapshot || page.parent !== current.id || page.view !== view
        || page.scope_complete !== (page.next_cursor === null)
        || (scope && (page.snapshot !== scope.snapshot || page.total !== scope.total
          || page.group_total !== scope.group_total || page.stub_total !== scope.stub_total
          || page.edge_total !== scope.edge_total))) {
      throw new Error("The map pages do not describe the same snapshot and scope.");
    }
    if (!scope) scope = page;
    else {
      scope.items.push(...page.items);
      scope.groups.push(...page.groups);
      scope.stubs.push(...page.stubs);
      scope.edges.push(...page.edges);
    }
    cursor = page.next_cursor;
    if (cursor && cursors.has(cursor)) throw new Error("The map repeats a page.");
    if (cursor) cursors.add(cursor);
  } while (cursor);
  if (scope.items.length !== scope.total || scope.groups.length !== scope.group_total
      || scope.stubs.length !== scope.stub_total || scope.edges.length !== scope.edge_total) {
    throw new Error("The map is missing records.");
  }
  const nodes = [...scope.items, ...scope.groups, ...scope.stubs];
  if (new Set(nodes.map((node) => node.id)).size !== nodes.length
      || new Set(scope.edges.map((edge) => edge.id)).size !== scope.edges.length) {
    throw new Error("The map repeats a record.");
  }
  scope.next_cursor = null;
  scope.scope_complete = true;
  return scope;
}


const wideMap = matchMedia("(min-width: 1100px)");
let treeOpen: boolean | null = null;
let mapInspectorOpen = false;

export function structure(open: boolean) {
  get("structure-pane").hidden = !open;
  get("structure-toggle").setAttribute("aria-pressed", String(open));
}

export function showMapPanes(active: boolean) {
  if (!active) {
    if (get("map").getAttribute("aria-pressed") === "true") mapInspectorOpen = !details.hidden;
    structure(false);
    inspector(true);
  } else {
    structure(treeOpen ?? wideMap.matches);
    if (get("story").getAttribute("aria-pressed") === "true") inspector(mapInspectorOpen);
  }
}

export function bindMapPanes() {
  structure(wideMap.matches);
  inspector(false);
  wideMap.addEventListener("change", () => {
    if (treeOpen === null && !state.search && get("map").getAttribute("aria-pressed") === "true") {
      structure(wideMap.matches);
      zoomMap(0);
    }
  });
  get("structure-toggle").addEventListener("click", () => {
    treeOpen = get("structure-pane").hidden;
    structure(treeOpen);
    zoomMap(0);
  });
  get("inspector-toggle").addEventListener("click", () => {
    inspector(details.hidden);
    if (!details.hidden) details.focus({ preventScroll: true });
  });
  new ResizeObserver(() => zoomMap(0)).observe(viewport);
}

export function inspector(open: boolean) {
  if (details.hidden === !open) return;
  details.hidden = !open;
  get("inspector-toggle").setAttribute("aria-pressed", String(open));
}
