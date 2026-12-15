import { isCount, isRecord, isStringList } from "./studio-api-records.js";

export type HotspotView = "findings" | "coupling" | "surface" | "dependencies";
export interface HotspotRow {
  count: number;
  path?: string;
  module?: string | null;
  component?: string | null;
  lower_bound?: boolean;
  id?: string | null;
  rule?: string;
  cause?: string | null;
  status?: string | null;
  line?: number | null;
  source?: string;
  target?: string | null;
  question_ids?: string[];
  source_reference?: string | null;
  consumer?: string;
  provider?: string;
  covered?: number | null;
  undecided?: number | null;
}

export interface HotspotPage {
  snapshot: string;
  view: HotspotView;
  partial_scope: boolean;
  capped_evidence: boolean;
  verified: boolean;
  freshness: "fresh" | "stale" | "unknown";
  unlocated: number | null;
  unavailable: number | null;
  items: HotspotRow[];
  total: number;
  truncated: boolean;
  next_cursor: string | null;
}

export interface ReviewQuestion {
  id: string;
  title: string;
  view: string;
  principles: string[];
  ask: string;
  probe: string;
  kinds: string[];
  tools: string[];
}

function nullableText(value: unknown) {
  return value === null || typeof value === "string";
}

function measurement(value: unknown) {
  return value === null || isCount(value);
}

function validRow(item: unknown, view: HotspotView, verified: boolean): item is HotspotRow {
  if (!isRecord(item) || !isCount(item.count)) return false;
  if (view !== "findings" && ["rule", "line", "cause", "source", "target", "source_reference",
      "id", "status", "question_ids"].some(field => field in item)) return false;
  if (view !== "dependencies" && ("consumer" in item || "provider" in item)) return false;
  if ((view === "dependencies" || view === "surface") && ("module" in item || "path" in item)) return false;
  switch (view) {
    case "findings": return typeof item.path === "string" && typeof item.rule === "string" &&
      nullableText(item.cause) && nullableText(item.status) && nullableText(item.id) && (item.line === null || (isCount(item.line) && item.line > 0)) &&
      typeof item.source === "string" && nullableText(item.target) && isStringList(item.question_ids) &&
      nullableText(item.source_reference) && (item.module === undefined || nullableText(item.module));
    case "dependencies": return typeof item.consumer === "string" && typeof item.provider === "string" &&
      (verified ? measurement(item.covered) && measurement(item.undecided) :
        item.covered === null && item.undecided === null);
    case "coupling": return typeof item.path === "string" && typeof item.module === "string" &&
      nullableText(item.component) && typeof item.lower_bound === "boolean";
    case "surface": return typeof item.component === "string" && typeof item.lower_bound === "boolean";
  }
}

function page(value: unknown, snapshot: string, view: HotspotView): value is HotspotPage {
  return isRecord(value) && value.snapshot === snapshot && value.view === view &&
    typeof value.partial_scope === "boolean" && typeof value.capped_evidence === "boolean" &&
    typeof value.verified === "boolean" && (view !== "findings" || value.verified) &&
    (value.freshness === "fresh" || value.freshness === "stale" || value.freshness === "unknown") &&
    measurement(value.unlocated) && measurement(value.unavailable) &&
    isCount(value.total) && typeof value.truncated === "boolean" && nullableText(value.next_cursor) &&
    Array.isArray(value.items) && value.items.length <= value.total &&
    value.items.every(item => validRow(item, view, value.verified === true));
}

export function decodeHotspots(value: unknown, snapshot: string, view: HotspotView): HotspotPage {
  if (page(value, snapshot, view)) return value;
  if (isRecord(value) && value.snapshot === snapshot && value.status === "not_available" &&
      typeof value.reason === "string") throw new Error(value.reason);
  throw new Error("Hotspots unavailable. Check the snapshot and retry.");
}

export function decodeQuestions(value: unknown, snapshot: string): ReviewQuestion[] {
  if (!isRecord(value) || value.snapshot !== snapshot || value.view !== "catalog" ||
      value.truncated !== false || value.next_cursor !== null || !Array.isArray(value.items) ||
      value.items.length !== value.total || !value.items.every(row => isRecord(row) &&
        typeof row.id === "string" && typeof row.title === "string" && typeof row.view === "string" &&
        typeof row.ask === "string" && typeof row.probe === "string" && isStringList(row.principles) &&
        isStringList(row.tools) && isStringList(row.kinds))) {
    throw new Error("Incomplete review guide. Check the snapshot and retry.");
  }
  return value.items;
}
