// Test-only builder: turns real Target replies into DesignScope samples.
// tests/design_inspector_target.json holds replies of `studio --target` on fixtures/archkeel-target:
// map pages of system, core and model, contract nodes from the scoped overview, and `declared_uml`.
// The interface projection below stands in for the production projection of the Studio shell.
import { readFileSync } from "node:fs";
import type {
  ContractNodeView, DesignConsumer, DesignDataType, DesignDependency, DesignInterface, DesignOperation, DesignScope,
} from "../studio/src/design/contracts.js";
import type { DeclaredUml, MapEdge, StudioItem } from "../studio/src/studio-model.js";

interface Reply {
  items: StudioItem[];
  stubs: StudioItem[];
  edges: MapEdge[];
}

interface UmlEntity {
  id: string;
  kind: string;
  qualified_name: string;
  parent_id?: string;
  presence?: string;
  visibility?: { kind: string };
  signature?: { parameters: { name: string; annotation?: string }[]; returns?: string };
}

interface UmlRelationship {
  kind: string;
  source_id: string;
  target_id: string;
}

interface Data {
  maps: Record<string, Reply>;
  contracts: Record<string, ContractNodeView>;
  system_item: StudioItem;
  declared_uml: { entities: UmlEntity[]; relationships: UmlRelationship[] };
}

// The tests run with the repository root as the working directory.
const data: Data = JSON.parse(readFileSync("tests/design_inspector_target.json", "utf8"));

const pool = new Map<string, StudioItem>([[data.system_item.id, data.system_item]]);
for (const map of Object.values(data.maps)) {
  for (const entry of [...map.items, ...map.stubs]) pool.set(entry.id, entry);
}

export const declaredUml: DeclaredUml = { schema_version: "test", ...data.declared_uml };
export const components: readonly StudioItem[] = [...pool.values()].filter(entry => entry.kind === "component");

export function item(id: string): StudioItem {
  const found = pool.get(id);
  if (!found) throw new Error(`no published item ${id}`);
  return found;
}

// Aggregate edges are counts, not published `requires` records: a scope never draws them as dependencies.
function dependencies(owner: string, keep: (edge: MapEdge) => boolean): DesignDependency[] {
  return data.maps[owner].edges.flatMap(edge => {
    const source = pool.get(edge.source);
    const target = edge.target === null ? undefined : pool.get(edge.target);
    if (edge.aggregate || !source || !target || !keep(edge)) return [];
    return [{ edge, source, target, through: edge.through ?? [], rationale: edge.rationale ?? null }];
  });
}

const contracts = new Map(Object.entries(data.contracts));

interface ScopeOptions {
  provider?: string | null;
  only?: (edge: MapEdge) => boolean;
}

export function scope(view: DesignScope["view"], owner: string, options: ScopeOptions = {}): DesignScope {
  const { provider = null, only = () => true } = options;
  const map = data.maps[owner];
  const deps = dependencies(owner, only);
  const members = provider === null ? map.items : deps
    .filter(dep => dep.target.id === provider && dep.source.id !== provider).map(dep => dep.source);
  const ends = deps.flatMap(dep => [dep.source, dep.target]);
  const context = [...new Map(ends.filter(end => end.id !== owner && !members.some(m => m.id === end.id))
    .map(end => [end.id, end])).values()];
  return {
    view, owner: item(owner), members, context, dependencies: deps,
    provider: provider === null ? null : item(provider), contracts,
    interfaces: { state: "not-loaded" },
  };
}

const lastSegment = (name: string): string => name.split(".").at(-1) ?? name;
const componentId = (umlId: string): string => `component:${umlId}`;

function operationOf(entity: UmlEntity): DesignOperation {
  return {
    id: entity.id,
    name: lastSegment(entity.qualified_name),
    visibility: entity.visibility?.kind ?? null,
    parameters: (entity.signature?.parameters ?? []).map(p => ({ name: p.name, type: p.annotation ?? null })),
    returns: entity.signature?.returns ?? null,
  };
}

// The text of each `requires` entry that targets the provider: it names operations only as text.
function requiresThrough(deps: readonly DesignDependency[], providerId: string): DesignConsumer[] {
  return deps.filter(dep => dep.target.id === providerId)
    .map(dep => ({ componentId: dep.source.id, basis: "requires-through", operationIds: dep.through }));
}

// The declared interface `interfaceId`, projected from the published UML, plus the requires-through consumers.
export function declaredInterface(interfaceId: string, deps: readonly DesignDependency[]): DesignInterface {
  const { entities, relationships } = data.declared_uml;
  const entity = entities.find(e => e.id === interfaceId);
  if (!entity) throw new Error(`no declared interface ${interfaceId}`);
  const published = relationships.find(r => r.kind === "publishes" && r.target_id === interfaceId);
  const operations = entities.filter(e => e.parent_id === interfaceId && e.kind === "method");
  const operationIds = new Set(operations.map(op => op.id));
  const references = relationships.filter(r => r.kind === "references" && operationIds.has(r.source_id));
  const dataTypes: DesignDataType[] = [...new Set(references.map(r => r.target_id))].flatMap(typeId => {
    const type = entities.find(e => e.id === typeId);
    return type ? [{
      id: type.id, name: lastSegment(type.qualified_name), kind: type.kind, qualifiedName: type.qualified_name,
      referencedBy: references.filter(r => r.target_id === typeId).map(r => r.source_id),
    }] : [];
  });
  const calls = relationships.filter(r => r.kind === "calls" && operationIds.has(r.target_id));
  const callers = [...new Set(calls.map(r => r.source_id))].map((source): DesignConsumer => ({
    componentId: componentId(source), basis: "calls",
    operationIds: calls.filter(r => r.source_id === source).map(r => r.target_id),
  }));
  const providerId = published ? componentId(published.source_id) : null;
  return {
    id: entity.id,
    name: lastSegment(entity.qualified_name),
    origin: "declared",
    providerId,
    consumers: [...requiresThrough(deps, providerId ?? ""), ...callers],
    operations: operations.map(operationOf),
    dataTypes,
    proposal: entity.presence === "planned",
  };
}

// The interface that only has the provider's public operation names: no signature, no data type.
export function derivedInterface(provider: StudioItem, deps: readonly DesignDependency[]): DesignInterface {
  return {
    id: `derived:${provider.id}`,
    name: `${provider.display_name ?? provider.name} API`,
    origin: "derived",
    providerId: provider.id,
    consumers: requiresThrough(deps, provider.id),
    operations: (provider.public_names ?? []).map(entry => ({
      id: entry.identity, name: entry.display_name, visibility: null, parameters: [], returns: null,
    })),
    dataTypes: [],
    proposal: false,
  };
}

export const SYSTEM = (): DesignScope => scope("system", "component:system");
export const CORE = (): DesignScope => scope("components", "component:core");
export const MODEL = (): DesignScope => scope("internal", "component:model");

const around = (id: string) => (edge: MapEdge): boolean => edge.source === id || edge.target === id;

// The Interface view of the declared `Evaluation` interface, provided by `eval`.
export function evaluationScope(): DesignScope {
  const base = scope("interface", "component:core", { provider: "component:eval", only: around("component:eval") });
  return { ...base, interfaces: { state: "complete", items: [declaredInterface("evaluation", base.dependencies)] } };
}

// The Interface view of `model`, which declares no interface: only the derived one exists.
export function modelDerivedScope(): DesignScope {
  const base = scope("interface", "component:model", { provider: "component:model", only: around("component:model") });
  return { ...base, interfaces: { state: "complete", items: [derivedInterface(item("component:model"), base.dependencies)] } };
}
