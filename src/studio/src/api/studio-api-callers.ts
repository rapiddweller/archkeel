import { isCount, isRecord, isStringList } from "./studio-api-records.js";
import { isLineNumber } from "./studio-api-source.js";

/** One written call of the definition, with its line of source when the file is unchanged. */
export interface CallerSite {
  relation: string; caller: string; caller_name: string; on_page: boolean; path: string; line: number;
  declaration_id?: string; declaration_origin?: "snapshot" | "index";
  resolution: string; detail: string | null; text: string | null; text_cut: boolean;
}

/** A written call with the same name and no known target. It is no proof of a caller. */
export interface UnlinkedCall { id: string; path: string; line: number; expression: string; expression_cut: boolean; reason: string | null }

/** Why calls of a part are missing. A part without linked calls comes first. */
export interface CallLimitation { part: string | null; reason: string }

export interface CallerList {
  state: "complete";
  index: string;
  /** The snapshot that the server compared. The page can show an older one. */
  snapshot: string;
  checked_at: string;
  changed: boolean;
  indexed: boolean;
  items: CallerSite[];
  total: number;
  next_cursor: string | null;
  gaps: string[];
  limitations: CallLimitation[];
  limitations_total: number;
  unlinked: { total: number; truncated: boolean; items: UnlinkedCall[] } | null;
}

export type Callers = { state: "building" } | { state: "failed"; error: string } | CallerList;

const isText = (value: unknown): value is string => typeof value === "string";
const isTextOrNull = (value: unknown): value is string | null => value === null || isText(value);

function isSite(value: unknown): value is CallerSite {
  return isRecord(value) && isText(value.relation) && !!value.relation && isText(value.caller) && isText(value.caller_name) &&
    typeof value.on_page === "boolean" && isText(value.path) && isLineNumber(value.line) && isText(value.resolution) &&
    ((value.declaration_id === undefined && value.declaration_origin === undefined) ||
      (isText(value.declaration_id) && value.declaration_id.length > 0 &&
        (value.declaration_origin === "snapshot" || value.declaration_origin === "index") &&
        value.resolution !== "resolved" && value.resolution !== "local" && value.resolution !== "partially_resolved")) &&
    isTextOrNull(value.detail) && isTextOrNull(value.text) && typeof value.text_cut === "boolean";
}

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
    if (value.index_state === "building") return { state: "building" };
    if (value.index_state === "failed" && isText(value.error)) return { state: "failed", error: value.error };
    if (value.index_state === "complete" && isText(value.index) && isText(value.snapshot) && isText(value.checked_at) &&
        isTextOrNull(value.page_change)) {
      const known = { state: "complete", index: value.index, snapshot: value.snapshot, checked_at: value.checked_at,
        changed: value.page_change !== null } as const;
      if (value.reason === "not_indexed") {
        return { ...known, indexed: false, items: [], total: 0, next_cursor: null, gaps: [],
          limitations: [], limitations_total: 0, unlinked: null };
      }
      if (value.reason === null && Array.isArray(value.items) && value.items.every(isSite) && isCount(value.total) &&
          value.items.length <= value.total &&
          new Set(value.items.map(site => site.relation)).size === value.items.length &&
          (value.next_cursor === null || (isText(value.next_cursor) && !!value.next_cursor && value.items.length > 0)) &&
          isStringList(value.gaps) &&
          Array.isArray(value.limitations) && value.limitations.every(isLimitation) && isCount(value.limitations_total)) {
        return { ...known, indexed: true, items: value.items, total: value.total, next_cursor: value.next_cursor,
          gaps: value.gaps, limitations: value.limitations, limitations_total: value.limitations_total, unlinked: unlinkedCalls(value.unlinked) };
      }
    }
  }
  throw new Error("Invalid callers reply.");
}

/** Ask for the callers of one element. The first request can start the code index build. */
export async function fetchCallers(
  element: string, options: { cursor?: string; retry?: boolean }, signal: AbortSignal,
): Promise<Callers> {
  const query = new URLSearchParams({ element });
  if (options.cursor) query.set("cursor", options.cursor);
  if (options.retry) query.set("retry", "1");
  const response = await fetch(`/api/v1/callers?${query}`, { signal });
  if (!response.ok) throw new Error(await response.text());
  const answer = decodeCallers(await response.json());
  if (answer.state === "complete" && answer.items.some(site =>
    site.declaration_id !== undefined && site.declaration_id !== element)) {
    throw new Error("The call sites refer to a different declaration.");
  }
  return answer;
}
