import type { ElkExtendedEdge, ElkNode } from "elkjs";
import type { DeclaredEntity, StudioItem } from "../studio-model.js";
import type { DesignDataType, DesignDependency, DesignInterface, DesignOperation, DesignScope } from "../design/contracts.js";
import { edgeLabelSize } from "./uml-geometry.js";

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
  | { kind: "component"; context: boolean }
  | { kind: "package" }
  | { kind: "surface"; operations: readonly Operation[] }
);

export type UmlCard = { id: string } & (ComponentCard
  | { kind: "classifier"; definition: DesignInterface; operations: readonly string[] }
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

const cardWidth = 224;
const cardHeight = 112;
const componentId = (id: string) => `component-card:${id}`;

export function cardName(card: UmlCard) {
  const { kind } = card;
  if (kind === "joint" || kind === "classifier") return card.definition.name;
  if (kind === "interface-row") return "Interface connection";
  if (kind === "type") return card.dataType.name;
  if (kind === "entity") return card.entity.qualified_name.split(".").at(-1) ?? card.entity.qualified_name;
  const { item } = card;
  const name = item.display_name ?? item.name;
  return kind === "surface" ? `${name} public surface` : name;
}

export function buildUmlLayout(
  scope: Pick<DesignScope, "view" | "owner" | "members" | "context" | "dependencies" | "provider">,
): UmlDrawing {
  const cards = new Map<string, UmlCard>();
  const members = new Map(scope.members.map(item => [item.id, item]));
  const context = new Map(scope.context.map(item => [item.id, item]));
  const lines: UmlLine[] = [];
  let dropped = 0;

  function component(item: StudioItem, outside: boolean): ElkNode {
    const id = componentId(item.id);
    cards.set(id, { id, kind: "component", item, context: outside });
    const height = scope.view === "components" ? 92 : cardHeight;
    return { id, width: outside ? 184 : cardWidth, height };
  }

  function addLine(dependency: DesignDependency, kind: "dependency" | "usage", target: string) {
    lines.push({
      id: `dependency:${dependency.edge.id}`, source: componentId(dependency.source.id), target, kind, dependency,
      label: dependency.through.join(", ") || (kind === "usage" ? "no operation list published" : ""),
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
    children.push({
      id,
      width: Math.max(cardWidth, ...operations.map(({ name }) => name.length * 8 + 44)),
      height: Math.max(cardHeight, 108 + 21 * operations.length),
    }, providerCard);
    lines.push({ id: "surface-link", kind: "surface-link", source: providerCard.id, target: id, label: "" });
  } else if (scope.view !== "interface") {
    const inside = Array.from(members.values(), item => component(item, false));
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
          "elk.padding": "[top=50,left=22,bottom=22,right=22]",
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

  const edges: ElkExtendedEdge[] = lines.map(({ id, source, target, kind, label }) => {
    // The provider stays to the right of its public surface. The renderer restores the direction of the line.
    if (kind === "surface-link") return { id, sources: [target], targets: [source] };
    return {
      id, sources: [source], targets: [target],
      labels: label ? [{ id: `${id}:label`, text: label, ...edgeLabelSize(label) }] : undefined,
    };
  });
  const graph: ElkNode = {
    id: "uml-board",
    layoutOptions: {
      "elk.algorithm": "layered",
      "elk.edgeRouting": "ORTHOGONAL",
      "elk.direction": scope.view === "components" ? "DOWN" : "RIGHT",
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

export function signatureLine({ name, parameters, returns, errors, async }: DesignOperation) {
  const args = parameters.map(parameter => parameter.type == null ? parameter.name
    : `${parameter.name}: ${parameter.type}`).join(", ");
  const raises = errors?.length ? ` throws ${errors.join(", ")}` : "";
  return `+ ${name}(${args})${returns == null ? "" : `: ${returns}`}${raises}${async ? " «async»" : ""}`;
}

// The member lines of a data type card: the fields of a record or the values of an enumeration, as declared.
export function memberLines(type: { fields?: readonly { name: string; type: string; omittable: boolean }[]; values?: readonly string[] }) {
  return [
    ...(type.fields ?? []).map(field => `${field.name}${field.omittable ? "?" : ""}: ${field.type}`),
    ...(type.values ?? []),
  ];
}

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
    // A socket needs a proven connection. A grant by name is a declared dependency (dashed line), never a socket.
    const connected = new Set(definition.consumers
      .filter(consumer => consumer.basis !== "granted" && consumer.basis !== "ambiguous").map(consumer => consumer.componentId));
    const unproven = new Map<string, "granted" | "ambiguous">();
    for (const consumer of definition.consumers) {
      if (connected.has(consumer.componentId) || (consumer.basis !== "granted" && consumer.basis !== "ambiguous")) continue;
      if (unproven.get(consumer.componentId) !== "ambiguous") unproven.set(consumer.componentId, consumer.basis);
    }
    const consumers: StudioItem[] = [];
    const dependents: { item: StudioItem; basis: "granted" | "ambiguous" }[] = [];
    for (const componentId of new Set(definition.consumers.map(consumer => consumer.componentId))) {
      const item = items.get(componentId);
      if (!item) dropped++;
      else if (connected.has(componentId)) consumers.push(item);
      else dependents.push({ item, basis: unproven.get(componentId) ?? "granted" });
    }

    function component(item: StudioItem, kind: "provider" | "consumer"): ElkNode {
      const key = id(kind, item.id);
      cards.set(key, { id: key, kind: "component", item, context: context.has(item.id) });
      return { id: key, width: 244, height: 110 };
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
    for (const { item, basis } of dependents) {
      const node = component(item, "consumer");
      rowCards.push(node);
      const key = id("dependency", item.id);
      rowEdges.push({ id: key, sources: [node.id], targets: [joint] });
      lines.push({
        id: key, kind: "declared-dependency", source: node.id, target: joint,
        label: basis === "ambiguous" ? "ambiguous, binding not proven" : "granted, binding not proven",
      });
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
    const typeCards = definition.dataTypes.map(dataType => {
      const key = id("type", dataType.id);
      cards.set(key, { id: key, kind: "type", dataType });
      const lines = memberLines(dataType);
      const widest = Math.max(dataType.qualifiedName.length, ...lines.map(line => line.length));
      return { id: key, width: Math.max(193, widest * 7 + 24), height: 76 + lines.length * 18 };
    });
    const detail = id("detail");
    lines.push({ id: detail, kind: "classifier-link", source: row, target: classifier, joint, label: "" });
    const edges: ElkExtendedEdge[] = [{ id: detail, sources: [row], targets: [classifier] }];
    for (const node of typeCards) {
      const key = id("reference", node.id);
      edges.push({ id: key, sources: [classifier], targets: [node.id] });
      lines.push({ id: key, kind: "type-reference", source: classifier, target: node.id, label: "" });
    }
    const classifierWidth = Math.max(620, ...operations.map(operation => operation.length * 10 + 32),
      typeCards.reduce((sum, node) => sum + node.width + 26, -26));
    cards.set(classifier, { id: classifier, kind: "classifier", definition, operations });
    groups.push({
      id: id("diagram"), layoutOptions: { ...interfaceLayering, "elk.direction": "DOWN" }, edges,
      children: [
        {
          id: row, children: rowCards, edges: rowEdges,
          layoutOptions: { ...interfaceLayering, "elk.direction": "RIGHT", "elk.padding": "[top=4,left=0,bottom=12,right=0]" },
        },
        { id: classifier, width: classifierWidth, height: Math.max(116, 95 + operations.length * 24) },
        ...typeCards,
      ],
    });
  }
  return {
    cards, lines, dropped,
    graph: { id: "interfaces", layoutOptions: { ...interfaceLayering, "elk.direction": "RIGHT" }, children: groups },
  };
}
