import type {
  MapResponse, StudioArtifact, StudioCoverage, StudioEdge, StudioIdentity, StudioItem,
} from "./studio-model.js";
import type { CheckedStory, StorySummary } from "./story-model.js";
import { decodeSource, isLineNumber, isRelationKind, isResolution } from "./studio-api-source.js";
import generatedValidator from "./map-page-validate.js";
import { errorType, isTypeShape } from "./type-shape.js";

export interface Page<T> {
  items: T[];
  next_cursor: string | null;
  total?: number | null;
  count?: number | null;
  coverage?: StudioCoverage | null;
}

async function request(
  operation: string, args: Record<string, string | number | null | undefined> = {},
): Promise<unknown> {
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(args)) {
    if (value != null) query.set(key, String(value));
  }
  const response = await fetch("/api/v1/" + operation + "?" + query);
  if (!response.ok) throw new Error(await response.text());
  return response.json();
}

export const fetchScopedOverview = (parent: string) => request("overview", { parent, limit: 1 });
export async function fetchArtifact(): Promise<StudioArtifact> {
  const value = await request("overview", { limit: 1 });
  if (!isRecord(value)) throw new Error("Invalid overview reply.");
  if (!("artifact" in value)) {
    if (!isLegacyOverview(value)) throw new Error("Invalid overview reply.");
    return { kind: "verification", ...(isIdentity(value.identity) ? { identity: value.identity } : {}) };
  }
  const artifact = value.artifact;
  if (typeof artifact !== "object" || artifact === null || !("kind" in artifact) ||
      (artifact.kind !== "target" && artifact.kind !== "discovery" && artifact.kind !== "verification") ||
      ("contract_revision" in artifact && typeof artifact.contract_revision !== "string") ||
      (value.identity !== undefined && !isIdentity(value.identity))) {
    throw new Error("Invalid overview reply.");
  }
  return {
    kind: artifact.kind,
    ...("contract_revision" in artifact && typeof artifact.contract_revision === "string"
      ? { contract_revision: artifact.contract_revision } : {}),
    ...(isIdentity(value.identity) ? { identity: value.identity } : {}),
  };
}

function nullableString(value: unknown): value is string | null {
  return value === null || typeof value === "string";
}

function nullableBoolean(value: unknown): value is boolean | null {
  return value === null || typeof value === "boolean";
}

function isIdentity(value: unknown): value is StudioIdentity {
  return isRecord(value) && nullableString(value.git_head) && nullableBoolean(value.dirty) &&
    nullableString(value.contract_digest) && nullableString(value.contract_revision) &&
    Array.isArray(value.parts) && value.parts.every(part => isRecord(part) && nullableString(part.part) &&
      nullableString(part.git_head) && nullableBoolean(part.dirty) && nullableString(part.source_digest));
}

function isLegacyOverview(value: Record<string, unknown>): boolean {
  // The overview also publishes `identity` (AD-3418). It is no part of the old four-key shape, and it must be valid.
  const keys = Object.keys(value).filter(key => key !== "identity");
  return keys.length === 4 && ["snapshot", "coverage", "items", "next_cursor"].every(key => key in value) &&
    (value.identity === undefined || isIdentity(value.identity)) &&
    typeof value.snapshot === "string" && value.snapshot.length > 0 &&
    (value.coverage === null || isCoverage(value.coverage)) &&
    Array.isArray(value.items) && value.items.every(isItem) &&
    (value.next_cursor === null ||
      (typeof value.next_cursor === "string" && value.items.length === 1 &&
        value.next_cursor === value.items[0]?.id));
}

export async function fetchSource(reference: string, limit: number, start?: number) {
  const value = await request("source", { reference, limit, start });
  return decodeSource(value, limit, start);
}

export interface EvidencePage {
  items: { path: string; line: number; reference: string; role?: string }[];
  relation: StudioEdge;
  next_cursor: string | null;
  total: number;
  evidence_total: number;
  evidence_truncated: boolean;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isCount(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
}

function isStringList(value: unknown): value is string[] {
  return Array.isArray(value) && value.every(item => typeof item === "string");
}

function optionalString(value: unknown): boolean {
  return value === undefined || typeof value === "string";
}

function optionalStrings(value: unknown): boolean {
  return value === undefined || (Array.isArray(value) && value.every(item => typeof item === "string"));
}

function isEdge(value: unknown): value is StudioEdge {
  if (!isRecord(value) || typeof value.id !== "string" || !value.id ||
      typeof value.source !== "string" || (value.target !== null && typeof value.target !== "string") ||
      !isRelationKind(value.kind) || !isResolution(value.resolution)) return false;
  return optionalString(value.fact_id) && optionalString(value.title) && optionalString(value.expression) &&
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
    (value.binding_import_id == null || typeof value.binding_import_id === "string") &&
    optionalString(value.binding) && optionalString(value.published_as) && optionalStrings(value.reexport_chain) &&
    (value.route_complete === undefined || typeof value.route_complete === "boolean") &&
    (value.candidate_count == null || isCount(value.candidate_count)) &&
    (value.count === undefined || isCount(value.count)) &&
    (value.evidence_total === undefined || isCount(value.evidence_total)) &&
    (value.aggregate === undefined || typeof value.aggregate === "boolean") &&
    (value.candidates_truncated === undefined || typeof value.candidates_truncated === "boolean") &&
    optionalStrings(value.through) && optionalStrings(value.evidence_ids) &&
    (value.evidence === undefined || (Array.isArray(value.evidence) && value.evidence.every(isEdgeSite)));
}

function isEdgeSite(value: unknown): boolean {
  return isRecord(value) && typeof value.path === "string" && isLineNumber(value.line) &&
    optionalString(value.role) && (value.reference == null || typeof value.reference === "string");
}

function isEvidenceSite(value: unknown): value is EvidencePage["items"][number] {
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

function isCheckedStep(value: unknown): boolean {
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

export async function fetchRelations(args: {
  element: string; direction?: string; kind?: string; scope?: string; cursor?: string; limit: number;
}): Promise<Page<StudioEdge>> {
  const value = await request("relations", args);
  if (!isRecord(value) || !Array.isArray(value.items) || !value.items.every(isEdge) ||
      value.items.length > args.limit ||
      !value.items.every(edge =>
        (!args.kind || edge.kind === args.kind) &&
        (args.scope === "unlinked_calls"
          ? edge.kind === "call" && edge.target === null
          : args.direction === "out" ? edge.source === args.element
          : args.direction === "in" ? edge.target === args.element
          : edge.source === args.element || edge.target === args.element)) ||
      new Set(value.items.map(edge => edge.id)).size !== value.items.length ||
      value.items.some(edge => edge.id === args.cursor) ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor)) ||
      (value.next_cursor !== null && (value.items.length !== args.limit ||
        value.next_cursor !== value.items.at(-1)?.id)) ||
      (value.total !== undefined && !isCount(value.total)) ||
      (value.count !== undefined && !isCount(value.count))) {
    throw new Error("Invalid relations reply.");
  }
  return {
    items: value.items, next_cursor: value.next_cursor,
    ...(value.total !== undefined ? { total: value.total } : {}),
    ...(value.count !== undefined ? { count: value.count } : {}),
  };
}

export async function fetchEvidence(relation: string, limit: number, cursor?: string): Promise<EvidencePage> {
  const value = await request("evidence", { relation, limit, cursor });
  const offset = cursor ? Number(cursor) : 0;
  if (!isRecord(value) || !isEdge(value.relation) || value.relation.id !== relation ||
      !Array.isArray(value.items) || !value.items.every(isEvidenceSite) || value.items.length > limit ||
      !isCount(value.total) || !isCount(value.evidence_total) || value.evidence_total < value.total ||
      typeof value.evidence_truncated !== "boolean" ||
      !isCount(offset) || (cursor !== undefined && cursor !== "" && !/^[0-9]+$/.test(cursor)) ||
      value.items.length !== Math.max(0, Math.min(limit, value.total - offset)) ||
      (value.next_cursor !== null && typeof value.next_cursor !== "string") ||
      value.next_cursor !== (offset + limit < value.total ? String(offset + limit) : null)) {
    throw new Error("Invalid evidence reply.");
  }
  return {
    relation: value.relation, items: value.items, total: value.total, evidence_total: value.evidence_total,
    evidence_truncated: value.evidence_truncated, next_cursor: value.next_cursor,
  };
}

function isItem(value: unknown): value is StudioItem {
  if (!isRecord(value) || typeof value.id !== "string" || !value.id ||
      typeof value.name !== "string" || typeof value.kind !== "string") return false;
  for (const key of ["path", "display_name", "annotation", "class_kind"]) {
    if (value[key] !== undefined && typeof value[key] !== "string") return false;
  }
  for (const key of ["parent", "module", "language", "layer", "returns", "source"]) {
    if (value[key] !== undefined && value[key] !== null && typeof value[key] !== "string") return false;
  }
  for (const key of ["system_part", "language_unknown", "is_planned", "stub", "has_children",
    "collapsed", "members_complete", "signature_complete"]) {
    if (value[key] !== undefined && typeof value[key] !== "boolean") return false;
  }
  for (const key of ["layer_rank", "module_count", "recorded_calls", "unresolved_calls"]) {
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
  if (value.declaration_evidence !== undefined && (!Array.isArray(value.declaration_evidence) ||
      !value.declaration_evidence.every(item => isRecord(item) && typeof item.path === "string" &&
        isLineNumber(item.line) && typeof item.evidence_id === "string" && typeof item.reference === "string"))) return false;
  return value.context === undefined || (Array.isArray(value.context) && value.context.every(isItem));
}

function isCoverage(value: unknown): boolean {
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

function isEntryPoint(value: unknown): boolean {
  return isRecord(value) && typeof value.kind === "string" &&
    (value.basis === "declared" || value.basis === "observed") &&
    typeof value.name === "string" && (value.target === null || typeof value.target === "string") &&
    isRecord(value.evidence) && typeof value.evidence.path === "string" &&
    (value.evidence.key === null || typeof value.evidence.key === "string");
}

export async function fetchSearch(args: { text: string; parent?: string; limit: number; cursor?: string } |
  { id: string; limit: number }): Promise<Page<StudioItem>> {
  const value = await request("search", args);
  if (!isRecord(value) || !Array.isArray(value.items) || !value.items.every(isItem) ||
      value.items.length > args.limit ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor)) ||
      (value.total !== undefined && !isCount(value.total)) ||
      new Set(value.items.map(item => item.id)).size !== value.items.length ||
      (value.next_cursor !== null && (value.items.length !== args.limit ||
        value.next_cursor !== value.items.at(-1)?.id)) ||
      (value.coverage !== undefined && value.coverage !== null && !isCoverage(value.coverage))) {
    throw new Error("Invalid search reply.");
  }
  return { items: value.items, next_cursor: value.next_cursor,
    ...(value.total !== undefined ? { total: value.total } : {}),
    ...(value.coverage !== undefined ? { coverage: value.coverage } : {}) };
}

export async function fetchChildren(parent: string, limit: number, cursor?: string): Promise<Page<StudioItem>> {
  const value = await request("children", { parent, limit, cursor });
  if (!isRecord(value) || !Array.isArray(value.items) || !value.items.every(isItem) ||
      value.items.length > limit ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor)) ||
      new Set(value.items.map(item => item.id)).size !== value.items.length ||
      value.items.some(item => item.id === cursor) ||
      (value.next_cursor !== null && (value.items.length !== limit ||
        value.next_cursor !== value.items.at(-1)?.id)) ||
      (value.total !== undefined && !isCount(value.total)) ||
      (value.count !== undefined && !isCount(value.count)) ||
      (value.coverage !== undefined && value.coverage !== null && !isCoverage(value.coverage))) {
    throw new Error("Invalid children reply.");
  }
  return {
    items: value.items, next_cursor: value.next_cursor,
    ...(value.total !== undefined ? { total: value.total } : {}),
    ...(value.count !== undefined ? { count: value.count } : {}),
    ...(value.coverage !== undefined ? { coverage: value.coverage } : {}),
  };
}

// The generated validator lists the errors of its last call on itself.
interface MapPageValidator {
  (value: unknown): boolean;
  errors?: { instancePath: string; message?: string; params?: { additionalProperty?: string } }[] | null;
}
const validateMapPage: MapPageValidator = generatedValidator;

// What the schema leaves open in a map node and in a map edge (AD-3419). Field types are the schema's; these checks
// stay with the client: the `TypeShape` grammar, the relation vocabulary and one rule that joins two fields.
function narrowsMapNode(value: unknown): boolean {
  if (!isRecord(value)) return false;
  const { parameters, returns_shape: shape, returns_error_index: errorIndex, context } = value;
  if (Array.isArray(parameters) && !parameters.every(item => isRecord(item) && (item.shape === undefined || isTypeShape(item.shape)))) {
    return false;
  }
  if (shape !== undefined && !isTypeShape(shape)) return false;
  if (errorIndex !== undefined && !errorType(shape, errorIndex)) return false;
  return !Array.isArray(context) || context.every(narrowsMapNode);
}

function narrowsMapEdge(value: unknown): boolean {
  return isRecord(value) && isRelationKind(value.kind) && isResolution(value.resolution) &&
    (value.provenance === undefined || value.provenance === "observed" ||
      (value.kind === "interface" && value.resolution === "declared"));
}

function isMapPage(value: unknown, parent: string, view: string, cursor: string | null, limit: number): value is MapResponse {
  // The schema states the shape (AD-3419). What follows depends on the request or narrows an open part of the schema.
  if (!validateMapPage(value) || !isRecord(value)) return false;
  if (value.parent !== parent || value.view !== view ||
      !Array.isArray(value.items) || !value.items.every(narrowsMapNode) ||
      !Array.isArray(value.groups) || !value.groups.every(narrowsMapNode) ||
      !Array.isArray(value.scope_chain) || !value.scope_chain.every(narrowsMapNode) ||
      !Array.isArray(value.stubs) || !value.stubs.every(narrowsMapNode) ||
      !Array.isArray(value.edges) || !value.edges.every(narrowsMapEdge) ||
      value.items.length > limit || value.groups.length > limit || value.stubs.length > limit ||
      value.edges.length > limit ||
      value.scope_complete !== (value.next_cursor === null)) {
    return false;
  }
  const next = value.next_cursor;
  const previous = cursor === null ? null : /^([0-9a-f]{64}):([0-9]+)$/.exec(cursor);
  if (cursor !== null && previous === null) return false;
  if (next === null) return true;
  if (typeof next !== "string") return false;
  const match = /^([0-9a-f]{64}):([0-9]+)$/.exec(next);
  if (match === null) return false;
  const previousOffset = previous === null ? 0 : Number(previous[2]);
  const nextOffset = Number(match[2]);
  return Number.isSafeInteger(previousOffset) && Number.isSafeInteger(nextOffset) &&
    nextOffset === previousOffset + limit &&
    (previous === null || match[1] === previous[1]);
}

export async function fetchMapPage(parent: string, view: string, cursor: string | null, limit: number): Promise<MapResponse> {
  const value = await request("map", { parent, view, cursor, limit });
  if (!isMapPage(value, parent, view, cursor, limit)) {
    // Name the first schema error, so a drift between the reply and the schema can be found.
    const first = validateMapPage.errors?.[0];
    throw new Error(first ? `Invalid map reply: ${first.instancePath || "/"} ${first.message}${first.params?.additionalProperty ? ` (${first.params.additionalProperty})` : ""}` : "Invalid map reply.");
  }
  return value;
}

interface AggregatePage extends Page<StudioEdge> {
  origin_counts: { part: string | null; kind: string; source_kind: string | null; total: number; count: number }[];
}

export async function fetchAggregate(aggregate: string, limit: number, cursor?: string | null): Promise<AggregatePage> {
  const value = await request("relations", { aggregate, limit, cursor });
  if (!isRecord(value) || !Array.isArray(value.items) || !value.items.every(isEdge) ||
      value.items.length > limit || !Array.isArray(value.origin_counts) ||
      !value.origin_counts.every(origin => isRecord(origin) &&
        (origin.part === null || typeof origin.part === "string") && typeof origin.kind === "string" &&
        (origin.source_kind === null || typeof origin.source_kind === "string") &&
        isCount(origin.total) && isCount(origin.count)) ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor)) ||
      (value.next_cursor !== null && (value.items.length !== limit ||
        value.next_cursor !== value.items.at(-1)?.id)) ||
      (value.total !== undefined && value.total !== null && !isCount(value.total)) ||
      (value.count !== undefined && value.count !== null && !isCount(value.count))) {
    throw new Error("Invalid aggregate reply.");
  }
  return {
    items: value.items, next_cursor: value.next_cursor, origin_counts: value.origin_counts,
    ...(value.total !== undefined ? { total: value.total } : {}),
    ...(value.count !== undefined ? { count: value.count } : {}),
  };
}

export interface RulePage extends Page<{ rule: string; label: string; reason?: string }> {
  verdict: { label: string; reason?: string };
  freshness: "fresh" | "stale" | "unknown";
  /** Why the verdict is not fresh: the inputs that changed, and what to do. The scan publishes them. */
  changed_inputs?: string[];
  changed_inputs_cut?: boolean;
  freshness_reason?: string;
  action?: string;
}

export async function fetchRules(cursor?: string): Promise<RulePage> {
  const value = await request("rules", { cursor });
  if (!isRecord(value) || !Array.isArray(value.items) ||
      !value.items.every(row => isRecord(row) && typeof row.rule === "string" && typeof row.label === "string" &&
        optionalString(row.reason)) ||
      (value.freshness !== "fresh" && value.freshness !== "stale" && value.freshness !== "unknown") ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor)) ||
      (value.total !== undefined && !isCount(value.total)) ||
      (value.count !== undefined && !isCount(value.count)) ||
      !optionalStrings(value.changed_inputs) || !optionalString(value.freshness_reason) || !optionalString(value.action) ||
      (value.changed_inputs_cut !== undefined && typeof value.changed_inputs_cut !== "boolean") ||
      (value.coverage !== undefined && value.coverage !== null && !isCoverage(value.coverage))) {
    throw new Error("Invalid rules reply.");
  }
  const verdict = value.verdict;
  if (!isRecord(verdict) || typeof verdict.label !== "string" || !optionalString(verdict.reason)) {
    throw new Error("Invalid rules reply.");
  }
  return {
    items: value.items, next_cursor: value.next_cursor,
    verdict: { label: verdict.label, ...(typeof verdict.reason === "string" ? { reason: verdict.reason } : {}) },
    freshness: value.freshness,
    ...(isStringList(value.changed_inputs) ? { changed_inputs: value.changed_inputs } : {}),
    ...(typeof value.changed_inputs_cut === "boolean" ? { changed_inputs_cut: value.changed_inputs_cut } : {}),
    ...(typeof value.freshness_reason === "string" ? { freshness_reason: value.freshness_reason } : {}),
    ...(typeof value.action === "string" ? { action: value.action } : {}),
    ...(value.total !== undefined ? { total: value.total } : {}),
    ...(value.count !== undefined ? { count: value.count } : {}),
    ...(value.coverage !== undefined ? { coverage: value.coverage } : {}),
  };
}

export interface FindingPage extends Page<{ rule: string; subject: string; at?: string }> {}

// The violations of one rule, each with the place where the core found it, when the scan published one.
export async function fetchFindings(rule: string, cursor?: string): Promise<FindingPage> {
  const value = await request("findings", { rule, cursor });
  if (!isRecord(value) || !Array.isArray(value.items) ||
      !value.items.every(row => isRecord(row) && typeof row.rule === "string" && typeof row.subject === "string" &&
        optionalString(row.at)) ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor))) {
    throw new Error("Invalid findings reply.");
  }
  return { items: value.items, next_cursor: value.next_cursor };
}

export async function fetchStories(): Promise<StorySummary[]> {
  const value = await request("stories");
  if (!isRecord(value) || !Array.isArray(value.items) ||
      !value.items.every(story => isRecord(story) && typeof story.id === "string" &&
        (story.title === undefined || typeof story.title === "string"))) {
    throw new Error("Invalid stories reply.");
  }
  return value.items;
}

export async function fetchStory(id: string): Promise<CheckedStory> {
  const value = await request("stories", { id });
  return decodeStory(value, id);
}

function decodeStory(value: unknown, id?: string): CheckedStory {
  if (!isRecord(value) || (id !== undefined && value.id !== id) || typeof value.id !== "string" ||
      typeof value.title !== "string" ||
      !Array.isArray(value.chapters) || !value.chapters.every(chapter =>
        isRecord(chapter) && typeof chapter.id === "string" && typeof chapter.title === "string") ||
      !Array.isArray(value.steps) || !value.steps.every(isCheckedStep) ||
      !isRecord(value.coverage) ||
      (value.coverage.observed_only !== undefined && typeof value.coverage.observed_only !== "boolean")) {
    throw new Error("Invalid story reply.");
  }
  return {
    id: value.id, title: value.title, chapters: value.chapters,
    steps: value.steps, coverage: value.coverage,
  };
}

export async function draftStory(body: { prompt: string; element?: string; story?: string }): Promise<CheckedStory> {
  const reply = await fetch("/api/v1/story-chat", {
    method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
  });
  if (!reply.ok) {
    const result: { error?: string } = await reply.json();
    throw new Error(result.error ?? "Story drafting failed.");
  }
  return decodeStory(await reply.json());
}
