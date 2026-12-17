import { isCount, isRecord } from "./studio-api-records.js";

/** One thing that a producer could not state. Evidence of reach, never a verdict (AD-4421). */
export type Limitation = {
  readonly index: number;
  readonly producer: string;
  readonly cause: string;
  readonly producer_version: string;
  readonly reason: string;
  readonly reason_truncated: boolean;
  readonly code: string | null;
  readonly file: string | null;
  readonly line: number | null;
  readonly column: number | null;
};

export type LimitationPage = {
  readonly frame: boolean;
  readonly items: readonly Limitation[];
  readonly total: number;
  /** False when the snapshot holds no frame, or the producers did not record limitations. */
  readonly recorded: boolean;
  readonly truncated: boolean;
  readonly next_cursor: string | null;
};

const optionalCount = (value: unknown) => value === null || value === undefined || isCount(value);
const optionalText = (value: unknown) => value === null || value === undefined || typeof value === "string";

function decodeLimitation(row: unknown): Limitation | null {
  if (!isRecord(row) || !isCount(row.index) || typeof row.producer !== "string" || typeof row.cause !== "string" ||
      typeof row.producer_version !== "string" || !isRecord(row.reason) || typeof row.reason.text !== "string" || typeof row.reason.truncated !== "boolean" ||
      !optionalText(row.code) || !optionalText(row.file) || !optionalCount(row.line) || !optionalCount(row.column)) {
    return null;
  }
  return {
    index: row.index, producer: row.producer, cause: row.cause, producer_version: row.producer_version,
    reason: row.reason.text, reason_truncated: row.reason.truncated, code: row.code ?? null, file: row.file ?? null, line: row.line ?? null,
    column: row.column ?? null,
  };
}

// A wrong shape is refused, never repaired.
export function decodeLimitations(value: unknown): LimitationPage {
  if (!isRecord(value) || typeof value.frame !== "boolean" || !Array.isArray(value.items) || !isCount(value.total) || typeof value.recorded !== "boolean" || typeof value.truncated !== "boolean" ||
      (value.next_cursor !== null && typeof value.next_cursor !== "string")) {
    throw new Error("Invalid limitations page.");
  }
  const items = value.items.map(row => {
    const item = decodeLimitation(row);
    if (!item) throw new Error("Invalid limitations page.");
    return item;
  });
  return { frame: value.frame, items, total: value.total, recorded: value.recorded, truncated: value.truncated, next_cursor: value.next_cursor };
}
