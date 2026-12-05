import type { CheckedStory } from "./explorer-story-types.js";
import type { StudioArtifact, StudioCoverage, StudioEdge, StudioItem } from "./studio-model.js";

export interface Page<T> {
  items: T[];
  next_cursor: string | null;
  total?: number;
  count?: number;
  coverage?: StudioCoverage | null;
}

export async function api<T>(
  operation: string, args: Record<string, string | number | null | undefined> = {},
): Promise<T> {
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(args)) {
    if (value != null) query.set(key, String(value));
  }
  const response = await fetch("/api/v1/" + operation + "?" + query);
  if (!response.ok) throw new Error(await response.text());
  return response.json();
}

export async function fetchArtifact(): Promise<StudioArtifact> {
  const value = await api<unknown>("overview", { limit: 1 });
  if (typeof value !== "object" || value === null) throw new Error("Invalid overview reply.");
  if (!("artifact" in value)) return { kind: "verification" };
  const artifact = value.artifact;
  if (typeof artifact !== "object" || artifact === null || !("kind" in artifact) ||
      (artifact.kind !== "target" && artifact.kind !== "discovery" && artifact.kind !== "verification") ||
      ("contract_revision" in artifact && typeof artifact.contract_revision !== "string")) {
    throw new Error("Invalid overview reply.");
  }
  if ("contract_revision" in artifact && typeof artifact.contract_revision === "string") {
    return { kind: artifact.kind, contract_revision: artifact.contract_revision };
  }
  return { kind: artifact.kind };
}

interface SourceExcerpt {
  path: string;
  start: number;
  line: number;
  lines: string[];
  truncated_lines: number[] | null;
}

function isLineNumber(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value > 0;
}

function decodeSource(value: unknown, limit: number, requestedStart?: number): SourceExcerpt {
  if (typeof value === "object" && value !== null &&
      "path" in value && typeof value.path === "string" &&
      "start" in value && isLineNumber(value.start) &&
      "line" in value && isLineNumber(value.line) &&
      "lines" in value && Array.isArray(value.lines) &&
      value.lines.every((line: unknown) => typeof line === "string") &&
      value.lines.length <= limit &&
      value.start === (requestedStart ?? Math.max(1, value.line - 3))) {
    const { path, start, line, lines } = value;
    if (!("truncated_lines" in value)) {
      return { path, start, line, lines, truncated_lines: null };
    }
    if (Array.isArray(value.truncated_lines) &&
        new Set(value.truncated_lines).size === value.truncated_lines.length && value.truncated_lines.every(
      (number: unknown) => isLineNumber(number) && number >= start && number - start < lines.length)) {
      return { path, start, line, lines, truncated_lines: value.truncated_lines };
    }
  }
  throw new Error("Invalid source reply.");
}

export async function fetchSource(reference: string, limit: number, start?: number): Promise<SourceExcerpt> {
  const value = await api<unknown>("source", { reference, limit, start });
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

function optionalString(value: unknown): boolean {
  return value === undefined || typeof value === "string";
}

function optionalStrings(value: unknown): boolean {
  return value === undefined || (Array.isArray(value) && value.every(item => typeof item === "string"));
}

function nullableString(value: unknown): boolean {
  return value == null || typeof value === "string";
}

function optionalBoolean(value: unknown): boolean {
  return value === undefined || typeof value === "boolean";
}

function nullableCount(value: unknown): boolean {
  return value == null || isCount(value);
}

function isItem(value: unknown): value is StudioItem {
  if (!isRecord(value) || typeof value.id !== "string" || !value.id ||
      typeof value.name !== "string" || typeof value.kind !== "string") return false;
  return nullableString(value.parent) && nullableString(value.language) && nullableString(value.layer) &&
    nullableString(value.returns) && optionalString(value.path) && optionalString(value.source) &&
    optionalString(value.display_name) && optionalString(value.annotation) &&
    optionalBoolean(value.system_part) && optionalBoolean(value.language_unknown) &&
    optionalBoolean(value.is_planned) && optionalBoolean(value.stub) && optionalBoolean(value.has_children) &&
    optionalBoolean(value.collapsed) && optionalBoolean(value.members_complete) &&
    optionalBoolean(value.signature_complete) && nullableCount(value.layer_rank) &&
    nullableCount(value.module_count) && nullableCount(value.recorded_calls) && nullableCount(value.unresolved_calls) &&
    optionalStrings(value.languages) && optionalStrings(value.responsibilities) && optionalStrings(value.public) &&
    optionalStrings(value.property_names) && optionalStrings(value.evidence_ids) &&
    (value.planned == null || typeof value.planned === "boolean" || optionalStrings(value.planned)) &&
    (value.open_target === undefined || value.open_target === "map" || value.open_target === "source") &&
    (value.context === undefined || (Array.isArray(value.context) && value.context.every(isItem))) &&
    (value.member_coverage === undefined || (isRecord(value.member_coverage) &&
      Object.values(value.member_coverage).every(item => typeof item === "string"))) &&
    (value.public_names === undefined || (Array.isArray(value.public_names) && value.public_names.every(item =>
      isRecord(item) && typeof item.identity === "string" && typeof item.display_name === "string"))) &&
    (value.parameters === undefined || (Array.isArray(value.parameters) && value.parameters.every(item =>
      isRecord(item) && typeof item.name === "string" && nullableString(item.annotation)))) &&
    (value.declaration_evidence === undefined || (Array.isArray(value.declaration_evidence) &&
      value.declaration_evidence.every(item => isRecord(item) && typeof item.path === "string" &&
        isLineNumber(item.line) && typeof item.evidence_id === "string" && typeof item.reference === "string")));
}

function isCoverage(value: unknown): value is StudioCoverage | null {
  if (value === null) return true;
  if (!isRecord(value)) return false;
  return optionalBoolean(value.observed_only) && optionalBoolean(value.truncated) &&
    optionalBoolean(value.complete) &&
    (value.total === undefined || (isRecord(value.total) && Object.values(value.total).every(isCount))) &&
    (value.external_imports === undefined || (isRecord(value.external_imports) &&
      isCount(value.external_imports.total) && Array.isArray(value.external_imports.packages) &&
      value.external_imports.packages.every(item => typeof item === "string"))) &&
    (value.parts === undefined || (Array.isArray(value.parts) && value.parts.every(part =>
      isRecord(part) && optionalString(part.part) && optionalString(part.language) &&
      nullableCount(part.files_indexed) && nullableCount(part.files_with_symbols) &&
      nullableCount(part.files_with_calls) && (part.facts === undefined ||
        (isRecord(part.facts) && nullableCount(part.facts.calls))) &&
      (part.entry_points == null || (isRecord(part.entry_points) &&
        Array.isArray(part.entry_points.entries) && part.entry_points.entries.every((entry: unknown) =>
          isRecord(entry) && typeof entry.kind === "string" &&
          (entry.basis === "declared" || entry.basis === "observed") &&
          typeof entry.name === "string" && (entry.target === null || typeof entry.target === "string") &&
          isRecord(entry.evidence) && typeof entry.evidence.path === "string" &&
          (entry.evidence.key === null || typeof entry.evidence.key === "string")) &&
        Array.isArray(part.entry_points.unread) && part.entry_points.unread.every((item: unknown) => typeof item === "string"))))));
}

function itemPage(value: unknown, limit: number): Page<StudioItem> {
  if (!isRecord(value) || !Array.isArray(value.items) || !value.items.every(isItem) ||
      value.items.length > limit || new Set(value.items.map(item => item.id)).size !== value.items.length ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor)) ||
      (value.coverage !== undefined && !isCoverage(value.coverage))) throw new Error("Invalid item page reply.");
  return { items: value.items, next_cursor: value.next_cursor,
    ...(value.coverage !== undefined && isCoverage(value.coverage) ? { coverage: value.coverage } : {}) };
}

export async function fetchSearch(args: { text: string; parent?: string; cursor?: string; limit: number }): Promise<Page<StudioItem>> {
  return itemPage(await api<unknown>("search", args), args.limit);
}

export async function fetchChildren(parent: string, limit: number, cursor?: string): Promise<Page<StudioItem>> {
  return itemPage(await api<unknown>("children", { parent, limit, cursor }), limit);
}

function isEdge(value: unknown): value is StudioEdge {
  if (!isRecord(value) || typeof value.id !== "string" || !value.id ||
      typeof value.source !== "string" || (value.target !== null && typeof value.target !== "string") ||
      typeof value.kind !== "string" || typeof value.resolution !== "string") return false;
  return optionalString(value.fact_id) && optionalString(value.title) && optionalString(value.expression) &&
    optionalString(value.declaration) && optionalString(value.reason) && optionalString(value.rationale) &&
    optionalString(value.schema) && optionalString(value.aggregate_id) && optionalString(value.evidence_class) &&
    (value.provenance === undefined || value.provenance === "observed") &&
    (value.source_file === undefined || (isRecord(value.source_file) &&
      ((value.source_file.kind === "observed" && typeof value.source_file.id === "string") ||
       value.source_file.kind === "not_observed" || value.source_file.kind === "ambiguous"))) &&
    (value.source_name == null || typeof value.source_name === "string") &&
    (value.target_name == null || typeof value.target_name === "string") &&
    (value.binding_import_id == null || typeof value.binding_import_id === "string") &&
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

export async function fetchRelations(args: {
  element: string; direction?: string; kind?: string; scope?: string; cursor?: string; limit: number;
}): Promise<Page<StudioEdge>> {
  const value = await api<unknown>("relations", args);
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
  const value = await api<unknown>("evidence", { relation, limit, cursor });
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

export interface AggregatePage {
  items: StudioEdge[];
  next_cursor: string | null;
  total: number | null;
  count: number | null;
  origin_counts: { part: string | null; kind: string; source_kind: string | null; total: number; count: number }[];
}

function isOriginCount(value: unknown): value is AggregatePage["origin_counts"][number] {
  return isRecord(value) && (value.part === null || typeof value.part === "string") &&
    typeof value.kind === "string" && (value.source_kind === null || typeof value.source_kind === "string") &&
    isCount(value.total) && isCount(value.count);
}

export async function fetchAggregateRelations(aggregate: string, limit: number, cursor?: string | null): Promise<AggregatePage> {
  const value = await api<unknown>("relations", { aggregate, limit, cursor });
  if (!isRecord(value) || !Array.isArray(value.items) || !value.items.every(isEdge) ||
      value.items.length > limit || new Set(value.items.map(edge => edge.id)).size !== value.items.length ||
      value.items.some(edge => edge.id === cursor) ||
      (value.total !== null && !isCount(value.total)) || (value.count !== null && !isCount(value.count)) ||
      !Array.isArray(value.origin_counts) || !value.origin_counts.every(isOriginCount) ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" ||
        value.items.length !== limit || value.next_cursor !== value.items.at(-1)?.id))) {
    throw new Error("Invalid aggregate relations reply.");
  }
  return { items: value.items, total: value.total, count: value.count,
    origin_counts: value.origin_counts, next_cursor: value.next_cursor };
}

export interface RulePage {
  items: { rule: string; label: string; reason?: string }[];
  next_cursor: string | null;
  verdict: { label: string; reason?: string };
  freshness: "fresh" | "stale" | "unknown";
}

function isRule(value: unknown): value is RulePage["items"][number] {
  return isRecord(value) && typeof value.rule === "string" &&
    typeof value.label === "string" && optionalString(value.reason);
}

export async function fetchRules(cursor: string): Promise<RulePage> {
  const value = await api<unknown>("rules", { cursor });
  if (!isRecord(value) || !Array.isArray(value.items) || !value.items.every(isRule) ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor)) ||
      (value.freshness !== "fresh" && value.freshness !== "stale" && value.freshness !== "unknown") ||
      !isRecord(value.verdict) || typeof value.verdict.label !== "string" ||
      !optionalString(value.verdict.reason)) throw new Error("Invalid rules reply.");
  const verdict: RulePage["verdict"] = { label: value.verdict.label };
  if (typeof value.verdict.reason === "string") verdict.reason = value.verdict.reason;
  return { items: value.items, next_cursor: value.next_cursor, verdict, freshness: value.freshness };
}

export async function draftStory(body: { prompt: string; element?: string; story?: string }): Promise<CheckedStory> {
  const reply = await fetch("/api/v1/story-chat", {
    method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
  });
  if (!reply.ok) {
    const result: { error?: string } = await reply.json();
    throw new Error(result.error ?? "Story drafting failed.");
  }
  return reply.json();
}
