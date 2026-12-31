import type { Located, VerificationFinding } from "../model/verification-model.js";
import { isCount, isRecord, isStringList } from "./studio-api-records.js";

type ComparisonLocation = Pick<Located, "path" | "line"> & {
  column?: number | null;
  end_line?: number | null;
};

type ComparisonExample = Pick<VerificationFinding, "rule" | "source" | "target"> & {
  id: string;
  location: ComparisonLocation | null;
  locations: readonly (ComparisonLocation | null)[];
  locations_count: number;
  evidence: readonly string[];
  changed?: boolean;
  changed_fields?: readonly string[];
  previous_values?: Record<string, unknown>;
  current_values?: Record<string, unknown>;
};

type ComparisonMatch = {
  previous_id: string;
  current_id: string;
  rule: string;
  source: string;
  target: string | null;
  cause: string;
  observed_binding?: string | null;
  contract_declaration?: string | null;
  previous_evidence: readonly string[];
  current_evidence: readonly string[];
  previous_location: ComparisonLocation | null;
  current_location: ComparisonLocation | null;
  previous_locations: readonly ComparisonLocation[];
  current_locations: readonly ComparisonLocation[];
  previous_locations_count: number;
  current_locations_count: number;
  location_changed: boolean;
  previous_enclosing_symbols: readonly string[];
  current_enclosing_symbols: readonly string[];
};

type ComparisonAmbiguous = {
  reason: string;
  reasons: readonly string[];
  rule: string;
  source: string;
  target: string | null;
  cause?: string | null;
  observed_binding?: string | null;
  old_count: number;
  new_count: number;
  extra_old: number;
  extra_new: number;
  old_ids: readonly string[];
  new_ids: readonly string[];
  old_locations: readonly (ComparisonLocation | null)[];
  new_locations: readonly (ComparisonLocation | null)[];
  previous_rule_status?: string | null;
  current_rule_status?: string | null;
  unknown_kind?: string | null;
  previous_rule_hold_count?: number;
  current_rule_hold_count?: number;
};

type AmbiguousSummary = {
  groups: number;
  old_only_groups: number;
  new_only_groups: number;
  both_sides_groups: number;
  old_only_findings: number;
  new_only_findings: number;
  both_sides_old_findings: number;
  both_sides_new_findings: number;
};

type ComparisonGroup<T> = {
  count: number;
  examples: readonly T[];
  truncated: boolean;
};

export type ComparisonResult =
  | { readonly status: "not_available"; readonly reason: string }
  | {
    readonly status: "available";
    readonly caution: string;
    readonly coverage_changed: boolean | null;
    readonly gaps_changed: boolean;
    readonly rule_holds_changed: boolean;
    readonly engine_changed: boolean | null;
    readonly contract_revision_changed: boolean;
    readonly unmatched_old_count: number;
    readonly unmatched_new_count: number;
    readonly persisting_changed_count: number;
    readonly ambiguous_summary: AmbiguousSummary;
    readonly newly_reported: ComparisonGroup<ComparisonExample>;
    readonly no_longer_reported: ComparisonGroup<ComparisonExample>;
    readonly persisting: ComparisonGroup<ComparisonExample>;
    readonly moved: ComparisonGroup<ComparisonMatch>;
    readonly id_changed: ComparisonGroup<ComparisonMatch>;
    readonly ambiguous_matches: ComparisonGroup<ComparisonAmbiguous>;
  };

const isNullableString = (v: unknown): v is string | null | undefined =>
  v === undefined || v === null || typeof v === "string";

const isNullableCount = (v: unknown): v is number | null | undefined =>
  v === undefined || v === null || isCount(v);

function isLocation(v: unknown): v is ComparisonLocation {
  return isRecord(v) && typeof v.path === "string" && !!v.path && isCount(v.line) && v.line >= 1 &&
    isNullableCount(v.column) && isNullableCount(v.end_line);
}

const isNullableLocation = (v: unknown): v is ComparisonLocation | null => v === null || isLocation(v);

function isLocationList(v: unknown): v is readonly ComparisonLocation[] {
  return Array.isArray(v) && v.every(isLocation);
}

function hasChangedValues(v: Record<string, unknown>): boolean {
  if (v.changed === undefined || v.changed === false) {
    return v.changed_fields === undefined && v.previous_values === undefined && v.current_values === undefined;
  }
  if (v.changed !== true || !isStringList(v.changed_fields) || v.changed_fields.length === 0 ||
      !isRecord(v.previous_values) || !isRecord(v.current_values)) return false;
  const fields = v.changed_fields;
  const prev = v.previous_values;
  const curr = v.current_values;
  return new Set(fields).size === fields.length &&
    Object.keys(prev).length === fields.length && Object.keys(curr).length === fields.length &&
    fields.every(field => Object.hasOwn(prev, field) && Object.hasOwn(curr, field));
}

function isExample(v: unknown): v is ComparisonExample {
  return isRecord(v) && typeof v.id === "string" && !!v.id &&
    typeof v.rule === "string" && typeof v.source === "string" &&
    (v.target === null || typeof v.target === "string") &&
    isNullableLocation(v.location) &&
    Array.isArray(v.locations) && v.locations.every(isNullableLocation) &&
    isCount(v.locations_count) && v.locations_count === v.locations.length &&
    isStringList(v.evidence) && hasChangedValues(v);
}

function isMatch(v: unknown): v is ComparisonMatch {
  return isRecord(v) && typeof v.previous_id === "string" && !!v.previous_id &&
    typeof v.current_id === "string" && !!v.current_id &&
    typeof v.rule === "string" && typeof v.source === "string" &&
    (v.target === null || typeof v.target === "string") &&
    typeof v.cause === "string" && isNullableString(v.observed_binding) &&
    isNullableString(v.contract_declaration) &&
    isStringList(v.previous_evidence) && isStringList(v.current_evidence) &&
    isNullableLocation(v.previous_location) && isNullableLocation(v.current_location) &&
    isLocationList(v.previous_locations) && isLocationList(v.current_locations) &&
    isCount(v.previous_locations_count) && v.previous_locations_count === v.previous_locations.length &&
    isCount(v.current_locations_count) && v.current_locations_count === v.current_locations.length &&
    typeof v.location_changed === "boolean" &&
    isStringList(v.previous_enclosing_symbols) && isStringList(v.current_enclosing_symbols);
}

function isAmbiguous(v: unknown): v is ComparisonAmbiguous {
  return isRecord(v) && typeof v.reason === "string" && !!v.reason && isStringList(v.reasons) &&
    typeof v.rule === "string" && typeof v.source === "string" &&
    (v.target === null || typeof v.target === "string") &&
    isNullableString(v.cause) && isNullableString(v.observed_binding) &&
    isCount(v.old_count) && isCount(v.new_count) && isCount(v.extra_old) && isCount(v.extra_new) &&
    v.extra_old === Math.max(0, v.old_count - v.new_count) &&
    v.extra_new === Math.max(0, v.new_count - v.old_count) &&
    isStringList(v.old_ids) && v.old_ids.length === v.old_count &&
    isStringList(v.new_ids) && v.new_ids.length === v.new_count &&
    Array.isArray(v.old_locations) && v.old_locations.length === v.old_count && v.old_locations.every(isNullableLocation) &&
    Array.isArray(v.new_locations) && v.new_locations.length === v.new_count && v.new_locations.every(isNullableLocation) &&
    isNullableString(v.previous_rule_status) && isNullableString(v.current_rule_status) &&
    isNullableString(v.unknown_kind) &&
    (v.previous_rule_hold_count === undefined || isCount(v.previous_rule_hold_count)) &&
    (v.current_rule_hold_count === undefined || isCount(v.current_rule_hold_count));
}

function isAmbiguousSummary(v: unknown): v is AmbiguousSummary {
  return isRecord(v) && isCount(v.groups) && isCount(v.old_only_groups) &&
    isCount(v.new_only_groups) && isCount(v.both_sides_groups) &&
    isCount(v.old_only_findings) && isCount(v.new_only_findings) &&
    isCount(v.both_sides_old_findings) && isCount(v.both_sides_new_findings) &&
    v.groups === v.old_only_groups + v.new_only_groups + v.both_sides_groups;
}

function isGroup<T>(group: unknown, check: (item: unknown) => item is T): group is ComparisonGroup<T> {
  return isRecord(group) && isCount(group.count) && Array.isArray(group.examples) &&
    group.examples.length <= group.count && group.truncated === (group.examples.length < group.count) &&
    group.examples.every(check);
}

export function decodeComparison(value: unknown, snapshot: string, previous: string): ComparisonResult {
  if (!isRecord(value) || value.snapshot !== snapshot || value.previous_snapshot !== previous) {
    throw new Error("The run pair changed. Reload the verification results.");
  }
  if (value.status === "not_available" && typeof value.reason === "string") {
    return { status: value.status, reason: value.reason };
  }
  if (value.status !== "available" || typeof value.caution !== "string" ||
      !(value.coverage_changed === null || typeof value.coverage_changed === "boolean") ||
      typeof value.gaps_changed !== "boolean" || typeof value.rule_holds_changed !== "boolean" ||
      !(value.engine_changed === null || typeof value.engine_changed === "boolean") ||
      typeof value.contract_revision_changed !== "boolean" ||
      !isCount(value.unmatched_old_count) || !isCount(value.unmatched_new_count) ||
      !isCount(value.persisting_changed_count) ||
      !isAmbiguousSummary(value.ambiguous_summary) ||
      !isGroup(value.newly_reported, isExample) || !isGroup(value.no_longer_reported, isExample) ||
      !isGroup(value.persisting, isExample) || !isGroup(value.moved, isMatch) ||
      !isGroup(value.id_changed, isMatch) || !isGroup(value.ambiguous_matches, isAmbiguous) ||
      value.persisting_changed_count > value.persisting.count ||
      value.ambiguous_summary.groups !== value.ambiguous_matches.count) {
    throw new Error("Invalid comparison reply.");
  }
  return {
    status: value.status, caution: value.caution, coverage_changed: value.coverage_changed,
    gaps_changed: value.gaps_changed, rule_holds_changed: value.rule_holds_changed,
    engine_changed: value.engine_changed, contract_revision_changed: value.contract_revision_changed,
    unmatched_old_count: value.unmatched_old_count, unmatched_new_count: value.unmatched_new_count,
    persisting_changed_count: value.persisting_changed_count,
    ambiguous_summary: value.ambiguous_summary,
    newly_reported: value.newly_reported, no_longer_reported: value.no_longer_reported,
    persisting: value.persisting, moved: value.moved, id_changed: value.id_changed,
    ambiguous_matches: value.ambiguous_matches,
  };
}
