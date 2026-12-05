import type { CheckedStory } from "./explorer-story-types.js";
import type { StudioArtifact, StudioCoverage, StudioEdge } from "./studio-model.js";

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
