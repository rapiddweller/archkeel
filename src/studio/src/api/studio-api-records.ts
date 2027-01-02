// Runtime JSON shape decoders for Studio items, edges, coverage, identity, and story records.
import type { StudioEdge, StudioIdentity, StudioItem } from "../model/studio-model.js";
import { errorType, isTypeShape } from "../model/type-shape.js";
import isNavigationBinding from "./navigation-binding-validate.js";
import { isLineNumber, isRelationKind, isResolution } from "./studio-api-source.js";

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function isCount(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
}

export type AtlasMetric = NonNullable<StudioItem["import_targets"]>;

export function isAtlasMetric(value: unknown): value is AtlasMetric {
  return isRecord(value) && isCount(value.count) && typeof value.lower_bound === "boolean" &&
    (value.level === "normal" || value.level === "warning" || value.level === "high" ||
      value.level === "critical" || value.level === "unknown");
}

export function isStringList(value: unknown): value is string[] {
  return Array.isArray(value) && value.every(item => typeof item === "string");
}

export function optionalString(value: unknown): boolean {
  return value === undefined || typeof value === "string";
}

export function optionalStrings(value: unknown): boolean {
  return value === undefined || (Array.isArray(value) && value.every(item => typeof item === "string"));
}

function nullableString(value: unknown): value is string | null {
  return value === null || typeof value === "string";
}

function nullableBoolean(value: unknown): value is boolean | null {
  return value === null || typeof value === "boolean";
}

export function isIdentity(value: unknown): value is StudioIdentity {
  return isRecord(value) && nullableString(value.git_head) && nullableBoolean(value.dirty) &&
    nullableString(value.contract_digest) && nullableString(value.contract_revision) &&
    (value.system_id === undefined || nullableString(value.system_id)) &&
    (value.system_name === undefined || nullableString(value.system_name)) &&
    Array.isArray(value.parts) && value.parts.every(part => isRecord(part) && nullableString(part.part) &&
      nullableString(part.git_head) && nullableBoolean(part.dirty) && nullableString(part.source_digest));
}

function isEdgeSite(value: unknown): boolean {
  return isRecord(value) && typeof value.path === "string" && isLineNumber(value.line) &&
    optionalString(value.role) && (value.reference == null || typeof value.reference === "string");
}

export function isEdge(value: unknown): value is StudioEdge {
  if (!isRecord(value) || typeof value.id !== "string" || !value.id ||
      typeof value.source !== "string" || (value.target !== null && typeof value.target !== "string") ||
      !isRelationKind(value.kind) || !isResolution(value.resolution)) return false;
  return optionalString(value.fact_id) && optionalString(value.title) &&
    (value.symbol == null || typeof value.symbol === "string") && optionalString(value.expression) &&
    (value.declaration_target === undefined || (value.kind === "call" && value.target === null &&
      (value.resolution === "unresolved" || value.resolution === "unknown" ||
        value.resolution === "candidate" || value.resolution === "source_candidate") &&
      isRecord(value.declaration_target) &&
      typeof value.declaration_target.id === "string" && value.declaration_target.id.length > 0 &&
      typeof value.declaration_target.name === "string" && value.declaration_target.name.length > 0)) &&
    optionalString(value.declaration) && (value.reason === null || optionalString(value.reason)) && optionalString(value.rationale) &&
    optionalString(value.schema) && optionalString(value.aggregate_id) && optionalString(value.evidence_class) &&
    (value.provenance === undefined || value.provenance === "observed" || (value.kind === "interface" &&
      value.resolution === "declared" && isRecord(value.provenance) &&
      value.provenance.kind === "declared" && typeof value.provenance.document === "string" &&
      typeof value.provenance.contract_digest === "string" &&
      typeof value.provenance.declaration_id === "string")) &&
    (value.source_file === undefined || (isRecord(value.source_file) &&
      ((value.source_file.kind === "observed" && typeof value.source_file.id === "string") ||
       value.source_file.kind === "not_observed" || value.source_file.kind === "ambiguous"))) &&
    (value.source_name == null || typeof value.source_name === "string") &&
    (value.target_name == null || typeof value.target_name === "string") &&
    (value.source_display_name == null || typeof value.source_display_name === "string") &&
    (value.target_display_name == null || typeof value.target_display_name === "string") &&
    (value.binding_import_id == null || typeof value.binding_import_id === "string") &&
    (optionalString(value.binding) || (value.kind === "source_call" && isNavigationBinding(value.binding))) &&
    (value.trust === undefined || value.trust === "linked" || value.trust === "unverified") &&
    optionalString(value.published_as) && optionalStrings(value.reexport_chain) &&
    (value.route_complete === undefined || typeof value.route_complete === "boolean") &&
    (value.candidate_count == null || isCount(value.candidate_count)) &&
    (value.count === undefined || isCount(value.count)) &&
    (value.evidence_total === undefined || isCount(value.evidence_total)) &&
    (value.aggregate === undefined || typeof value.aggregate === "boolean") &&
    (value.candidates_truncated === undefined || typeof value.candidates_truncated === "boolean") &&
    optionalStrings(value.through) && optionalStrings(value.granted_operations) &&
    optionalStrings(value.type_bindings) && optionalStrings(value.evidence_ids) &&
    (value.evidence === undefined || (Array.isArray(value.evidence) && value.evidence.every(isEdgeSite)));
}

export function isEvidenceSite(
  value: unknown,
): value is { path: string; line: number; reference: string; role?: string } {
  return isRecord(value) && typeof value.path === "string" && isLineNumber(value.line) &&
    typeof value.reference === "string" && optionalString(value.role);
}

function isStorySite(value: unknown): boolean {
  return isRecord(value) &&
    (value.path == null || typeof value.path === "string") &&
    (value.file == null || typeof value.file === "string") &&
    (value.reference == null || typeof value.reference === "string") &&
    (value.line == null || isLineNumber(value.line));
}

function isStoryExternal(value: unknown): boolean {
  if (!isRecord(value) || typeof value.system !== "string" ||
      (value.label !== undefined && typeof value.label !== "string") ||
      (value.status !== "observed_call" && value.status !== "claim") ||
      (value.binding !== undefined && value.binding !== "external" && value.binding !== "unknown") ||
      (value.reason !== undefined && typeof value.reason !== "string") ||
      !Array.isArray(value.evidence) || !value.evidence.every(isStorySite)) return false;
  const directions = ["reads", "writes", "reads_writes", "touches", "unknown"];
  return (value.direction === undefined ||
    (typeof value.direction === "string" && directions.includes(value.direction))) &&
    (value.direction_reason === undefined || typeof value.direction_reason === "string") &&
    (value.direction_evidence === undefined ||
      (Array.isArray(value.direction_evidence) && value.direction_evidence.every(isStorySite)));
}

export function isCheckedStep(value: unknown): boolean {
  if (!isRecord(value) || typeof value.node !== "string" || typeof value.status !== "string") return false;
  for (const key of ["chapter", "title", "lane", "function", "transition"]) {
    if (value[key] !== undefined && value[key] !== null && typeof value[key] !== "string") return false;
  }
  for (const key of ["expression", "note", "question", "reason"]) {
    if (value[key] !== undefined && value[key] !== null && typeof value[key] !== "string") return false;
  }
  if (value.defined_at !== undefined && value.defined_at !== null && !isStorySite(value.defined_at)) return false;
  if (value.evidence !== undefined &&
      (!Array.isArray(value.evidence) || !value.evidence.every(isStorySite))) return false;
  if (value.calls !== undefined && (!Array.isArray(value.calls) || !value.calls.every(isEdge))) return false;
  if (value.external !== undefined && (!Array.isArray(value.external) || !value.external.every(isStoryExternal))) return false;
  return true;
}

function declarationSites(value: unknown): boolean {
  return value === undefined || (Array.isArray(value) && value.every(site => isRecord(site) &&
    typeof site.path === "string" && isLineNumber(site.line) &&
    typeof site.evidence_id === "string" && typeof site.reference === "string"));
}

export function validAttributes(value: unknown): boolean {
  return value === undefined || (Array.isArray(value) && value.every(field => isRecord(field) &&
    optionalString(field.name) && (field.annotation == null || typeof field.annotation === "string") &&
    declarationSites(field.declaration_evidence)));
}

export function validMemberInventories(value: unknown): boolean {
  return value === undefined || (Array.isArray(value) && value.every(row => isRecord(row) &&
    optionalString(row.kind) && optionalString(row.status) && optionalStrings(row.definition_ids) &&
    (row.reason == null || typeof row.reason === "string")));
}

export function isItem(value: unknown): value is StudioItem {
  if (!isRecord(value) || typeof value.id !== "string" || !value.id ||
      typeof value.name !== "string" || typeof value.kind !== "string") return false;
  for (const key of ["path", "display_name", "annotation", "class_kind", "layer_group"]) {
    if (value[key] !== undefined && typeof value[key] !== "string") return false;
  }
  for (const key of ["parent", "part", "module", "language", "layer", "returns", "source"]) {
    if (value[key] !== undefined && value[key] !== null && typeof value[key] !== "string") return false;
  }
  for (const key of ["system_part", "language_unknown", "is_planned", "stub", "has_children",
    "collapsed", "members_complete", "signature_complete"]) {
    if (value[key] !== undefined && typeof value[key] !== "boolean") return false;
  }
  for (const key of ["layer_rank", "module_count", "direct_module_count", "direct_child_count", "recorded_calls", "unresolved_calls"]) {
    if (value[key] !== undefined && value[key] !== null && !isCount(value[key])) return false;
  }
  for (const key of ["languages", "responsibilities", "forbidden_responsibilities", "public", "property_names",
    "evidence_ids", "enum_members"]) {
    if (value[key] !== undefined && (!Array.isArray(value[key]) ||
        !value[key].every(item => typeof item === "string"))) return false;
  }
  if (value.planned !== undefined && value.planned !== null &&
      typeof value.planned !== "boolean" &&
      (!Array.isArray(value.planned) || !value.planned.every(item => typeof item === "string"))) return false;
  if (value.open_target !== undefined && value.open_target !== "map" && value.open_target !== "source") return false;
  if (value.public_names !== undefined && (!Array.isArray(value.public_names) ||
      !value.public_names.every(item => isRecord(item) && typeof item.identity === "string" &&
        typeof item.display_name === "string"))) return false;
  if (value.member_coverage !== undefined && (!isRecord(value.member_coverage) ||
      !Object.values(value.member_coverage).every(item => typeof item === "string"))) return false;
  if (value.parameters !== undefined && (!Array.isArray(value.parameters) ||
      !value.parameters.every(item => isRecord(item) && typeof item.name === "string" &&
        (item.annotation === undefined || item.annotation === null || typeof item.annotation === "string") &&
        (item.shape === undefined || isTypeShape(item.shape))))) return false;
  const visibility = value.visibility_detail;
  if (visibility !== undefined && (!isRecord(visibility) || typeof visibility.kind !== "string" ||
      typeof visibility.basis !== "string" ||
      (visibility.spelling !== null && typeof visibility.spelling !== "string"))) return false;
  if (value.returns_shape !== undefined && !isTypeShape(value.returns_shape)) return false;
  if (value.returns_error_index !== undefined && !errorType(value.returns_shape, value.returns_error_index)) return false;
  if (!declarationSites(value.declaration_evidence) || !validAttributes(value.attributes) ||
      !validMemberInventories(value.member_inventories)) return false;
  return value.context === undefined || (Array.isArray(value.context) && value.context.every(isItem));
}

function isEntryPoint(value: unknown): boolean {
  return isRecord(value) && typeof value.kind === "string" &&
    (value.basis === "declared" || value.basis === "observed" || value.basis === "cargo_target") &&
    typeof value.name === "string" && (value.target === null || typeof value.target === "string") &&
    isRecord(value.evidence) && typeof value.evidence.path === "string" &&
    (value.evidence.key === null || typeof value.evidence.key === "string");
}

export function isCoverage(value: unknown): boolean {
  if (!isRecord(value)) return false;
  for (const key of ["observed_only", "truncated", "complete"]) {
    if (value[key] !== undefined && typeof value[key] !== "boolean" && value[key] !== null) return false;
  }
  if (value.total !== undefined && value.total !== null && (!isRecord(value.total) ||
      !Object.values(value.total).every(isCount))) return false;
  if (value.parts !== undefined && (!Array.isArray(value.parts) ||
      !value.parts.every(part => isRecord(part) &&
        (part.part === undefined || part.part === null || typeof part.part === "string") &&
        (part.language === undefined || part.language === null || typeof part.language === "string") &&
        (part.files_indexed === undefined || part.files_indexed === null || isCount(part.files_indexed)) &&
        (part.files_with_symbols === undefined || part.files_with_symbols === null || isCount(part.files_with_symbols)) &&
        (part.files_with_calls === undefined || part.files_with_calls === null || isCount(part.files_with_calls)) &&
        (part.facts === undefined || (isRecord(part.facts) &&
          (part.facts.calls === undefined || part.facts.calls === null || isCount(part.facts.calls)))) &&
        (part.entry_points === undefined || part.entry_points === null ||
          (isRecord(part.entry_points) && Array.isArray(part.entry_points.entries) &&
            part.entry_points.entries.every(isEntryPoint) && Array.isArray(part.entry_points.unread) &&
            part.entry_points.unread.every(item => typeof item === "string")))))) return false;
  if (value.external_imports !== undefined && (!isRecord(value.external_imports) ||
      !isCount(value.external_imports.total) || !Array.isArray(value.external_imports.packages) ||
      !value.external_imports.packages.every(item => typeof item === "string"))) return false;
  return true;
}
