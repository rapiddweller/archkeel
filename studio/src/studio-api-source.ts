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
