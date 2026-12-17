import type { ElkExtendedEdge, ElkNode } from "elkjs";
import type { DeclaredEntity, Point, StudioItem } from "../model/studio-model.js";
import type { PlacedNode } from "./placement.js";
import { declaredLayer, typePresentation, signatureLine } from "../design-model/contracts.js";
import { memberLabels } from "../model/review-model.js";
import type { DesignDataType, DesignDependency, DesignInterface, DesignScope } from "../design-model/contracts.js";
import {
  UML_CARD_METRICS, classifierSize, dataTypeSize, edgeLabelSize, surfaceSize,
} from "./uml-geometry.js";

type Operation = { identity: string; name: string; consumers: readonly DesignDependency[] };

// The public names that the contract declares for a provider. They are no interface: the contract declares none here.
export function publicSurface({ provider, dependencies }: Pick<DesignScope, "provider" | "dependencies">) {
  if (!provider) return null;
  const consumers = dependencies.filter(dependency => dependency.target.id === provider.id);
  const operations: Operation[] = (provider.public_names ?? []).map(({ identity, display_name }) => ({
    identity,
    name: display_name,
    consumers: consumers.filter(dependency => dependency.through.includes(identity)),
  }));
  return { provider, consumers, operations };
}

type ComponentCard = { item: StudioItem } & (
  | { kind: "component"; context: boolean; interfaceRole?: "provider" | "consumer" }
  | { kind: "package" }
  | { kind: "surface"; operations: readonly Operation[] }
);

export type UmlCard = { id: string } & (ComponentCard
  | { kind: "layer"; name: string }
  | { kind: "classifier"; definition: DesignInterface; operations: readonly string[]; omittedTypeCount: number }
  | { kind: "joint"; definition: DesignInterface; ball: boolean; sockets: readonly Socket[] }
  | { kind: "type"; dataType: DesignDataType }
  | { kind: "interface-row" }
  | { kind: "entity"; entity: DeclaredEntity; members: readonly DeclaredEntity[] }
);

type Socket = { id: string; radius: number; angle: number; x: number; y: number };

export type UmlLine = { id: string; source: string; target: string; label: string } & (
  | { kind: "dependency" | "usage"; dependency: DesignDependency }
  | { kind: "surface-link" | "provided" | "socket" | "type-reference" | "declared-dependency" | "declared-realization";
      dependency?: never }
  | { kind: "classifier-link"; joint: string; dependency?: never }
);

export type UmlDrawing = { cards: Map<string, UmlCard>; lines: UmlLine[]; graph: ElkNode; dropped: number };

export function connectionsOf(lines: readonly UmlLine[], card: string) {
  return lines.filter(line => line.source === card || line.target === card);
}

const cardWidth = UML_CARD_METRICS.componentWidth;
const cardHeight = UML_CARD_METRICS.componentHeight;
const componentId = (id: string) => `component-card:${id}`;
const layerTop = 40;
const layerInset = 18;
const packageTop = 50;
const packageInset = 22;
type OwnerNode = PlacedNode & { ownerOffset?: Point };

// Saved positions use the component owner's coordinates, including positions saved before layers were drawn.
export function ownerCoordinates(nodes: readonly PlacedNode[], cards: ReadonlyMap<string, UmlCard>, saved: ReadonlyMap<string, Point>): readonly OwnerNode[] {
  const frames = new Map(nodes.filter(node => cards.get(node.id)?.kind === "layer").map(node => [node.id, node]));
  if (!frames.size) return nodes;
  const bounds = new Map<string, { left: number; top: number; right: number; bottom: number }>();
  const moved = new Set<string>();
  const flattened = nodes.map(node => {
    const frame = node.parentId && frames.get(node.parentId);
    if (!frame) return node;
    const position = { x: node.position.x + frame.position.x, y: node.position.y + frame.position.y };
    const placed = saved.get(node.id) ?? position;
    if (saved.has(node.id)) moved.add(frame.id);
    const rect = bounds.get(frame.id);
    bounds.set(frame.id, {
      left: Math.min(rect?.left ?? Infinity, placed.x - layerInset),
      top: Math.min(rect?.top ?? Infinity, placed.y - layerTop),
      right: Math.max(rect?.right ?? -Infinity, placed.x + node.width + layerInset),
      bottom: Math.max(rect?.bottom ?? -Infinity, placed.y + node.height + layerInset),
    });
    return { ...node, parentId: frame.parentId, position };
  });
  const adjusted = flattened.map(node => {
    const rect = moved.has(node.id) && bounds.get(node.id);
    return rect ? { ...node, position: { x: rect.left, y: rect.top },
      width: rect.right - rect.left, height: rect.bottom - rect.top } : node;
  });
  // Grow the enclosing package around a boundary move without changing its saved coordinate origin.
  const packages = new Map<string, { x: number; y: number; right: number; bottom: number }>();
  for (const node of adjusted) {
    if (!moved.has(node.id) || !node.parentId || cards.get(node.parentId)?.kind !== "package") continue;
    const box = packages.get(node.parentId);
    packages.set(node.parentId, {
      x: Math.min(box?.x ?? 0, node.position.x - packageInset),
      y: Math.min(box?.y ?? 0, node.position.y - packageTop),
      right: Math.max(box?.right ?? 0, node.position.x + node.width + packageInset),
      bottom: Math.max(box?.bottom ?? 0, node.position.y + node.height + packageInset),
    });
  }
  if (!packages.size) return adjusted;
  return adjusted.map(node => {
    const box = packages.get(node.id);
    if (box) return { ...node, position: { x: node.position.x + box.x, y: node.position.y + box.y },
      width: Math.max(node.width, box.right) - box.x, height: Math.max(node.height, box.bottom) - box.y };
    const parent = node.parentId && packages.get(node.parentId);
    return parent ? { ...node, position: { x: node.position.x - parent.x, y: node.position.y - parent.y },
      ownerOffset: { x: parent.x, y: parent.y } } : node;
  });
}

// Keep canvas edge labels compact so ELK does not stretch dense graphs; full lists stay in Inspector.
// Never count auto-granted type bindings as operations.
export function dependencyLabel(
  through: readonly string[],
  kind: "dependency" | "usage",
  typeBindings: readonly string[] = [],
): string {
  const types = typeBindings.length === 1 ? "1 type" : `${typeBindings.length} types`;
  if (through.length === 0) {
    if (typeBindings.length > 0) return types;
    return kind === "usage" ? "no operation list published" : "";
  }
  const opPart = through.length === 1
    ? (through[0].length <= 18 && !through[0].includes(".") ? through[0] : "1 op")
    : `${through.length} ops`;
  return typeBindings.length > 0 ? `${opPart} · ${types}` : opPart;
}

export function cardName(card: UmlCard) {
  const { kind } = card;
  if (kind === "layer") return card.name;
  if (kind === "joint" || kind === "classifier") return card.definition.name;
  if (kind === "interface-row") return "Interface connection";
  if (kind === "type") return card.dataType.name;
  if (kind === "entity") return card.entity.qualified_name.split(".").at(-1) ?? card.entity.qualified_name;
  const { item } = card;
  const name = item.display_name ?? item.name;
  return kind === "surface" ? `${name} public surface` : name;
}

export function buildUmlLayout(
  scope: Pick<DesignScope, "view" | "owner" | "members" | "context" | "dependencies" | "provider" | "contracts">,
): UmlDrawing {
  const cards = new Map<string, UmlCard>();
  const members = new Map(scope.members.map(item => [item.id, item]));
  const context = new Map(scope.context.map(item => [item.id, item]));
  const lines: UmlLine[] = [];
  let dropped = 0;

  function component(item: StudioItem, outside: boolean): ElkNode {
    const id = componentId(item.id);
    cards.set(id, { id, kind: "component", item, context: outside });
    const height = scope.view === "components" ? UML_CARD_METRICS.componentCompactHeight : cardHeight;
    return { id, width: outside ? UML_CARD_METRICS.componentContextWidth : cardWidth, height };
  }

  function addLine(dependency: DesignDependency, kind: "dependency" | "usage", target: string) {
    lines.push({
      id: `dependency:${dependency.edge.id}`, source: componentId(dependency.source.id), target, kind, dependency,
      label: dependencyLabel(dependency.grantedOperations ?? dependency.through, kind, dependency.typeBindings ?? []),
    });
  }

  const children: ElkNode[] = [];
  const model = scope.view === "interface" ? publicSurface(scope) : null;
  if (model) {
    const { provider, operations, consumers } = model;
    const id = `surface-card:${provider.id}`;
    cards.set(id, { id, kind: "surface", item: provider, operations });
    const providerCard = component(provider, false);
    const drawnConsumers = new Set([provider.id]);
    for (const dependency of consumers) {
      const source = members.get(dependency.source.id) ?? context.get(dependency.source.id);
      if (!source) {
        dropped++;
        continue;
      }
      if (!drawnConsumers.has(source.id)) {
        children.push(component(source, !members.has(source.id)));
        drawnConsumers.add(source.id);
      }
      addLine(dependency, "usage", id);
    }
    children.push({ id, ...surfaceSize(operations) }, providerCard);
    lines.push({ id: "surface-link", kind: "surface-link", source: providerCard.id, target: id, label: "" });
  } else if (scope.view !== "interface") {
    const inside: ElkNode[] = [];
    const layers = new Map<string, ElkNode[]>();
    for (const item of members.values()) {
      const child = component(item, false);
      const name = item.parent === scope.owner.id && declaredLayer(scope.contracts.get(item.id)?.node);
      if (!name) {
        inside.push(child);
        continue;
      }
      let contents = layers.get(name);
      if (!contents) {
        contents = [];
        layers.set(name, contents);
        const id = JSON.stringify(["design-layer", scope.owner.id, name]);
        cards.set(id, { id, kind: "layer", name });
        inside.push({ id, children: contents, layoutOptions: {
          "elk.padding": `[top=${layerTop},left=${layerInset},bottom=${layerInset},right=${layerInset}]`,
        } });
      }
      contents.push(child);
    }
    if (scope.view === "internal") {
      const item = scope.owner;
      const id = `package-frame:${item.id}`;
      const card: UmlCard = { id, kind: "package", item };
      cards.set(id, card);
      const width = Math.max(cardWidth, cardName(card).length * 8 + 44);
      children.push({
        id, children: inside, width, height: 92,
        layoutOptions: {
          "elk.nodeSize.constraints": "MINIMUM_SIZE",
          "elk.nodeSize.minimum": `(${width},92)`,
          "elk.padding": `[top=${packageTop},left=${packageInset},bottom=${packageInset},right=${packageInset}]`,
        },
      });
    } else {
      children.push(...inside);
    }
    const usedContext = new Set<string>();
    for (const dependency of scope.dependencies) {
      const { source, target } = dependency;
      if ((!members.has(source.id) && !context.has(source.id)) ||
        (!members.has(target.id) && !context.has(target.id))) {
        dropped++;
        continue;
      }
      for (const end of [source, target]) {
        if (!members.has(end.id)) usedContext.add(end.id);
      }
      addLine(dependency, "dependency", componentId(target.id));
    }
    for (const id of usedContext) {
      const item = context.get(id);
      if (item) children.push(component(item, true));
    }
  }

  const layerCount = [...cards.values()].filter(card => card.kind === "layer").length;
  const denseComponents = scope.view === "components" && (cards.size - layerCount > 6 || lines.length > 8);
  const direction = scope.view === "components" && !layerCount ? "DOWN" : "RIGHT";
  const edges: ElkExtendedEdge[] = lines.map(({ id, source, target, kind, label }) => {
    // The provider stays to the right of its public surface. The renderer restores the direction of the line.
    if (kind === "surface-link") return { id, sources: [target], targets: [source] };
    // Dense component diagrams place compact labels post-layout via `placeEdgeLabel` so ELK keeps cards legible.
    const elkLabels = !denseComponents && label ? [{ id: `${id}:label`, text: label, ...edgeLabelSize(label) }] : undefined;
    return { id, sources: [source], targets: [target], labels: elkLabels };
  });
  const graph: ElkNode = {
    id: "uml-board",
    layoutOptions: denseComponents ? {
      "elk.algorithm": "layered",
      "elk.edgeRouting": "ORTHOGONAL",
      "elk.direction": direction,
      "elk.hierarchyHandling": "INCLUDE_CHILDREN",
      "elk.separateConnectedComponents": "false",
      "elk.aspectRatio": "1.6",
      "elk.layered.layering.strategy": "COFFMAN_GRAHAM",
      "elk.layered.layering.coffmanGraham.layerBound": "4",
      "elk.layered.mergeEdges": "true",
      "elk.layered.spacing.nodeNodeBetweenLayers": "42",
      "elk.layered.spacing.edgeEdgeBetweenLayers": "6",
      "elk.layered.spacing.edgeNodeBetweenLayers": "8",
      "elk.spacing.nodeNode": "22",
      "elk.spacing.portPort": "6",
    } : {
      "elk.algorithm": "layered",
      "elk.edgeRouting": "ORTHOGONAL",
      "elk.direction": direction,
      "elk.hierarchyHandling": "INCLUDE_CHILDREN",
      "elk.separateConnectedComponents": "false",
      "elk.layered.mergeEdges": "false",
      "elk.layered.spacing.nodeNodeBetweenLayers": "42",
      "elk.layered.spacing.edgeEdgeBetweenLayers": "14",
      "elk.layered.spacing.edgeNodeBetweenLayers": "12",
      "elk.spacing.nodeNode": "32",
      "elk.spacing.portPort": "19",
    },
    children,
    edges,
  };
  return { cards, lines, graph, dropped };
}

type InterfaceScope = Pick<DesignScope, "owner" | "members" | "context" | "provider"> & {
  interfaces: readonly DesignInterface[];
};

const interfaceLayering = {
  "elk.algorithm": "layered",
  "elk.edgeRouting": "ORTHOGONAL",
  "elk.hierarchyHandling": "SEPARATE_CHILDREN",
  "elk.layered.considerModelOrder.strategy": "NODES_AND_EDGES",
  "elk.layered.spacing.nodeNodeBetweenLayers": "48",
  "elk.spacing.nodeNode": "26",
};

export function buildInterfaceLayout(scope: InterfaceScope): UmlDrawing {
  const cards: UmlDrawing["cards"] = new Map();
  const lines: UmlDrawing["lines"] = [];
  const groups: ElkNode[] = [];
  const items = new Map([...scope.context, ...scope.members, scope.owner].map(item => [item.id, item]));
  const context = new Set(scope.context.map(item => item.id));
  if (scope.provider) items.set(scope.provider.id, scope.provider);
  let dropped = 0;
  for (const definition of scope.interfaces) {
    const id = (kind: string, value?: string) => JSON.stringify([definition.id, kind, value]);
    const row = id("row");
    const joint = id("joint");
    const classifier = id("classifier");
    const provided = definition.providerId === null ? undefined : items.get(definition.providerId);
    if (definition.providerId !== null && !provided) dropped++;
    const consumers: StudioItem[] = [];
    for (const componentId of new Set(definition.consumers.map(consumer => consumer.componentId))) {
      const item = items.get(componentId);
      if (item) consumers.push(item);
      else dropped++;
    }

    function component(item: StudioItem, kind: "provider" | "consumer"): ElkNode {
      const key = id(kind, item.id);
      cards.set(key, { id: key, kind: "component", item, context: context.has(item.id), interfaceRole: kind });
      return {
        id: key,
        width: UML_CARD_METRICS.interfaceComponentWidth,
        height: UML_CARD_METRICS.interfaceComponentHeight,
      };
    }

    const sockets: Socket[] = [];
    const rowEdges: ElkExtendedEdge[] = [];
    const rowCards = consumers.map(item => component(item, "consumer"));
    const radius = 23 + Math.max(0, consumers.length - 1) * 6;
    const jointWidth = Math.max(136, radius * 2 + 20, definition.name.length * 10 + 20);
    const jointHeight = Math.max(110, radius * 2 + 54);
    for (const [index, node] of rowCards.entries()) {
      const port = id("socket-port", node.id);
      const offset = index - (rowCards.length - 1) / 2;
      const angle = rowCards.length > 1 ? -offset * Math.min(42, 140 / rowCards.length) : 0;
      const socketRadius = radius - index * 6;
      const radians = angle * Math.PI / 180;
      sockets.push({
        id: port, radius: socketRadius, angle,
        x: jointWidth / 2 - socketRadius * Math.cos(radians),
        y: jointHeight / 2 - socketRadius * Math.sin(radians),
      });
      const key = id("usage", node.id);
      rowEdges.push({ id: key, sources: [node.id], targets: [port] });
      lines.push({ id: key, kind: "socket", source: node.id, target: joint, label: "" });
    }
    const ballPort = id("ball-port");
    rowCards.push({
      id: joint, width: jointWidth, height: jointHeight,
      layoutOptions: { "elk.portConstraints": "FIXED_POS" },
      ports: [
        { id: ballPort, x: jointWidth, y: jointHeight / 2, width: 0, height: 0,
          layoutOptions: { "elk.port.side": "EAST" } },
        ...sockets.map(({ id: port, y }) => ({
          id: port, x: 0, y, width: 0, height: 0, layoutOptions: { "elk.port.side": "WEST" },
        })),
      ],
    });
    if (provided) {
      const node = component(provided, "provider");
      rowCards.push(node);
      const key = id("provided");
      rowEdges.push({ id: key, sources: [ballPort], targets: [node.id] });
      lines.push({ id: key, kind: "provided", source: joint, target: node.id, label: "" });
    }
    cards.set(joint, { id: joint, kind: "joint", definition, ball: provided !== undefined, sockets });
    cards.set(row, { id: row, kind: "interface-row" });

    const operations = definition.operations.map(signatureLine);
    // Progressive disclosure: draw small type sets (<= 4) inline on the canvas; keep larger
    // exchanged type catalogs in the Inspector so the interface diagram remains readable at 1440px.
    const inlineTypes = definition.dataTypes.length <= 4 ? definition.dataTypes : [];
    const omittedTypeCount = definition.dataTypes.length - inlineTypes.length;
    const typeCards = inlineTypes.map(dataType => {
      const key = id("type", dataType.id);
      cards.set(key, { id: key, kind: "type", dataType });
      const { caption, members } = typePresentation(dataType);
      return { id: key, ...dataTypeSize(caption, members) };
    });
    const detail = id("detail");
    lines.push({ id: detail, kind: "classifier-link", source: row, target: classifier, joint, label: "" });
    const edges: ElkExtendedEdge[] = [{ id: detail, sources: [row], targets: [classifier] }];
    for (const node of typeCards) {
      const key = id("reference", node.id);
      edges.push({ id: key, sources: [classifier], targets: [node.id] });
      lines.push({ id: key, kind: "type-reference", source: classifier, target: node.id, label: "" });
    }
    const minTypesWidth = typeCards.length
      ? typeCards.reduce((sum, node) => sum + node.width + 26, -26)
      : UML_CARD_METRICS.classifierMinWidth;
    const members = (definition.uses ?? []).map(use => `${use.type}: ${memberLabels(use).join(", ")}`);
    const classifierBox = classifierSize([...operations, ...members], minTypesWidth, omittedTypeCount > 0);
    cards.set(classifier, { id: classifier, kind: "classifier", definition, operations, omittedTypeCount });
    groups.push({
      id: id("diagram"), layoutOptions: { ...interfaceLayering, "elk.direction": "DOWN" }, edges,
      children: [
        {
          id: row, children: rowCards, edges: rowEdges,
          layoutOptions: { ...interfaceLayering, "elk.direction": "RIGHT", "elk.padding": "[top=4,left=0,bottom=12,right=0]" },
        },
        { id: classifier, ...classifierBox },
        ...typeCards,
      ],
    });
  }
  return {
    cards, lines, dropped,
    graph: { id: "interfaces", layoutOptions: { ...interfaceLayering, "elk.direction": "RIGHT" }, children: groups },
  };
}
