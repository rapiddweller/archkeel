import type { CheckedStory } from "./explorer-story-types.js";
import type { StudioArtifact, StudioCoverage } from "./studio-model.js";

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

function decodeSource(value: unknown): SourceExcerpt {
  if (typeof value === "object" && value !== null &&
      "path" in value && typeof value.path === "string" &&
      "start" in value && isLineNumber(value.start) &&
      "line" in value && isLineNumber(value.line) &&
      "lines" in value && Array.isArray(value.lines) &&
      value.lines.every((line: unknown) => typeof line === "string")) {
    const { path, start, line, lines } = value;
    if (!("truncated_lines" in value)) {
      return { path, start, line, lines, truncated_lines: null };
    }
    if (Array.isArray(value.truncated_lines) && value.truncated_lines.every(
      (number: unknown) => isLineNumber(number) && number >= start && number - start < lines.length)) {
      return { path, start, line, lines, truncated_lines: value.truncated_lines };
    }
  }
  throw new Error("Invalid source reply.");
}

export async function fetchSource(reference: string, limit: number, start?: number): Promise<SourceExcerpt> {
  const value = await api<unknown>("source", { reference, limit, start });
  return decodeSource(value);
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
