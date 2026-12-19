import type { RelationKind, Resolution } from "../model/studio-model.js";
interface SourceExcerpt {
  path: string;
  start: number;
  line: number;
  lines: string[];
  truncated_lines: number[] | null;
}

export function isLineNumber(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value > 0;
}

export function decodeSource(value: unknown, limit: number, requestedStart?: number): SourceExcerpt {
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

// The compiler checks that each record holds exactly the values of its type.
const relationKinds: Record<RelationKind, true> = {
  requires: true, interface: true, import: true, import_site: true, call: true, source_call: true, inferred_receiver: true,
};
const resolutions: Record<Resolution, true> = {
  resolved: true, partially_resolved: true, unresolved: true, unknown: true, decided: true,
  local: true, external: true, builtin: true, candidate: true, declared: true, source_candidate: true,
};

export function isRelationKind(value: unknown): value is RelationKind {
  return typeof value === "string" && Object.hasOwn(relationKinds, value);
}

export function isResolution(value: unknown): value is Resolution {
  return typeof value === "string" && Object.hasOwn(resolutions, value);
}
