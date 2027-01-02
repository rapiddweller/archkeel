import type { fetchVerification } from "../api/studio-api.js";
import type { DesignScope, UmlView } from "../design-model/contracts.js";
import type { ReviewFinding, ReviewResponse } from "../model/review-model.js";
import type {
  ArtifactKind, CardPositions, DeclaredEntity, MapEdge, MapResponse, Point, RelationKind, RelationOrigin, StudioItem,
} from "../model/studio-model.js";

type VerificationPage = Awaited<ReturnType<typeof fetchVerification>>;
type Verification = NonNullable<VerificationPage["verification"]>;
export type VerificationRows = Pick<Verification, "findings" | "gaps" | "unknown" | "premises" | "rules" | "coverage" | "access_causes"> & { targetHolds?: NonNullable<VerificationPage["target_holds"]>["items"] };

export interface VerificationState {
  head: VerificationPage | null;
  rows: VerificationRows;
  nextCursor: string | null;
  previous: VerificationPage | null;
  error: string | null;
  loadMore(): void;
  retry(): void;
}

export interface ArchitectureTree {
  snapshot?: string;
  root: StudioItem;
  items: ReadonlyMap<string, StudioItem>;
  children: ReadonlyMap<string, readonly StudioItem[]>;
  chain(id: string): StudioItem[];
  /** Parents whose component children finished loading for `snapshot`. Omitted on complete trees. */
  loadedParents?: ReadonlySet<string>;
  /** Parents currently fetching component children for `snapshot`. */
  loadingParents?: ReadonlySet<string>;
  /** Per-parent fetch errors, kept separate from empty loaded parents. */
  failedParents?: ReadonlyMap<string, string>;
}

// One facet selects published relation kinds. It never computes a relation.
export type FacetId = "structure" | "declared" | "imports" | "calls" | "interfaces";
export type DiagramOrientation = "auto" | "lr" | "tb";

export interface DiagramViewPrefs {
  readonly orientation: DiagramOrientation;
  readonly search: string;
  readonly collapsedGroups: readonly string[];
  readonly expandedLayers: readonly string[];
}

export interface ScopeExpansion {
  readonly expanded: readonly string[];
  readonly loading: readonly string[];
  readonly errors: Readonly<Record<string, string>>;
  expand(item: StudioItem): void;
  collapse(id: string): void;
  collapseAll(): void;
  restore(ids: readonly string[]): void;
}

export interface ExploreViewControl {
  readonly prefs: DiagramViewPrefs;
  readonly viewportRestoreKey: number;
  readonly restoredViewport: { x: number; y: number; zoom: number } | null;
  readonly restoreFocusToken: number;
  readonly restoredFocusTarget: string | null;
  updatePrefs(updater: DiagramViewPrefs | ((prev: DiagramViewPrefs) => DiagramViewPrefs)): void;
  recordFocusTarget(target: string | null): void;
}
export type StudioMode = "explore" | "design";
export type ScopeDepth = "direct" | "descendants";
export type DescendantsState =
  | { readonly status: "ready"; readonly items: readonly StudioItem[] }
  | { readonly status: "loading" }
  | { readonly status: "error"; readonly error: string; retry(): void };
export type NeighborFocus = "all" | "both" | "in" | "out";

// Addressable directional relationship identity preserved across Explore facets, Design, and Verification.
export interface RelationshipContext {
  readonly focus?: { snapshot: string; finding: ReviewFinding };
  readonly sourceId: string;
  readonly targetId: string | null;
  readonly sourceComponentId: string | null;
  readonly targetComponentId: string | null;
  readonly consumer: string;
  readonly provider: string;
  readonly relationId?: string | null;
  readonly kind?: RelationKind | null;
  readonly scopeId?: string | null;
}

export type RelationshipSelection =
  | { consumer: string; provider: string; finding?: never; snapshot?: never }
  | (NonNullable<RelationshipContext["focus"]> & { consumer?: never; provider?: never })
  | (NonNullable<RelationshipContext["focus"]> & { consumer: string; provider: string });

export interface InterfaceAccessScope {
  provider: string;
  consumer: string | null;
  snapshot: string;
  revision: string;
}

export interface ReviewState {
  showImports(only: boolean): void;
  readonly status: "idle" | "loading" | "ready" | "error";
  readonly data: ReviewResponse | null;
  readonly error: string | null;
  loadMore(): void;
  retry(): void;
}

// A bundle draws many published relations as one line between two groups. It never replaces them:
// `relations` holds the published edges unchanged, so the Inspector can show each one with its evidence.
export interface EdgeBundle {
  source: StudioItem;
  target: StudioItem;
  kind: string;
  origin: RelationOrigin;
  relations: readonly MapEdge[];
}

// The published Target scope for the UML views, with the contract nodes and `requires` relations that the
// Workspace requested for it.
export interface DesignData {
  providers: readonly { item: StudioItem; names: readonly string[] }[];
  interfaceNotice: string | null;
  scope: DesignScope | null;
  /** Dependencies with an end that the published tree lacks. */
  dropped: number;
  loading: boolean;
  error: string | null;
  contractError: string | null;
  /** The contract tree as one JSON text, or null when the artifact does not publish all nodes. */
  exported: string | null;
  exportRefusal: string;
  retry(): void;
}

export type VerdictKey = "PASS" | "CONDITIONAL_PASS" | "UNKNOWN" | "FAIL";

// Published verification summary for the active snapshot, shown prominently across Explore and Design.
// Values come straight from the published verification query and overview identity; nothing is inferred or counted.
export interface VerificationSummary {
  status: VerdictKey;
  kind: "current" | "historical" | "discovery";
  freshness: "fresh" | "stale" | "unknown";
  scope: string;
  parts: readonly string[];
  contractRevision: string | null;
  contractChanged: boolean;
  rescanning: boolean;
  snapshot: string;
  counts: Readonly<Record<VerdictKey, number>>;
  declaredRulesCount: number | null;
  builtinChecksCount: number | null;
  evaluatedRulesCount: number | null;
  findingsCount: number;
  gapsCount: number;
}

// The Workspace owns navigation state and the request order. It has no DOM and no layout.
export interface Workspace {
  artifact: ArtifactKind;
  revision: string | undefined;
  verificationSummary: VerificationSummary | null;
  verification: VerificationState;
  mode: StudioMode;
  depth: ScopeDepth;
  descendants?: DescendantsState;
  view: UmlView;
  tree: ArchitectureTree | null;
  treeError: string | null;
  /** Scope chain from the system down to the current scope. */
  scope: readonly StudioItem[];
  response: MapResponse | null;
  status: "loading" | "ready" | "error";
  error: string | null;
  levels: { kind: "component"; modules: number; components: number; files: boolean; showFiles(value: boolean): void }
    | { kind: "discovery"; files: boolean; inventory: MapResponse | null; loading: boolean; error: string | null;
        load(): void; focus: string | null; focusFile(id: string | null): void } | null;
  facet: FacetId;
  hideTests: boolean;
  scopeExpansion: ScopeExpansion;
  /** Monotonic counter incremented on every workspace navigation or selection command. */
  navigationVersion(): number;
  restoreExplore(scope: readonly StudioItem[], selection: StudioItem | null, facet: FacetId, hideTests: boolean, files?: boolean): void;
  relationships: readonly { id: FacetId; label: string; count: number }[];
  selection: StudioItem | null;
  /** The selected interface, apart from `selection`. Only the Design mode sets it. */
  interfaceId: string | null;
  edge: MapEdge | null;
  bundle: EdgeBundle | null;
  /** Directional published relationship identity preserved across view and mode switches. */
  relationshipContext: RelationshipContext | null;
  matchesBundle: ((bundle: EdgeBundle) => boolean) | null;
  neighborFocus: NeighborFocus;
  neighborAnchor: StudioItem | null;
  neighborRefusal: string | null;
  review: ReviewState;
  /** A declared UML entity. It shares the one selection slot with `selection`, `edge` and `bundle`. */
  entity: DeclaredEntity | null;
  design: DesignData;
  positions: CardPositions;
  /** The item to return to after a type definition opened, while that definition is selected. */
  back: StudioItem | null;
  /** The Design interface view left when opening another component's diagram. */
  interfaceOrigin: { owner: StudioItem; interfaceId: string | null } | null;
  returnToInterface(): void;
  /** Why the last request to open an item failed, for the selected item. */
  revealError: string | null;
  /** Non-intrusive status message when a contract/source change reconciled or removed a prior selection. */
  reconciliationNotice: string | null;
  dismissReconciliationNotice(): void;
  open(item: StudioItem): void;
  /** Move the map to a search result: its own scope when it has one, else its owner with the result selected. */
  showResult(item: StudioItem): void;
  up(index: number): void;
  setFacet(facet: FacetId): void;
  setNeighborFocus(focus: NeighborFocus): void;
  setView(view: UmlView): void;
  setMode(mode: StudioMode): void;
  setDepth(depth: ScopeDepth): void;
  select(item: StudioItem | null): void;
  movePosition(page: string, card: string, point: Point): void;
  resetPositions(page?: string, persist?: boolean): void;
  getViewport(scopeKey: string): { x: number; y: number; zoom: number } | null;
  setViewport(scopeKey: string, viewport: { x: number; y: number; zoom: number }): void;
  clearViewport(scopeKey: string): void;
  /** Select the published definition with this id. The Workspace offers `goBack` afterwards. */
  openDefinition(id: string): void;
  /** Select the endpoint of a relation of the selected item. */
  openRelated(id: string): void;
  goBack(): void;
  selectInterface(id: string | null): void;
  selectEdge(edge: MapEdge | null): void;
  selectBundle(bundle: EdgeBundle | null): void;
  selectRelationship(input: RelationshipSelection): void;
  selectEntity(entity: DeclaredEntity | null): void;
  retry(): void;
  retryTree(): void;
  /** Lazily load direct component children for a tree parent in the active snapshot. */
  loadTreeChildren?(parentId: string): void;
}

// The Whiteboard draws one published map page. It never fetches and never decides a verdict.
export interface WhiteboardProps {
  presentation?: { mode: "diagram" | "list" | "folders"; change(mode: "diagram" | "list" | "folders"): void };
  levels: Workspace["levels"];
  depth?: ScopeDepth;
  descendants?: DescendantsState;
  response: MapResponse;
  artifact: ArtifactKind;
  facet: FacetId;
  selectedId: string | null;
  /** The selected relation. The Whiteboard marks its line and holds no copy of it. */
  edge: MapEdge | null;
  bundle: EdgeBundle | null;
  matchesBundle?: Workspace["matchesBundle"];
  neighborFocus?: NeighborFocus;
  neighborAnchor?: StudioItem | null;
  hideTests?: boolean;
  onIncludeTests?(): void;
  onNeighborFocusChange?(focus: NeighborFocus): void;
  entity: DeclaredEntity | null;
  onSelect(item: StudioItem | null): void;
  onSelectEntity(entity: DeclaredEntity | null): void;
  onOpen(item: StudioItem): void;
  onSelectEdge(edge: MapEdge): void;
  onSelectBundle(bundle: EdgeBundle): void;
  positions: CardPositions;
  onMove(page: string, card: string, point: Point): void;
  onResetPositions?(page?: string): void;
  scopeExpansion?: ScopeExpansion;
  exploreView?: ExploreViewControl;
  getViewport?(): { x: number; y: number; zoom: number } | null;
  viewportRestoreKey?: number;
  onViewportChange?(viewport: { x: number; y: number; zoom: number }): void;
}

// The Inspector explains one selection. It reads more evidence through the Architecture Client.
export interface InspectorProps {
  item: StudioItem | null;
  edge: MapEdge | null;
  bundle: EdgeBundle | null;
  relationshipContext?: RelationshipContext | null;
  review?: ReviewState;
  entity: DeclaredEntity | null;
  artifact: ArtifactKind;
  response: MapResponse;
  /** The item to return to after a type definition opened, or null. */
  backTo: StudioItem | null;
  revealError: string | null;
  onOpen(item: StudioItem): void;
  onSelect(item: StudioItem): void;
  onSelectEntity(entity: DeclaredEntity | null): void;
  onOpenDefinition(id: string): void;
  onOpenRelated(id: string): void;
  onBack(): void;
}
