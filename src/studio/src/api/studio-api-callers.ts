import { isCount, isRecord, isStringList } from "./studio-api-records.js";
import { isLineNumber } from "./studio-api-source.js";

export type CallerUnavailableReason = "missing_from_scan" | "changed_since_scan" | "not_on_page";
export type CallerSourceState = "snapshot" | "index_only" | "file_changed";

/** One written call of the definition, with its line of source when the file is unchanged. */
export interface CallerSite {
  relation: string; caller: string; caller_name: string; on_page: boolean;
  path: string | null; line: number | null;
  enclosing_name?: string; unavailable_reason?: CallerUnavailableReason;
  source_state?: CallerSourceState; source_reference?: string;
  callee?: string | null; callee_name?: string | null;
  expression?: string | null; binding_kind?: string | null;
  declaration_id?: string; declaration_name?: string; declaration_origin?: "snapshot" | "index";
  resolution: string; detail: string | null; text: string | null; text_cut: boolean;
}

/** A written call with the same name and no known target. It is no proof of a caller. */
export interface UnlinkedCall { id: string; path: string; line: number; expression: string; expression_cut: boolean; reason: string | null }

/** Why calls of a part are missing. A part without linked calls comes first. */
export interface CallLimitation { part: string | null; reason: string }

export interface CallerList {
  state: "complete";
  index: string;
  direction?: "in" | "out";
  /** The snapshot that the server compared. The page can show an older one. */
  snapshot: string;
  checked_at: string;
  changed: boolean;
  indexed: boolean;
  items: CallerSite[];
  total: number;
  counts?: { direct: number; partial: number; snapshot: number; index: number; candidate: number; unknown: number };
  next_cursor: string | null;
  gaps: string[];
  limitations: CallLimitation[];
  limitations_total: number;
  unlinked: { total: number; truncated: boolean; items: UnlinkedCall[] } | null;
}

export type Callers =
  | { state: "unavailable" }
  | { state: "building" }
  | { state: "failed"; error: string }
  | CallerList;

const isText = (value: unknown): value is string => typeof value === "string";
const isTextOrNull = (value: unknown): value is string | null => value === null || isText(value);

function isUnavailableReason(value: unknown): value is CallerUnavailableReason {
  return value === "missing_from_scan" || value === "changed_since_scan" || value === "not_on_page";
}

function isSourceState(value: unknown): value is CallerSourceState {
  return value === "snapshot" || value === "index_only" || value === "file_changed";
}

function isSite(value: unknown): value is CallerSite {
  return isRecord(value) && isText(value.relation) && !!value.relation && isText(value.caller) && isText(value.caller_name) &&
    typeof value.on_page === "boolean" && isText(value.path) && isLineNumber(value.line) && isText(value.resolution) &&
    (value.on_page
      ? value.enclosing_name === undefined && value.unavailable_reason === undefined &&
        value.source_reference === undefined && value.source_state === undefined
      : (value.enclosing_name === undefined || (isText(value.enclosing_name) && value.enclosing_name.length > 0)) &&
        (value.unavailable_reason === undefined || isUnavailableReason(value.unavailable_reason)) &&
        (value.source_state === undefined || isSourceState(value.source_state)) &&
        (value.source_state === "snapshot"
          ? isText(value.source_reference) && value.source_reference.length > 0 && isText(value.text)
          : value.source_reference === undefined)) &&
    ((value.declaration_id === undefined && value.declaration_origin === undefined) ||
      (isText(value.declaration_id) && value.declaration_id.length > 0 &&
        (value.declaration_origin === "snapshot" || value.declaration_origin === "index") &&
        value.resolution !== "resolved" && value.resolution !== "local" && value.resolution !== "partially_resolved")) &&
    isTextOrNull(value.detail) && isTextOrNull(value.text) && typeof value.text_cut === "boolean";
}

function isOutgoingSite(value: unknown): value is CallerSite {
  const hasLocation = isRecord(value) &&
    ((value.path === null && value.line === null) ||
      (isText(value.path) && value.path.length > 0 && isLineNumber(value.line)));
  const hasDeclaration = isRecord(value) &&
    ((value.declaration_id === undefined && value.declaration_name === undefined &&
      value.declaration_origin === undefined) ||
      (value.callee === null && isText(value.declaration_id) && value.declaration_id.length > 0 &&
        isText(value.declaration_name) && value.declaration_name.length > 0 &&
        (value.declaration_origin === "snapshot" || value.declaration_origin === "index") &&
        value.resolution !== "resolved" && value.resolution !== "local" &&
        value.resolution !== "partially_resolved"));
  return isRecord(value) && isText(value.relation) && !!value.relation &&
    isText(value.caller) && isText(value.caller_name) &&
    isTextOrNull(value.callee) && isTextOrNull(value.callee_name) &&
    typeof value.on_page === "boolean" && hasLocation && isText(value.resolution) &&
    isTextOrNull(value.expression) && isTextOrNull(value.binding_kind) &&
    isTextOrNull(value.detail) && hasDeclaration &&
    isTextOrNull(value.text) && typeof value.text_cut === "boolean";
}

function isOutgoingCounts(value: unknown, total: number): value is NonNullable<CallerList["counts"]> {
  if (!isRecord(value)) return false;
  const keys = ["direct", "partial", "snapshot", "index", "candidate", "unknown"] as const;
  if (!keys.every(key => isCount(value[key]))) return false;
  return keys.reduce((sum, key) => sum + (value[key] as number), 0) === total;
}

const ZERO_COUNTS = { direct: 0, partial: 0, snapshot: 0, index: 0, candidate: 0, unknown: 0 };

function isUnlinked(value: unknown): value is UnlinkedCall {
  return isRecord(value) && isText(value.id) && isText(value.path) && isLineNumber(value.line) &&
    isText(value.expression) && typeof value.expression_cut === "boolean" && isTextOrNull(value.reason);
}

function isLimitation(value: unknown): value is CallLimitation {
  return isRecord(value) && isTextOrNull(value.part) && isText(value.reason);
}

function unlinkedCalls(value: unknown): CallerList["unlinked"] {
  if (value === undefined) return null;
  if (isRecord(value) && isCount(value.total) && typeof value.truncated === "boolean" &&
      Array.isArray(value.items) && value.items.every(isUnlinked)) {
    return { total: value.total, truncated: value.truncated, items: value.items };
  }
  throw new Error("Invalid callers reply.");
}

export function decodeCallers(value: unknown): Callers {
  if (isRecord(value)) {
    if (value.index_state === "unavailable") return { state: "unavailable" };
    if (value.index_state === "building") return { state: "building" };
    if (value.index_state === "failed" && isText(value.error)) return { state: "failed", error: value.error };
    if (value.index_state === "complete" && isText(value.index) && isText(value.snapshot) && isText(value.checked_at) &&
        isTextOrNull(value.page_change) &&
        (value.direction === undefined || value.direction === "in" || value.direction === "out")) {
      const outgoing = value.direction === "out";
      const known = {
        state: "complete", index: value.index, snapshot: value.snapshot, checked_at: value.checked_at,
        changed: value.page_change !== null, ...(outgoing ? { direction: "out" as const } : {}),
      } as const;
      if (value.reason === "not_indexed") {
        return {
          ...known, indexed: false, items: [], total: 0, next_cursor: null, gaps: [],
          limitations: [], limitations_total: 0, unlinked: null,
          ...(outgoing ? { counts: ZERO_COUNTS } : {}),
        };
      }
      const validItem = outgoing ? isOutgoingSite : isSite;
      if (value.reason === null && Array.isArray(value.items) && isCount(value.total) &&
          value.items.every(validItem) && (!outgoing || isOutgoingCounts(value.counts, value.total)) &&
          value.items.length <= value.total &&
          new Set(value.items.map(site => site.relation)).size === value.items.length &&
          (value.next_cursor === null || (isText(value.next_cursor) && !!value.next_cursor && value.items.length > 0)) &&
          isStringList(value.gaps) &&
          Array.isArray(value.limitations) && value.limitations.every(isLimitation) && isCount(value.limitations_total)) {
        return {
          ...known, indexed: true, items: value.items, total: value.total, next_cursor: value.next_cursor,
          gaps: value.gaps, limitations: value.limitations, limitations_total: value.limitations_total,
          unlinked: outgoing ? null : unlinkedCalls(value.unlinked),
          ...(outgoing ? { counts: value.counts as NonNullable<CallerList["counts"]> } : {}),
        };
      }
    }
  }
  throw new Error("Invalid callers reply.");
}

/** Ask for the incoming or outgoing calls of one element. The first request can start the index build. */
export async function fetchCallers(
  element: string, options: { cursor?: string; retry?: boolean; direction?: "in" | "out"; limit?: number }, signal: AbortSignal,
): Promise<Callers> {
  const query = new URLSearchParams({ element });
  if (options.direction === "out") query.set("direction", "out");
  if (options.cursor) query.set("cursor", options.cursor);
  if (options.limit !== undefined) query.set("limit", String(options.limit));
  if (options.retry) query.set("retry", "1");
  const response = await fetch(`/api/v1/callers?${query}`, { signal });
  if (!response.ok) throw new Error(await response.text());
  const answer = decodeCallers(await response.json());
  if (answer.state === "complete" && options.direction === "out") {
    if (answer.direction !== "out") {
      throw new Error("Expected an outgoing call reply.");
    }
    if (answer.items.some(site => site.caller !== element)) {
      throw new Error("The outgoing call sites refer to a different caller.");
    }
  }
  if (answer.state === "complete" && options.direction !== "out") {
    if (answer.direction === "out") {
      throw new Error("Expected an incoming call reply.");
    }
    if (answer.items.some(site => site.declaration_id !== undefined && site.declaration_id !== element)) {
      throw new Error("The call sites refer to a different declaration.");
    }
  }
  return answer;
}
