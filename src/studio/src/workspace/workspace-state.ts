import type { ArtifactKind, DeclaredEntity, MapEdge, MapResponse, RelationKind, StudioItem } from "../model/studio-model.js";
import type { ArchitectureTree, EdgeBundle, FacetId, RelationshipContext, Workspace } from "./contracts.js";
import type { UmlView } from "../design-model/contracts.js";

export const system: StudioItem = { id: "system", name: "System", kind: "system" };

interface FacetRow {
  id: FacetId;
  label: string;
  kinds: readonly RelationKind[];
}

export const facets: readonly FacetRow[] = [
  { id: "structure", label: "Structure", kinds: [] },
  { id: "declared", label: "Declared", kinds: ["requires"] },
  { id: "imports", label: "Imports", kinds: ["import", "import_site"] },
  { id: "calls", label: "Calls", kinds: ["call", "source_call"] },
  { id: "interfaces", label: "Interfaces", kinds: ["interface"] },
];

export function facetRefusal(id: FacetId, artifact: ArtifactKind, observedOnly: boolean): string | null {
  const noContract = artifact === "discovery" || observedOnly;
  if (artifact === "target" && (id === "imports" || id === "calls")) {
    return "Not offered: a target has no source scan.";
  }
  if (noContract && (id === "declared" || id === "interfaces")) {
    return "Not offered: Discovery reads no contract.";
  }
  return null;
}

export function relationshipOptions(response: MapResponse, artifact: ArtifactKind) {
  const counts = new Map<RelationKind, number>();
  for (const edge of response.edges) {
    const current = counts.get(edge.kind) ?? 0;
    counts.set(edge.kind, current + (edge.drawn && edge.target !== null ? 1 : 0));
  }
  return facets.flatMap(({ id, kinds, label }) => {
    if (!kinds.some(kind => counts.has(kind)) || facetRefusal(id, artifact, response.coverage?.observed_only === true)) return [];
    return [{ id, label, count: kinds.reduce((sum, kind) => sum + (counts.get(kind) ?? 0), 0) }];
  });
}

export function canOpenScope(item: StudioItem): boolean {
  return item.open_target ? item.open_target === "map"
    : ["system", "part", "component", "layer", "directory", "file_group", "module", "class"].includes(item.kind);
}

export function mapScope(item: StudioItem, discovery = false): "components" | "hierarchy" | "contents" {
  if (discovery && (item.id === system.id || item.kind === "file_group")) return "hierarchy";
  if (item.id === system.id || item.kind === "part") return "components";
  return "contents";
}

interface ScopeState {
  request: number;
  target: StudioItem;
  requestedView: UmlView;
  view: UmlView;
  scope: readonly StudioItem[];
  response: MapResponse | null;
  status: Workspace["status"];
  error: string | null;
  selection: StudioItem | null;
  /** The interface currently selected in the inspector (cleared when selecting a component). */
  interfaceId: string | null;
  /** Last interface chosen on the current Design interface view, so leaving via a consumer still returns to it. */
  lastInterfaceId: string | null;
  edge: MapEdge | null;
  bundle: EdgeBundle | null;
  relationshipContext: RelationshipContext | null;
  /** A declared UML entity of the contract. It is no published map element, so it has its own slot in the one selection. */
  entity: DeclaredEntity | null;
  /** The item to select when the requested scope has loaded: the owner of a search result opens first. */
  after: StudioItem | null;
  /** The number of the last search-result lookup. A new choice or a new scope makes an older lookup stale. */
  lookup: number;
  /** A request to select an item that the page does not hold. A new command cancels it. */
  reveal: Reveal | null;
  /** The item to return to after `reveal` opened a definition or related item. */
  back: BackEntry | null;
  /** The Design interface view left when opening another component's diagram. */
  interfaceOrigin: { owner: StudioItem; interfaceId: string | null } | null;
  revealError: { item: string; text: string } | null;
  /** When true, finishScope reconciles prior selection instead of clearing it (rescan refresh). */
  preserveSelection?: boolean;
  /** When true, readyScopeState preserves interfaceId across a return-to-interface load without rescan semantics. */
  restoreInterfaceId?: boolean;
  /** When true, an `unknown map parent` error under hideTests recovers to the nearest included ancestor. */
  recoverExcludedScope?: boolean;
}

interface BackEntry {
  from: StudioItem;
  to: string;
  previous?: BackEntry | null;
}

interface Reveal {
  id: string;
  from: StudioItem;
  definition: boolean;
}

export function initialScope(view: ScopeState["view"] = "system"): ScopeState {
  return {
    request: 0, target: system, scope: [system], response: null,
    view, requestedView: view,
    status: "loading", error: null, selection: null, interfaceId: null, lastInterfaceId: null, edge: null, bundle: null, relationshipContext: null, entity: null,
    after: null, lookup: 0, reveal: null, back: null, interfaceOrigin: null, revealError: null,
  };
}

export function beginScope(
  state: ScopeState, target: StudioItem, requestedView = state.requestedView, after: StudioItem | null = null,
  preserveSelection = false, scopeOverride?: readonly StudioItem[],
): ScopeState {
  // A pending reveal belongs to the context that this request leaves. Its reply must not select an item while the
  // scope loads, nor after the scope change failed.
  const interfaceOrigin =
    state.status === "ready" && state.view === "interface" &&
    (requestedView === "components" || requestedView === "internal") && target.id !== state.target.id
      ? { owner: state.target, interfaceId: state.interfaceId ?? state.lastInterfaceId }
      : requestedView === "system" || requestedView === "interface" ? null : state.interfaceOrigin;
  return {
    ...state, request: state.request + 1, target, requestedView, status: "loading", error: null, after,
    ...(scopeOverride ? { scope: scopeOverride, view: requestedView } : {}),
    lookup: state.lookup + 1, reveal: null, interfaceOrigin, revealError: null, preserveSelection,
    lastInterfaceId: requestedView === "interface" && target.id === state.target.id ? state.lastInterfaceId : null,
    restoreInterfaceId: state.status === "error" && target.id === state.target.id && requestedView === state.requestedView ? state.restoreInterfaceId : false,
    recoverExcludedScope: false,
  };
}

export function returnToInterfaceScope(state: ScopeState, tree: ArchitectureTree): ScopeState {
  const origin = state.interfaceOrigin;
  if (!origin) return state;
  const owner = origin.owner.id === tree.root.id ? tree.root : tree.items.get(origin.owner.id);
  if (!owner || !owner.public?.length) return { ...state, interfaceOrigin: null };
  return {
    ...beginScope(state, owner, "interface"),
    selection: null, interfaceId: origin.interfaceId, lastInterfaceId: origin.interfaceId, edge: null, bundle: null,
    relationshipContext: null, entity: null, interfaceOrigin: null, restoreInterfaceId: true,
  };
}

export function finishScope(
  state: ScopeState, request: number, response: MapResponse, target = state.target,
): ScopeState {
  if (request !== state.request) return state;
  const published = response.scope_chain;
  const chain = published[0]?.id === system.id ? published : [system, ...published];
  const owner = chain.at(-1)?.id;
  const previous = state.response;
  const publishedGroup = previous?.snapshot === response.snapshot && (
    previous.groups.some(item => item.id === target.id) ||
    previous.items.some(item => item.kind === "file_group" && item.id === target.id && item.parent === owner) ||
    state.scope.some(item => item.id === target.id)
  );
  // The map publishes the owner chain for a layout group, without the group itself.
  let scope = owner === target.id ? chain
    : publishedGroup && target.parent === owner ? [...chain, target] : null;
  // Keep the route through a visited layer, directory or page when the ownership chain omits it.
  if (scope && previous?.snapshot === response.snapshot && state.scope.at(-1)?.id === previous.parent &&
      state.scope.some(item => item.kind === "layer" || item.kind === "directory" || item.kind === "file_group")) {
    const ancestor = state.scope.findIndex(item => item.id === target.id);
    if (ancestor >= 0) scope = state.scope.slice(0, ancestor + 1);
    else if (previous.items.some(item => item.id === target.id)) {
      scope = [...state.scope, target];
    }
  }
  if (!scope) {
    return failScope(state, request, "The map does not publish the requested scope chain.");
  }
  return readyScopeState(state, request, target, scope, response);
}

// A new choice replaces the selection and drops everything that belonged to the previous one.
export function choose(state: ScopeState, selection: StudioItem | null, patch: Partial<ScopeState> = {}): ScopeState {
  const focus = patch.relationshipContext?.focus;
  if (focus && focus.snapshot !== state.response?.snapshot) return state;
  return {
    ...state, selection, interfaceId: null,
    lastInterfaceId: state.view === "interface" ? (state.interfaceId ?? state.lastInterfaceId) : null,
    edge: null, bundle: null, relationshipContext: null, entity: null,
    ...(state.status === "loading" && !state.preserveSelection ? { after: selection } : {}),
    lookup: state.lookup + 1, reveal: null, revealError: null, ...patch,
  };
}

// A search result with no scope of its own needs the item of its owner. The lookup of that owner is stale when the
// person has chosen or opened something else since it started.
export function startLookup(state: ScopeState): ScopeState {
  return { ...state, lookup: state.lookup + 1 };
}

export function finishLookup(
  state: ScopeState, asked: number, owner: StudioItem | undefined, result: StudioItem,
): ScopeState {
  if (state.lookup !== asked) return state;
  return owner ? beginScope(state, owner, undefined, result) : choose(state, result);
}

// A reply to a `reveal` request applies only while that same request is still the pending one. A new choice, a
// newer request, a new scope or a new snapshot has replaced or cleared it, and the reply is dropped.
export function applyReveal(
  state: ScopeState, reveal: Reveal, found: StudioItem, back: ScopeState["back"],
): ScopeState {
  if (state.reveal !== reveal) return state;
  // Preserve existing back history on self-loop reveals without introducing a cycle.
  if (reveal.from.id === found.id) {
    const kept = state.back && state.back.to === found.id
      ? { ...state.back, previous: state.back.previous ?? null }
      : null;
    return choose(state, found, { back: kept });
  }
  const previous = state.back && state.back.to === reveal.from.id ? state.back : null;
  const nextBack = back ? { ...back, previous: back.previous === undefined ? previous : back.previous } : null;
  return choose(state, found, { back: nextBack });
}

export function failReveal(state: ScopeState, reveal: Reveal, text: string): ScopeState {
  return state.reveal === reveal ? { ...state, reveal: null, revealError: { item: reveal.from.id, text } } : state;
}

export function failScope(state: ScopeState, request: number, error: string): ScopeState {
  return request === state.request ? { ...state, status: "error", error } : state;
}

export function readyScopeState(
  previous: ScopeState,
  request: number,
  owner: StudioItem,
  chain: readonly StudioItem[],
  response?: MapResponse,
): ScopeState {
  if (previous.request !== request) return previous;
  const changed = response && previous.response && previous.response.snapshot !== response.snapshot;
  const keep = previous.preserveSelection && previous.after === null;
  const focus = previous.relationshipContext?.focus;
  const keepRelationship = keep && (!focus || focus.snapshot === (response ?? previous.response)?.snapshot);
  return {
    ...previous,
    target: owner,
    scope: chain.length ? chain : [owner],
    ...(response ? { response } : {}),
    view: previous.requestedView,
    status: "ready",
    selection: keep ? previous.selection : changed ? null : previous.after,
    interfaceId: keep || previous.restoreInterfaceId ? previous.interfaceId : null,
    edge: keep ? previous.edge : null,
    bundle: keep ? previous.bundle : null,
    relationshipContext: keepRelationship ? previous.relationshipContext : null,
    entity: keep ? previous.entity : null,
    error: null,
    after: null,
    reveal: null,
    back: null,
    revealError: null,
    preserveSelection: false,
    restoreInterfaceId: false,
    recoverExcludedScope: false,
  };
}

export function isUnknownMapParent(error: unknown): boolean {
  return error instanceof Error && /unknown map parent/i.test(error.message);
}

/**
 * Load a map scope, walking up `scope` to the nearest included ancestor when hiding tests
 * excludes the current owner (`unknown map parent`). Other errors propagate unchanged.
 */
export async function loadMapWithAncestorRecovery(
  target: StudioItem,
  scope: readonly StudioItem[],
  allowRecovery: boolean,
  load: (item: StudioItem) => Promise<MapResponse | null>,
): Promise<{ page: MapResponse | null; owner: StudioItem; recovered: boolean; notice: string | null }> {
  try {
    return { page: await load(target), owner: target, recovered: false, notice: null };
  } catch (error) {
    if (!allowRecovery || target.id === system.id || !isUnknownMapParent(error)) throw error;
    const index = scope.findIndex(item => item.id === target.id);
    const prefix = index > 0 ? scope.slice(0, index) : scope.filter(item => item.id !== target.id);
    const ancestors = [...(prefix[0]?.id === system.id ? prefix : [system, ...prefix])].reverse();
    const targetName = target.display_name ?? target.name;
    for (const ancestor of ancestors) {
      try {
        const page = await load(ancestor);
        const ancestorName = ancestor.display_name ?? ancestor.name;
        return {
          page,
          owner: ancestor,
          recovered: true,
          notice: `${targetName} is excluded when tests are hidden; showing ${ancestorName}.`,
        };
      } catch (ancestorError) {
        if (ancestor.id === system.id || !isUnknownMapParent(ancestorError)) throw ancestorError;
      }
    }
    throw error;
  }
}
