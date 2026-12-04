export interface StudioItem {
  system_part?: boolean;
  id: string;
  name: string;
  kind: string;
  parent?: string | null;
  path?: string;
  source?: string;
  display_name?: string;
  language?: string;
  responsibilities?: string[];
  public?: string[];
  collapsed?: boolean;
  module_count?: number;
  recorded_calls?: number;
  unresolved_calls?: number;
  property_names?: string[];
  member_coverage?: Record<string, string>;
  members_complete?: boolean;
  annotation?: string;
  open_target?: "map" | "source";
}

export interface StudioEdge {
  id: string;
  fact_id?: string;
  source: string;
  target: string | null;
  source_name?: string | null;
  target_name?: string | null;
  kind: string;
  resolution: string;
  title?: string;
  expression?: string;
  provenance?: "observed";
  evidence_class?: string;
  source_file?: { kind: "observed"; id: string } | { kind: "not_observed" | "ambiguous" };
  binding_import_id?: string | null;
  candidate_count?: number | null;
  candidates_truncated?: boolean;
  declaration?: string;
  reason?: string;
  rationale?: string;
  schema?: string;
  aggregate?: boolean;
  aggregate_id?: string;
  count?: number;
  evidence?: { path: string; line: number; role?: string; reference?: string | null }[];
  evidence_total?: number;
}

export interface StudioEntryPoint {
  kind: string;
  basis: "declared" | "observed";
  name: string;
  target: string | null;
  evidence: { path: string; key: string | null };
}

export interface StudioCoverage {
  explorer_coverage?: { state: "unknown" };
  parts?: { part?: string; language?: string; explorer_state?: "not_requested" | "unsupported" | "partial" | "complete" | null; files_indexed?: number | null; files_with_symbols?: number | null; facts?: { calls?: number | null }; files_with_calls?: number | null; entry_points?: { entries: StudioEntryPoint[]; unread: string[] } | null }[];
  total?: Record<string, number>;
  observed_only?: boolean;
  truncated?: boolean;
  complete?: boolean;
  external_imports?: { total: number; packages: string[] };
}

export interface MapResponse {
  parent: string;
  items: StudioItem[];
  groups: StudioItem[];
  edges: StudioEdge[];
  next_cursor: string | null;
  coverage?: StudioCoverage;
  module_overview?: boolean;
  module_total?: number | null;
  scope_truncated?: boolean;
  edges_truncated?: boolean;
}
