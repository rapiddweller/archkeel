import type { DeclaredUml, MapCoverage, MapMetric, MapEdge as GeneratedMapEdge, MapResponse as GeneratedMapResponse, RelationOrigin } from "./map-page.js";
import type { NavigationBinding } from "./navigation-binding.js";
import type { TypeShape } from "./type-shape.js";

export type JsonValue = string | number | boolean | null | readonly JsonValue[] | { readonly [key: string]: JsonValue };

export interface DeclarationSite {
  path: string; line: number; evidence_id: string; reference: string;
}

export interface StudioField {
  name?: string; annotation?: string | null; declaration_evidence?: DeclarationSite[];
}

export interface StudioItem {
  part?: string | null;
  system_part?: boolean;
  id: string;
  name: string;
  kind: string;
  parent?: string | null;
  module?: string | null;
  path?: string | null;
  source?: string | null;
  display_name?: string;
  language?: string | null;
  languages?: string[];
  language_unknown?: boolean;
  // Planned public names of a declared but unbuilt component; `is_planned` marks the component.
  planned?: boolean | string[] | null;
  is_planned?: boolean;
  layer?: string | null;
  layer_group?: string;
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
  direct_module_count?: number | null;
  direct_child_count?: number | null;
  physical_lines?: MapMetric;
  import_targets?: MapMetric;
  declared_interfaces?: MapMetric;
  recorded_calls?: number | null;
  unresolved_calls?: number | null;
  property_names?: string[];
  member_coverage?: Record<string, string>;
  member_inventories?: { kind?: string; status?: string; reason?: string | null; definition_ids?: string[] }[];
  members_complete?: boolean;
  annotation?: string | null;
  visibility_detail?: { kind: string; basis: string; spelling: string | null };
  class_kind?: string;
  enum_members?: string[];
  parameters?: { name: string; annotation?: string | null; shape?: TypeShape }[];
  signature_complete?: boolean;
  returns?: string | null;
  returns_shape?: TypeShape;
  returns_error_index?: number;
  evidence_ids?: string[];
  declaration_evidence?: DeclarationSite[];
  attributes?: StudioField[];
  open_target?: "map" | "source";
}

// Use the label of the source language only when the collector published the classifier.
export function classifierLabel(item: StudioItem): string {
  if (item.kind === "static_constant") return "static constant";
  if (item.class_kind === "protocol") {
    if (item.language === "typescript") return "interface";
    if (item.language === "rust") return "trait";
  }
  if (item.language === "rust" && item.class_kind === "class") return "struct";
  const kind = item.class_kind ?? item.kind;
  return kind === "type_alias" ? "type alias" : kind;
}

export function memberInventory(item: StudioItem, kind: "attribute" | "method") {
  const rows = item.member_inventories?.filter(row => row.kind === kind);
  return rows?.length === 1 ? rows[0] : undefined;
}

export function inventoryStatus(row: ReturnType<typeof memberInventory>) {
  return row?.status === "complete" || row?.status === "partial" ? row.status : "UNKNOWN";
}

// The native store publishes these relation values. The API rejects values outside this vocabulary.
export type RelationKind =
  "requires" | "interface" | "import" | "import_site" | "call" | "source_call" | "inferred_receiver";
export type Resolution =
  | "resolved" | "partially_resolved" | "unresolved" | "unknown" | "decided"
  | "local" | "external" | "builtin" | "candidate" | "declared" | "source_candidate";

export interface StudioEdge {
  id: string;
  fact_id?: string;
  source: string;
  target: string | null;
  source_name?: string | null;
  target_name?: string | null;
  source_display_name?: string | null;
  target_display_name?: string | null;
  kind: RelationKind;
  resolution: Resolution;
  declaration_target?: { id: string; name: string };
  title?: string;
  symbol?: string | null;
  expression?: string;
  provenance?: "observed" | { kind: "declared"; document: string; contract_digest: string; declaration_id: string };
  evidence_class?: string;
  source_file?: { kind: "observed"; id: string } | { kind: "not_observed" | "ambiguous" };
  binding_import_id?: string | null;
  binding?: string | NavigationBinding;
  trust?: "linked" | "unverified";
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
  granted_operations?: string[];
  type_bindings?: string[];
  schema?: string;
  aggregate?: boolean;
  aggregate_id?: string;
  count?: number;
  evidence?: { path: string; line: number; role?: string; reference?: string | null }[];
  evidence_total?: number;
  evidence_ids?: string[];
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
  system_id?: string | null;
  system_name?: string | null;
}

export interface StudioArtifact {
  kind: ArtifactKind;
  /** Why this session shows a Discovery. The server writes the text. */
  noVerdictReason?: string;
  contract_revision?: string;
  /** Absent when the server publishes none. */
  identity?: StudioIdentity;
}

// The map reply types come from `schema/studio-map-page.schema.json` (AD-3419). Nothing here restates them.
export type { DeclaredUml, RelationOrigin };
// The schema leaves the symbol record open (AD-3419 point 5), so `StudioItem` keeps the checked `TypeShape` fields.
export type MapResponse = Omit<GeneratedMapResponse, "items" | "groups" | "scope_chain" | "stubs" | "edges"> & {
  items: StudioItem[];
  groups: StudioItem[];
  scope_chain: StudioItem[];
  stubs: StudioItem[];
  edges: MapEdge[];
};
export type StudioCoverage = MapCoverage;
// The schema types `kind` and `resolution` as strings; the client check in `studio-api.ts` narrows them to the vocabulary.
export type MapEdge = Omit<GeneratedMapEdge, "kind" | "resolution"> & Pick<
  StudioEdge,
  "kind" | "resolution" | "source_display_name" | "target_display_name" | "granted_operations" | "type_bindings" | "declaration_target"
>;
export type DeclaredEntity = NonNullable<DeclaredUml["entities"]>[number];
export type DeclaredRelationship = NonNullable<DeclaredUml["relationships"]>[number];

export type DeclaredTypeKind = "alias" | "external" | "opaque" | "record" | "enumeration";

export interface TypeKindExplanation {
  readonly title: string;
  readonly summary: string;
}

// Single source of truth for concise plain-language explanations of declared contract type kinds (UX-05).
export const TYPE_KIND_EXPLANATIONS: Readonly<Record<DeclaredTypeKind, TypeKindExplanation>> = {
  alias: {
    title: "Alias",
    summary: "A grant for this binding gives no access to the target or its members.",
  },
  external: {
    title: "External",
    summary: "The signature refers to a type outside the project. This declaration grants no access.",
  },
  opaque: {
    title: "Opaque",
    summary: "Nominal/encapsulated type whose internal fields stay hidden across component boundaries.",
  },
  record: {
    title: "Record",
    summary: "Structured value/DTO type whose named fields are part of the public boundary contract.",
  },
  enumeration: {
    title: "Enumeration",
    summary: "Closed finite set of named variants or cases.",
  },
};

export function typeKindExplanation(kind: string): TypeKindExplanation | null {
  const normalized = kind.toLowerCase();
  if (normalized === "alias" || normalized === "external" || normalized === "opaque" || normalized === "record" || normalized === "enumeration") {
    return TYPE_KIND_EXPLANATIONS[normalized];
  }
  return null;
}
