import type { ElkExtendedEdge, ElkNode } from "elkjs";
import type { DeclaredEntity, DeclaredRelationship, DeclaredUml } from "../model/studio-model.js";
import type { UmlCard, UmlDrawing, UmlLine } from "./uml-layout.js";

export type DeclaredView = "interfaces" | "classes";
type DrawnRelation = DeclaredRelationship & { target_id: string };

const kindsByView: Record<DeclaredView, readonly string[]> = {
  interfaces: ["interface"],
  classes: ["class", "enum", "type_alias"],
};

export function hasDeclaredCards(uml: DeclaredUml, view: DeclaredView) {
  return uml.entities?.some(item => kindsByView[view].includes(item.kind)) ?? false;
}

const cardWidth = 300;
const drawnKinds = new Set(["imports", "calls", "references", "creates", "requires"]);

interface DeclaredDrawing {
  drawing: UmlDrawing;
  /** What the drawing leaves out. The board lists it, so no declared record vanishes. */
  notDrawn: { entities: readonly DeclaredEntity[]; relations: readonly DeclaredRelationship[] };
}

// A projection of the published declared UML. It adds no entity, member or relation.
export function declaredDrawing(uml: DeclaredUml, view: DeclaredView): DeclaredDrawing {
  const declaredEntities = uml.entities ?? [];
  const declaredRelations = uml.relationships ?? [];
  const kinds = kindsByView[view];
  const selected = new Set(declaredEntities.filter(item => kinds.includes(item.kind)).map(item => item.id));
  const implementers = new Set(view === "interfaces" ? declaredRelations.flatMap(item =>
    item.kind === "realizes" && item.target_id && selected.has(item.target_id) ? [item.source_id] : []) : []);
  const entities = declaredEntities.filter(item => selected.has(item.id) ||
    (implementers.has(item.id) && (item.kind === "class" || item.kind === "enum")));
  const byId = new Map(entities.map(entity => [entity.id, entity]));
  const relations = declaredRelations.filter((item): item is DrawnRelation => {
    if (item.target_id == null) return false;
    const source = byId.get(item.source_id);
    const target = byId.get(item.target_id);
    if (!source || !target) return false;
    if (item.kind === "realizes") return (source.kind === "class" || source.kind === "enum") && target.kind === "interface";
    return drawnKinds.has(item.kind);
  });
  const members = new Map<string, DeclaredEntity[]>();
  for (const entity of declaredEntities) {
    if (!entity.parent_id) continue;
    const siblings = members.get(entity.parent_id) ?? [];
    siblings.push(entity);
    members.set(entity.parent_id, siblings);
  }
  const cards = new Map<string, UmlCard>(entities.map(entity =>
    [entity.id, { id: entity.id, kind: "entity", entity, members: members.get(entity.id) ?? [] }]));
  const lines: UmlLine[] = relations.map(item => ({
    id: item.id, source: item.source_id, target: item.target_id, label: item.kind,
    kind: item.kind === "realizes" ? "declared-realization" : "declared-dependency",
  }));
  const children: ElkNode[] = entities.map(entity => ({
    id: entity.id, width: cardWidth, height: 190 + 38 * (members.get(entity.id)?.length ?? 0),
  }));
  const edges: ElkExtendedEdge[] = lines.map(({ id, source, target }) => ({ id, sources: [source], targets: [target] }));
  const drawn = new Set<DeclaredRelationship>(relations);
  return {
    drawing: {
      cards, lines, dropped: 0,
      graph: {
        id: "declared-uml",
        layoutOptions: {
          "elk.algorithm": "layered",
          "elk.direction": "RIGHT",
          "elk.edgeRouting": "ORTHOGONAL",
          "elk.layered.cycleBreaking.strategy": "GREEDY",
          "elk.layered.spacing.nodeNodeBetweenLayers": "120",
          "elk.spacing.nodeNode": "16",
          "elk.spacing.edgeEdge": "4",
          "elk.layered.spacing.edgeEdgeBetweenLayers": "4",
        },
        children, edges,
      },
    },
    notDrawn: {
      relations: declaredRelations.filter(item => !drawn.has(item)),
      entities: declaredEntities.filter(item =>
        !byId.has(item.id) && !(item.parent_id && byId.has(item.parent_id))),
    },
  };
}
