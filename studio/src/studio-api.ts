import type { MapResponse, StudioArtifact, StudioCoverage, StudioEdge, StudioItem } from "./studio-model.js";
import type { CallStoryHop, CheckedStory, StorySummary } from "./explorer-story-types.js";

export interface Page<T> {
  items: T[];
  next_cursor: string | null;
  total?: number;
  count?: number;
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

export async function fetchArtifact(): Promise<StudioArtifact> {
  const value = await request("overview", { limit: 1 });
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

function optionalString(value: unknown): boolean {
  return value === undefined || typeof value === "string";
}

function optionalStrings(value: unknown): boolean {
  return value === undefined || (Array.isArray(value) && value.every(item => typeof item === "string"));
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
  return isRecord(value) && typeof value.id === "string" && value.id.length > 0 &&
    typeof value.name === "string" && typeof value.kind === "string";
}

export async function fetchSearch(args: {
  scope?: string; q?: string; query?: string; limit: number; cursor?: string;
}): Promise<Page<StudioItem>> {
  const value = await request("search", args);
  if (!isRecord(value) || !Array.isArray(value.items) || !value.items.every(isItem) ||
      value.items.length > args.limit ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor)) ||
      (value.total !== undefined && !isCount(value.total))) throw new Error("Invalid search reply.");
  return { items: value.items, next_cursor: value.next_cursor,
    ...(value.total !== undefined ? { total: value.total } : {}) };
}

export async function fetchChildren(parent: string, limit: number): Promise<Page<StudioItem>> {
  const value = await request("children", { parent, limit });
  if (!isRecord(value) || !Array.isArray(value.items) || !value.items.every(isItem) ||
      value.items.length > limit ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor))) {
    throw new Error("Invalid children reply.");
  }
  return { items: value.items, next_cursor: value.next_cursor };
}

function isMapPage(value: unknown, parent: string, view: string, limit: number): value is MapResponse {
  if (!isRecord(value) || typeof value.snapshot !== "string" || !value.snapshot ||
      value.parent !== parent || value.view !== view ||
      !Array.isArray(value.items) || !value.items.every(isItem) ||
      !Array.isArray(value.groups) || !value.groups.every(isItem) ||
      !Array.isArray(value.scope_chain) || !value.scope_chain.every(isItem) ||
      !Array.isArray(value.stubs) || !value.stubs.every(isItem) ||
      !Array.isArray(value.edges) || !value.edges.every(isEdge) ||
      value.items.length > limit || value.groups.length > limit || value.stubs.length > limit ||
      value.edges.length > limit ||
      !isCount(value.total) || !isCount(value.group_total) || !isCount(value.stub_total) || !isCount(value.edge_total) ||
      typeof value.scope_complete !== "boolean" ||
      value.scope_complete !== (value.next_cursor === null) ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor)) ||
      !isRecord(value.scope_counts)) {
    return false;
  }
  const counts = value.scope_counts;
  return ["internal", "boundary", "external", "untargeted"].every(key =>
    isRecord(counts[key]) && isCount(counts[key].drawn) &&
    isCount(counts[key].underlying) && isCount(counts[key].not_drawn));
}

export async function fetchMapPage(parent: string, view: string, cursor: string | null, limit: number): Promise<MapResponse> {
  const value = await request("map", { parent, view, cursor, limit });
  if (!isMapPage(value, parent, view, limit)) throw new Error("Invalid map reply.");
  return value;
}

export interface AggregatePage extends Page<StudioEdge> {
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
      (value.total !== undefined && !isCount(value.total)) || (value.count !== undefined && !isCount(value.count))) {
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
}

export async function fetchRules(cursor?: string): Promise<RulePage> {
  const value = await request("rules", { cursor });
  if (!isRecord(value) || !Array.isArray(value.items) ||
      !value.items.every(row => isRecord(row) && typeof row.rule === "string" && typeof row.label === "string" &&
        optionalString(row.reason)) || !isRecord(value.verdict) || typeof value.verdict.label !== "string" ||
      !optionalString(value.verdict.reason) ||
      (value.freshness !== "fresh" && value.freshness !== "stale" && value.freshness !== "unknown") ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor))) {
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
  };
}

export async function fetchStories(): Promise<StorySummary[]> {
  const value = await request("stories");
  if (!isRecord(value) || !Array.isArray(value.items) ||
      !value.items.every(story => isRecord(story) && typeof story.id === "string" &&
        (story.title === undefined || story.title === null || typeof story.title === "string"))) {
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
      !Array.isArray(value.steps) || !value.steps.every(step =>
        isRecord(step) && typeof step.node === "string" && typeof step.status === "string") ||
      !isRecord(value.coverage) ||
      (value.coverage.observed_only !== undefined && typeof value.coverage.observed_only !== "boolean")) {
    throw new Error("Invalid story reply.");
  }
  return {
    id: value.id, title: value.title, chapters: value.chapters,
    steps: value.steps, coverage: value.coverage,
  };
}

export async function fetchCallStory(id: string): Promise<{ items: CallStoryHop[]; reason?: string }> {
  const value = await request("story", { id });
  if (!isRecord(value) || !Array.isArray(value.items) || !value.items.every(isEdge) ||
      (value.reason !== undefined && typeof value.reason !== "string")) {
    throw new Error("Invalid story reply.");
  }
  return { items: value.items, ...(value.reason !== undefined ? { reason: value.reason } : {}) };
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
