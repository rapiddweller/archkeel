import { interfaceItems, type DesignScope, type UmlView } from "../design-model/contracts.js";
import type {
  CardPositions, DeclaredEntity, MapEdge, MapResponse, Point, RelationKind, StudioArtifact, StudioItem,
} from "../model/studio-model.js";
import type { ArchitectureTree, EdgeBundle, FacetId, NeighborFocus, RelationshipContext, StudioMode, VerdictKey } from "./contracts.js";
import { viewOwner } from "./design-navigation.js";
import { system } from "./workspace-state.js";

export interface ViewportState {
  readonly x: number;
  readonly y: number;
  readonly zoom: number;
}

export interface PersistedEdgeRef {
  readonly id: string;
  readonly source: string;
  readonly target: string | null;
  readonly kind: RelationKind;
}

export interface PersistedContext {
  readonly mode?: StudioMode;
  readonly view?: UmlView;
  readonly facet?: FacetId;
  readonly targetId?: string;
  readonly selectionId?: string | null;
  readonly interfaceId?: string | null;
  readonly edgeRef?: PersistedEdgeRef | null;
  readonly relationshipContext?: RelationshipContext | null;
  readonly neighborFocus?: NeighborFocus;
  readonly tab?: "inspector" | "contract" | "edit" | "changes";
  readonly showTree?: boolean;
  readonly showInspector?: boolean;
  readonly verificationOpen?: boolean;
  readonly verificationVerdict?: VerdictKey | "";
  readonly liveRefresh?: boolean;
  readonly viewports?: Readonly<Record<string, ViewportState>>;
}

const CONTEXT_PREFIX = "archkeel.studio.context.v1:";
const LAYOUT_PREFIX = "archkeel.studio.layout.v1:";

export function projectStorageKey(artifact: Pick<StudioArtifact, "kind" | "identity">): string {
  const id = artifact.identity?.system_id ?? artifact.identity?.system_name ?? "default";
  const path = typeof location !== "undefined" ? location.pathname : "/";
  return `${artifact.kind}:${id}:${path}`;
}

export function layoutStorageKey(artifact: Pick<StudioArtifact, "identity">): string {
  const id = artifact.identity?.system_id ?? artifact.identity?.system_name ?? "default";
  const path = typeof location !== "undefined" ? location.pathname : "/";
  return `${id}:${path}`;
}

function safeStorage(kind: "session" | "local"): Storage | null {
  try {
    if (typeof window === "undefined") return null;
    return kind === "session" ? window.sessionStorage : window.localStorage;
  } catch {
    return null;
  }
}

const THEME_KEY = "archkeel.studio.theme";
type Theme = "dark" | "light";

export function loadTheme(): Theme {
  try {
    const saved = safeStorage("local")?.getItem(THEME_KEY);
    if (saved === "dark" || saved === "light") return saved;
  } catch {
    // Storage can be blocked even when the browser exposes it.
  }
  return matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export function saveTheme(theme: Theme): void {
  try {
    safeStorage("local")?.setItem(THEME_KEY, theme);
  } catch {
    // The selection still applies to this page.
  }
}

export function loadPersistedContext(projectKey: string): PersistedContext {
  const store = safeStorage("session");
  if (!store) return {};
  try {
    const raw = store.getItem(`${CONTEXT_PREFIX}${projectKey}`);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    return typeof parsed === "object" && parsed !== null && !Array.isArray(parsed)
      ? (parsed as PersistedContext)
      : {};
  } catch {
    return {};
  }
}

export function savePersistedContext(projectKey: string, patch: Partial<PersistedContext>): void {
  const store = safeStorage("session");
  if (!store) return;
  try {
    const current = loadPersistedContext(projectKey);
    const next: PersistedContext = {
      ...current,
      ...patch,
      viewports: patch.viewports ? { ...current.viewports, ...patch.viewports } : current.viewports,
    };
    store.setItem(`${CONTEXT_PREFIX}${projectKey}`, JSON.stringify(next));
  } catch {
    // Ignore storage quota / privacy mode failures.
  }
}

export function loadSavedPositions(layoutKey: string): CardPositions {
  const store = safeStorage("local") ?? safeStorage("session");
  if (!store) return new Map();
  try {
    const raw = store.getItem(`${LAYOUT_PREFIX}${layoutKey}`);
    if (!raw) return new Map();
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) return new Map();
    const pages = new Map<string, Map<string, Point>>();
    for (const [page, cards] of Object.entries(parsed)) {
      if (typeof cards !== "object" || cards === null || Array.isArray(cards)) continue;
      const entries = new Map<string, Point>();
      for (const [cardId, point] of Object.entries(cards as Record<string, unknown>)) {
        if (typeof point === "object" && point !== null && "x" in point && "y" in point &&
            typeof point.x === "number" && Number.isFinite(point.x) &&
            typeof point.y === "number" && Number.isFinite(point.y)) {
          entries.set(cardId, { x: point.x, y: point.y });
        }
      }
      if (entries.size > 0) pages.set(page, entries);
    }
    return pages;
  } catch {
    return new Map();
  }
}

export function savePositionsStore(layoutKey: string, positions: CardPositions): void {
  const store = safeStorage("local") ?? safeStorage("session");
  if (!store) return;
  try {
    const plain: Record<string, Record<string, Point>> = {};
    for (const [page, cards] of positions) {
      if (cards.size === 0) continue;
      const pageObj: Record<string, Point> = {};
      for (const [cardId, point] of cards) pageObj[cardId] = { x: point.x, y: point.y };
      plain[page] = pageObj;
    }
    store.setItem(`${LAYOUT_PREFIX}${layoutKey}`, JSON.stringify(plain));
  } catch {
    // Ignore storage quota / privacy mode failures.
  }
}

// Convert studio card positions into declared component coordinates for `.archkeel.layout.json` (`set_layout`).
export function collectDeclaredLayoutPositions(
  positions: CardPositions,
  declaredIds: ReadonlySet<string>,
): { id: string; x: number; y: number }[] {
  const collected = new Map<string, { id: string; x: number; y: number }>();
  for (const [, cards] of positions) {
    for (const [cardId, point] of cards) {
      const stripped = cardId.startsWith("component-card:component:")
        ? cardId.slice("component-card:component:".length)
        : cardId.startsWith("component:") ? cardId.slice("component:".length) : cardId;
      if (!declaredIds.has(stripped)) continue;
      collected.set(stripped, { id: stripped, x: Math.round(point.x * 100) / 100, y: Math.round(point.y * 100) / 100 });
    }
  }
  return [...collected.values()].sort((a, b) => a.id.localeCompare(b.id));
}

function itemName(item: Pick<StudioItem, "name" | "display_name" | "id">): string {
  return item.display_name ?? item.name ?? item.id;
}

export function nearestValidParent(
  item: StudioItem | null,
  scope: readonly StudioItem[],
  tree: ArchitectureTree | null,
  fallback: StudioItem,
): StudioItem {
  if (tree) {
    let parentId = item?.parent ?? null;
    const seen = new Set<string>();
    while (parentId && !seen.has(parentId)) {
      seen.add(parentId);
      const found = tree.items.get(parentId);
      if (found) return found;
      parentId = null;
    }
    for (let i = scope.length - 1; i >= 0; i -= 1) {
      const candidate = scope[i];
      if (candidate.id === tree.root.id) return tree.root;
      const found = tree.items.get(candidate.id);
      if (found) return found;
    }
    return tree.root;
  }
  return fallback;
}

export interface ReconciledDesign {
  readonly target: StudioItem;
  readonly scope: readonly StudioItem[];
  readonly view: UmlView;
  readonly selection: StudioItem | null;
  readonly interfaceId: string | null;
  readonly edge: MapEdge | null;
  readonly notice: string | null;
}

// Reconcile Design mode scope and selection by stable IDs after contract updates or reloads (UX-01).
export function reconcileDesignState(input: {
  tree: ArchitectureTree;
  target: StudioItem;
  scope: readonly StudioItem[];
  view: UmlView;
  selection: StudioItem | null;
  interfaceId: string | null;
  edge: MapEdge | null;
  designScope: DesignScope | null;
}): ReconciledDesign {
  const { tree, target, scope, view, selection, interfaceId, edge, designScope } = input;
  const notices: string[] = [];

  let nextTarget = target.id === system.id ? tree.root : (tree.items.get(target.id) ?? null);
  let nextView = view;
  if (!nextTarget) {
    nextTarget = nearestValidParent(target, scope, tree, tree.root);
    notices.push(`${itemName(target)} was removed from the contract; showing ${itemName(nextTarget)}.`);
  }
  // Validate whether the scope owner itself still supports nextView, not the selected card.
  if (!viewOwner(nextView, tree, nextTarget, null)) {
    nextView = nextTarget.id === tree.root.id ? "system" : (tree.children.get(nextTarget.id)?.length ? "components" : "system");
    if (nextView === "system") nextTarget = tree.root;
  }
  const nextScope = tree.chain(nextTarget.id);
  const resolvedScope = nextScope.length ? nextScope : [nextTarget];

  let nextSelection: StudioItem | null = selection;
  let nextInterfaceId: string | null = interfaceId;
  let nextEdge: MapEdge | null = edge;

  if (nextInterfaceId && designScope) {
    const interfaces = interfaceItems(designScope.interfaces);
    const stillExists = interfaces.some(entry => entry.id === nextInterfaceId);
    if (!stillExists) {
      const fallback = designScope.provider && tree.items.has(designScope.provider.id)
        ? tree.items.get(designScope.provider.id)!
        : nextTarget;
      const ifaceName = nextInterfaceId.split(":").at(-1) ?? nextInterfaceId;
      nextInterfaceId = null;
      nextSelection = fallback;
      notices.push(`Interface ${ifaceName} was removed; showing parent ${itemName(fallback)}.`);
    }
  }

  if (nextSelection) {
    const refreshed = nextSelection.id === tree.root.id ? tree.root : tree.items.get(nextSelection.id);
    if (refreshed) {
      nextSelection = refreshed;
    } else {
      const fallback = nearestValidParent(nextSelection, resolvedScope, tree, nextTarget);
      notices.push(`Element ${itemName(nextSelection)} no longer exists; selected parent ${itemName(fallback)}.`);
      nextSelection = fallback;
    }
  }

  if (nextEdge && designScope) {
    const refreshedDep = designScope.dependencies.find(
      dep => dep.edge.id === nextEdge!.id || (dep.edge.source === nextEdge!.source && dep.edge.target === nextEdge!.target),
    );
    if (refreshedDep) {
      nextEdge = refreshedDep.edge;
    } else {
      const sourceItem = tree.items.get(nextEdge.source) ?? nextTarget;
      notices.push(`Dependency ${nextEdge.source_display_name ?? nextEdge.source} → ${nextEdge.target_display_name ?? nextEdge.target ?? "target"} was removed; showing ${itemName(sourceItem)}.`);
      nextEdge = null;
      nextSelection = sourceItem;
    }
  }

  return {
    target: nextTarget,
    scope: resolvedScope,
    view: nextView,
    selection: nextSelection,
    interfaceId: nextInterfaceId,
    edge: nextEdge,
    notice: notices.length > 0 ? notices.join(" ") : null,
  };
}

/** Single-slot token guard so canceled or superseded async actions never restart or commit. */
export interface PendingGuard {
  readonly settled: boolean;
  claim(): number;
  cancel(): void;
  settle(token: number): boolean;
}

export function createPendingGuard(initiallySettled = false): PendingGuard {
  let settled = initiallySettled;
  let token = 0;
  return {
    get settled() { return settled; },
    claim() { return ++token; },
    cancel() { settled = true; token += 1; },
    settle(id) {
      if (settled || id !== token) return false;
      settled = true;
      return true;
    },
  };
}

export function hasSavedContext(saved: PersistedContext): boolean {
  return Boolean(saved.targetId || saved.selectionId || saved.interfaceId || saved.edgeRef || saved.relationshipContext);
}

export function needsExploreRestoreLookup(
  tree: ArchitectureTree,
  saved: Pick<PersistedContext, "targetId" | "selectionId">,
): boolean {
  if (tree.loadedParents === undefined) return false;
  const unloaded = (id: string | null | undefined) =>
    Boolean(id && id !== system.id && id !== tree.root.id && !tree.items.has(id));
  return unloaded(saved.targetId) || unloaded(saved.selectionId);
}

export function restoreDesignSnapshot(
  tree: ArchitectureTree,
  target: StudioItem,
  saved: PersistedContext,
  fallbackView: UmlView,
  selection: StudioItem | null,
): ReconciledDesign {
  return reconcileDesignState({
    tree, target, scope: tree.chain(target.id), view: saved.view ?? fallbackView,
    selection, interfaceId: saved.interfaceId ?? null,
    edge: saved.edgeRef ? {
      id: saved.edgeRef.id, source: saved.edgeRef.source, target: saved.edgeRef.target,
      kind: saved.edgeRef.kind, resolution: "declared", scope_class: "internal", origin: "declared", drawn: true,
    } : null,
    designScope: null,
  });
}

export interface ResolvedExploreRestore {
  readonly target: StudioItem;
  readonly selection: StudioItem | null;
  readonly notice: string | null;
}

/** Resolve persisted Explore target/selection against a lazy tree without falling back for unloaded branches. */
export async function resolveExploreRestore(
  tree: ArchitectureTree,
  saved: Pick<PersistedContext, "targetId" | "selectionId">,
  snapshotId: string | null,
  lookup: (id: string, snapshot?: string | null) => Promise<StudioItem | undefined>,
): Promise<ResolvedExploreRestore> {
  const notices: string[] = [];
  async function find(id: string | null | undefined, label: string): Promise<StudioItem | null> {
    if (!id) return null;
    if (id === system.id || id === tree.root.id) return tree.root;
    const loaded = tree.items.get(id);
    if (loaded) return loaded;
    if (tree.loadedParents === undefined) return null;
    try {
      const found = await lookup(id, snapshotId);
      return found ?? null;
    } catch {
      notices.push(`Could not restore saved ${label}; showing ${itemName(tree.root)}.`);
      return null;
    }
  }
  const target = (await find(saved.targetId, "scope")) ?? tree.root;
  const selection = await find(saved.selectionId, "selection");
  return { target, selection, notice: notices.length > 0 ? notices.join(" ") : null };
}

export interface ReconciledExplore {
  readonly selection: StudioItem | null;
  readonly edge: MapEdge | null;
  readonly bundle: EdgeBundle | null;
  readonly entity: DeclaredEntity | null;
  readonly notice: string | null;
}

export type RescanSelectionLookup = { readonly status: "found"; readonly item: StudioItem } | { readonly status: "missing" | "unknown" };

/** Look up a deep Explore selection missing from a lazy tree before reporting it removed on rescan. */
export async function resolveRescanSelection(
  selection: StudioItem | null, response: MapResponse, tree: ArchitectureTree | null,
  snapshot: string, lookup: (id: string, snapshot?: string | null) => Promise<StudioItem | undefined>,
): Promise<RescanSelectionLookup | null> {
  if (!selection || !tree || tree.loadedParents === undefined || tree.items.has(selection.id)) return null;
  if ([...response.items, ...response.groups, ...response.stubs, ...response.scope_chain].some(item => item.id === selection.id)) return null;
  try {
    const found = await lookup(selection.id, snapshot);
    return found ? { status: "found", item: found } : { status: "missing" };
  } catch { return { status: "unknown" }; }
}

/** Keep a lookup result only for the selection it checked; mark a changed selection unknown. */
export function rescanLookupFor(selection: StudioItem | null, checked: StudioItem | null, resolved: RescanSelectionLookup | null): RescanSelectionLookup | null {
  return selection?.id === checked?.id ? resolved : { status: "unknown" };
}

// Reconcile Explore mode selection after a source rescan without losing valid context (UX-01).
export function reconcileExploreState(input: {
  response: MapResponse;
  tree: ArchitectureTree | null;
  scope: readonly StudioItem[];
  selection: StudioItem | null;
  edge: MapEdge | null;
  bundle: EdgeBundle | null;
  entity: DeclaredEntity | null;
  resolvedSelection?: RescanSelectionLookup | null;
}): ReconciledExplore {
  const { response, tree, scope, selection, edge, bundle, entity, resolvedSelection } = input;
  const known = [...response.items, ...response.groups, ...response.stubs, ...response.scope_chain];
  const byId = new Map(known.map(item => [item.id, item]));
  const owner = response.scope_chain.at(-1) ?? scope.at(-1) ?? system;
  const notices: string[] = [];

  let nextSelection = selection;
  if (selection) {
    const refreshed = byId.get(selection.id) ?? tree?.items.get(selection.id) ??
      (resolvedSelection?.status === "found" && resolvedSelection.item.id === selection.id
        ? resolvedSelection.item : undefined);
    if (refreshed) {
      nextSelection = refreshed;
    } else if (resolvedSelection?.status === "unknown") {
      notices.push(`Could not verify whether ${itemName(selection)} still exists after rescan.`);
    } else {
      const fallback = nearestValidParent(selection, scope, tree, owner);
      nextSelection = fallback.id === system.id ? null : fallback;
      notices.push(`Element ${itemName(selection)} no longer exists after rescan; showing ${itemName(fallback)}.`);
    }
  }

  let nextEdge = edge;
  if (edge) {
    const refreshed = response.edges.find(
      e => e.id === edge.id || (e.source === edge.source && e.target === edge.target && e.kind === edge.kind),
    );
    if (refreshed) {
      nextEdge = refreshed;
    } else {
      const fallback = byId.get(edge.source) ?? owner;
      nextEdge = null;
      if (!nextSelection && fallback.id !== system.id) nextSelection = fallback;
      notices.push(`Relation ${edge.source_name ?? edge.source} → ${edge.target_name ?? edge.target ?? "target"} was removed; showing ${itemName(fallback)}.`);
    }
  }

  let nextBundle = bundle;
  if (bundle) {
    const kinds = new Set(bundle.relations.map(relation => relation.kind));
    const matching = response.edges.filter(e =>
      kinds.has(e.kind) && e.origin === bundle.origin && e.source === bundle.source.id && e.target === bundle.target.id &&
      (bundle.kind !== "imports" || (e.drawn && e.scope_class === "internal")),
    );
    if (matching.length > 0) {
      nextBundle = { ...bundle, relations: matching };
    } else {
      nextBundle = null;
      const fallback = byId.get(bundle.source.id) ?? owner;
      if (!nextSelection && fallback.id !== system.id) nextSelection = fallback;
      notices.push(`Bundled relation ${itemName(bundle.source)} → ${itemName(bundle.target)} was removed; showing ${itemName(fallback)}.`);
    }
  }

  let nextEntity = entity;
  if (entity) {
    const refreshed = response.declared_uml?.entities?.find(e => e.id === entity.id);
    if (refreshed) {
      nextEntity = refreshed;
    } else {
      nextEntity = null;
      notices.push(`Declared entity ${entity.qualified_name} was removed.`);
    }
  }

  return {
    selection: nextSelection,
    edge: nextEdge,
    bundle: nextBundle,
    entity: nextEntity,
    notice: notices.length > 0 ? notices.join(" ") : null,
  };
}
