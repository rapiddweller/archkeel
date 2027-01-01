// Generated from studio-map-page.schema.json. Do not edit. Tracked; `make studio-ui-generate` rewrites it.

/**
 * This interface was referenced by `MapResponse`'s JSON-Schema
 * via the `definition` "MapNode".
 */
export type MapNode = MapItem | MapSymbol;
/**
 * This interface was referenced by `MapResponse`'s JSON-Schema
 * via the `definition` "ScopeClass".
 */
export type ScopeClass = "internal" | "boundary" | "external" | "untargeted";
/**
 * This interface was referenced by `MapResponse`'s JSON-Schema
 * via the `definition` "RelationOrigin".
 */
export type RelationOrigin = "declared" | "observed_static" | "runtime_observed" | "unknown";

/**
 * The reply of GET /api/v1/map. The authority for Studio and for the Python Shared Query. A key in `required` is always present. A type with `null` may hold null. A key outside `required` may be absent. A key that no property names is refused.
 */
export interface MapResponse {
  snapshot: string;
  parent: string;
  view: string;
  items: MapNode[];
  groups: MapNode[];
  scope_chain: MapNode[];
  stubs: MapNode[];
  edges: MapEdge[];
  scope_counts: {
    internal: ScopeCounts;
    boundary: ScopeCounts;
    external: ScopeCounts;
    untargeted: ScopeCounts;
  };
  next_cursor: string | null;
  total: number | null;
  group_total: number;
  stub_total: number;
  edge_total: number;
  scope_complete: boolean;
  coverage: MapCoverage | null;
  module_overview: boolean;
  module_total: number | null;
  scope_truncated?: boolean;
  coarse?: boolean;
  declared_uml?: DeclaredUml;
  declared_hold?: DeclaredHold[];
}
/**
 * This interface was referenced by `MapResponse`'s JSON-Schema
 * via the `definition` "MapItem".
 */
export interface MapItem {
  id: string;
  name: string;
  kind: "system" | "part" | "component" | "module" | "directory" | "layer" | "file_group";
  parent: string;
  part_ownership?: string;
  display_name?: string;
  public?: string[];
  public_names?: {
    identity: string;
    display_name: string;
  }[];
  responsibilities?: string[];
  forbidden_responsibilities?: string[];
  path?: string | null;
  contract_path?: string;
  layer?: string | null;
  layer_group?: string;
  layer_rank?: number;
  planned?: boolean | string[] | null;
  is_planned?: boolean;
  source?: string | null;
  owner?: string;
  module_count?: number | null;
  direct_module_count?: number | null;
  direct_child_count?: number | null;
  recorded_calls?: number | null;
  unresolved_calls?: number | null;
  collapsed?: boolean;
  open_target?: "map" | "source";
  has_children?: boolean;
  system_part?: boolean;
  part?: string | null;
  language?: string | null;
  languages?: string[];
  language_unknown?: boolean;
  stub?: boolean;
  context?: MapItem[];
  physical_lines?: MapMetric;
  import_targets?: MapMetric;
  declared_interfaces?: MapMetric;
}
/**
 * This interface was referenced by `MapResponse`'s JSON-Schema
 * via the `definition` "MapMetric".
 */
export interface MapMetric {
  count: number;
  level: "normal" | "warning" | "high" | "critical" | "unknown";
  lower_bound: boolean;
}
/**
 * This interface was referenced by `MapResponse`'s JSON-Schema
 * via the `definition` "MapSymbol".
 */
export interface MapSymbol {
  id: string;
  name: string;
  kind: string;
  parent: string;
  display_name?: string;
  qualified_name?: string;
  module?: string | null;
  part?: string | null;
  language?: string | null;
  source?: string | null;
  fact_id?: string;
  has_children?: boolean;
  open_target?: "map" | "source";
  recorded_calls?: number | null;
  unresolved_calls?: number | null;
  visibility_detail?: {
    kind: string;
    basis: string;
    spelling: string | null;
  };
  class_kind?: string;
  enum_members?: string[];
  property_names?: string[];
  method_kind?: string | null;
  decorators?: string[];
  annotation?: string | null;
  returns?: string | null;
  returns_shape?: {
    shape: string;
    [k: string]: unknown;
  };
  returns_error_index?: number;
  signature_complete?: boolean;
  parameters?: {
    name: string;
    annotation?: string | null;
    shape?: {
      shape: string;
      [k: string]: unknown;
    };
    [k: string]: unknown;
  }[];
  attributes?: {
    [k: string]: unknown;
  }[];
  member_inventories?: {
    [k: string]: unknown;
  }[];
  evidence_ids?: string[];
  declaration_evidence?: {
    path: string;
    line: number;
    evidence_id?: string;
    reference?: string;
    [k: string]: unknown;
  }[];
  [k: string]: unknown;
}
/**
 * This interface was referenced by `MapResponse`'s JSON-Schema
 * via the `definition` "MapEdge".
 */
export interface MapEdge {
  id: string;
  source: string;
  target: string | null;
  kind: string;
  resolution: string;
  scope_class: ScopeClass;
  origin: RelationOrigin;
  drawn: boolean;
  relation_id?: string;
  aggregate_id?: string;
  aggregate?: boolean;
  count?: number;
  source_name?: string | null;
  target_name?: string | null;
  evidence?: {
    path: string;
    line: number;
    role?: string;
    reference?: string | null;
    evidence_id?: string;
    end_line?: number;
    column?: number;
    part?: string | null;
  }[];
  evidence_total?: number;
  evidence_ids?: string[];
  rationale?: string;
  through?: string[];
  granted_operations?: string[];
  type_bindings?: string[];
  reason?: string | null;
  title?: string;
  expression?: string;
  evidence_class?: string;
  fact_id?: string;
  declaration?: string;
  binding?: string;
  binding_import_id?: string | null;
  reexport_chain?: string[];
  route_complete?: boolean;
  published_as?: string;
  candidate_count?: number | null;
  candidates_truncated?: boolean;
  schema?: string;
  provenance?:
    | "observed"
    | {
        kind: "declared";
        document: string;
        contract_digest: string;
        declaration_id: string;
      };
  source_file?:
    | {
        kind: "observed";
        id: string;
      }
    | {
        kind: "not_observed" | "ambiguous";
      };
}
/**
 * This interface was referenced by `MapResponse`'s JSON-Schema
 * via the `definition` "ScopeCounts".
 */
export interface ScopeCounts {
  drawn: number;
  underlying: number;
  not_drawn: number;
}
/**
 * This interface was referenced by `MapResponse`'s JSON-Schema
 * via the `definition` "MapCoverage".
 */
export interface MapCoverage {
  complete?: boolean | null;
  truncated?: boolean | null;
  observed_only?: boolean | null;
  call_coverage_partial?: boolean;
  call_coverage_limitations?: string[];
  total?: {
    [k: string]: number | null;
  } | null;
  gaps?: string[] | null;
  verdict?: string | null;
  external_imports?: {
    total: number;
    packages: string[];
  };
  parts?: {
    part?: string | null;
    language?: string | null;
    files_indexed?: number | null;
    files_with_symbols?: number | null;
    files_with_calls?: number | null;
    facts?: {
      [k: string]: number | null;
    };
    entry_points?: {
      entries: {
        kind: string;
        basis: "declared" | "observed" | "cargo_target";
        name: string;
        target: string | null;
        evidence: {
          path: string;
          key: string | null;
        };
      }[];
      unread: string[];
    } | null;
    [k: string]: unknown;
  }[];
}
/**
 * This interface was referenced by `MapResponse`'s JSON-Schema
 * via the `definition` "DeclaredUml".
 */
export interface DeclaredUml {
  schema_version: string;
  /**
   * Items: Open: the projection is the contract's own record, and the contract grammar allows more keys than these (for example modifiers, evidence_ids, expression, through). Only the keys that Studio reads are typed.
   */
  entities?: {
    id: string;
    kind: string;
    qualified_name: string;
    presence?: string | null;
    parent_id?: string | null;
    annotation?: string | null;
    visibility?: {
      kind?: string | null;
      basis?: string;
      spelling?: string | null;
    } | null;
    signature?: {
      parameters?: {
        name: string;
        annotation?: string | null;
        kind?: string;
        default?: string | null;
        default_known?: boolean;
      }[];
      returns?: string | null;
    } | null;
    provenance?: string[];
    language?: string;
    responsibilities?: string[];
    [k: string]: unknown;
  }[];
  /**
   * Items: Open: the projection is the contract's own record, and the contract grammar allows more keys than these (for example modifiers, evidence_ids, expression, through). Only the keys that Studio reads are typed.
   */
  relationships?: {
    id: string;
    kind: string;
    source_id: string;
    target_id?: string | null;
    provenance?: string[];
    [k: string]: unknown;
  }[];
  scopes?: {
    scope_id: string;
    mode: string;
    rationale: string;
    provenance: string[];
    entity_kinds?: string[];
    relationship_kinds?: string[];
  }[];
}
/**
 * A marker-6 declaration that this build reads but cannot check yet (AD-3405). A verdict must not rest on it.
 *
 * This interface was referenced by `MapResponse`'s JSON-Schema
 * via the `definition` "DeclaredHold".
 */
export interface DeclaredHold {
  capability: string;
  component: string;
  field: string;
  item: string;
}
