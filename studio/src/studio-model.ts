import type { TypeShape } from "./type-shape.js";

export interface StudioItem {
  system_part?: boolean;
  id: string;
  name: string;
  kind: string;
  parent?: string | null;
  module?: string | null;
  path?: string;
  source?: string | null;
  display_name?: string;
  language?: string | null;
  languages?: string[];
  language_unknown?: boolean;
  // Planned public names of a declared but unbuilt component; `is_planned` marks the component.
  planned?: boolean | string[] | null;
  is_planned?: boolean;
  layer?: string | null;
  layer_rank?: number;
  stub?: boolean;
  context?: StudioItem[];
  has_children?: boolean;
  responsibilities?: string[];
  forbidden_responsibilities?: string[];
  public?: string[];
  public_names?: { identity: string; display_name: string }[];
  collapsed?: boolean;
  // null means not measured: a Target has no source scan
  module_count?: number | null;
  recorded_calls?: number | null;
  unresolved_calls?: number | null;
  property_names?: string[];
  member_coverage?: Record<string, string>;
  members_complete?: boolean;
  annotation?: string;
  visibility_detail?: { kind: string; basis: string; spelling: string | null };
  class_kind?: string;
  enum_members?: string[];
  parameters?: { name: string; annotation?: string | null; shape?: TypeShape }[];
  signature_complete?: boolean;
  returns?: string | null;
  returns_shape?: TypeShape;
  returns_error_index?: number;
  evidence_ids?: string[];
  declaration_evidence?: { path: string; line: number; evidence_id: string; reference: string }[];
  open_target?: "map" | "source";
}

// The relation kinds and resolutions that the publisher writes (`native/facts/src/vocab.rs` Status, `explorer.rs`
// import resolutions, `explorer_queries.py` kinds). `studio-api.ts` refuses any other value.
export type RelationKind =
  "requires" | "interface" | "import" | "import_site" | "call" | "source_call" | "inferred_receiver";
export type Resolution =
  | "resolved" | "partially_resolved" | "unresolved" | "unknown" | "decided"
  | "local" | "external" | "builtin" | "candidate" | "declared";

export interface StudioEdge {
  id: string;
  fact_id?: string;
  source: string;
  target: string | null;
  source_name?: string | null;
  target_name?: string | null;
  kind: RelationKind;
  resolution: Resolution;
  title?: string;
  expression?: string;
  provenance?: "observed" | { kind: "declared"; document: string; contract_digest: string; declaration_id: string };
  evidence_class?: string;
  source_file?: { kind: "observed"; id: string } | { kind: "not_observed" | "ambiguous" };
  binding_import_id?: string | null;
  binding?: string;
  reexport_chain?: string[];
  route_complete?: boolean;
  published_as?: string;
  candidate_count?: number | null;
  candidates_truncated?: boolean;
  declaration?: string;
  // The server sends null for a relation that needs no reason, such as a resolved call.
  reason?: string | null;
  rationale?: string;
  through?: string[];
  schema?: string;
  aggregate?: boolean;
  aggregate_id?: string;
  count?: number;
  evidence?: { path: string; line: number; role?: string; reference?: string | null }[];
  evidence_total?: number;
  evidence_ids?: string[];
}

interface StudioEntryPoint {
  kind: string;
  basis: "declared" | "observed";
  name: string;
  target: string | null;
  evidence: { path: string; key: string | null };
}

export interface StudioCoverage {
  parts?: { part?: string | null; language?: string | null; files_indexed?: number | null; files_with_symbols?: number | null; facts?: { calls?: number | null }; files_with_calls?: number | null; entry_points?: { entries: StudioEntryPoint[]; unread: string[] } | null }[];
  total?: Record<string, number> | null;
  observed_only?: boolean | null;
  truncated?: boolean | null;
  complete?: boolean | null;
  external_imports?: { total: number; packages: string[] };
}

export interface Point {
  x: number;
  y: number;
}

// Where a person moved cards, for each drawn page: the page key, then the card id. The Workspace owns it.
export type CardPositions = ReadonlyMap<string, ReadonlyMap<string, Point>>;

export type ArtifactKind = "target" | "discovery" | "verification";
/** The identity that the core measured for the snapshot, as the overview publishes it (AD-3418). A value is null when the frame does not state it. */
export interface StudioIdentity {
  git_head: string | null;
  dirty: boolean | null;
  parts: { part: string | null; git_head: string | null; dirty: boolean | null; source_digest: string | null }[];
  contract_digest: string | null;
  contract_revision: string | null;
}

export interface StudioArtifact {
  kind: ArtifactKind;
  contract_revision?: string;
  /** Absent when the server publishes none. */
  identity?: StudioIdentity;
}

type ScopeClass = "internal" | "boundary" | "external" | "untargeted";
export type RelationOrigin = "declared" | "observed_static" | "runtime_observed" | "unknown";
export type MapEdge = StudioEdge & { scope_class: ScopeClass; origin: RelationOrigin; drawn: boolean };
interface ScopeCounts {
  drawn: number;
  underlying: number;
  not_drawn: number;
}

export interface MapResponse {
  snapshot: string;
  parent: string;
  view: string;
  items: StudioItem[];
  groups: StudioItem[];
  scope_chain: StudioItem[];
  stubs: StudioItem[];
  edges: MapEdge[];
  scope_counts: Record<ScopeClass, ScopeCounts>;
  next_cursor: string | null;
  total: number | null;
  group_total: number;
  stub_total: number;
  edge_total: number;
  scope_complete: boolean;
  coverage?: StudioCoverage | null;
  module_overview?: boolean;
  module_total?: number | null;
  scope_truncated?: boolean;
  declared_uml?: DeclaredUml | null;
}

export interface DeclaredUml {
  entities?: DeclaredEntity[];
  relationships?: DeclaredRelationship[];
}

export interface DeclaredEntity {
  id: string;
  kind: string;
  qualified_name: string;
  // `planned` marks a declared entity that the source does not hold yet.
  presence?: string | null;
  parent_id?: string | null;
  annotation?: string | null;
  visibility?: { kind?: string | null; basis?: string; spelling?: string | null } | null;
  signature?: {
    parameters?: { name: string; annotation?: string | null; kind?: string; default?: string | null; default_known?: boolean }[];
    returns?: string | null;
  } | null;
  provenance?: string[];
}

export interface DeclaredRelationship {
  id: string;
  kind: string;
  source_id: string;
  target_id?: string | null;
  provenance?: string[];
}
