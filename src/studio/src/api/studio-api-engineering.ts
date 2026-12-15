import { type AtlasMetric, isAtlasMetric, isCount, isRecord, isStringList } from "./studio-api-records.js";
import { isLineNumber } from "./studio-api-source.js";

type ContractLink = {
  kind: string; rule?: string | null; declaration?: string | null; component?: string | null;
  premise?: string | null; reason?: string | null; status?: string; window?: string;
  open?: boolean; gap?: string | null; path?: string; line?: number | null;
  accepted?: number; expected?: number; declared_in?: string;
};

function isContractLink(row: unknown): row is ContractLink {
  return isRecord(row) && typeof row.kind === "string" &&
    [row.rule, row.declaration, row.component, row.premise, row.reason, row.gap].every(
      v => v == null || typeof v === "string") &&
    [row.status, row.window, row.path, row.declared_in].every(v => v === undefined || typeof v === "string") &&
    (row.line == null || isLineNumber(row.line)) && (row.open === undefined || typeof row.open === "boolean") &&
    [row.accepted, row.expected].every(v => v === undefined || isCount(v));
}

export function decodeBasis(data: unknown, snapshot: string) {
  if (!isRecord(data) || data.snapshot !== snapshot || data.view !== "contract" || data.untrusted !== true ||
      typeof data.documents_available !== "boolean" || typeof data.freshness !== "string" ||
      !Array.isArray(data.items) || !data.items.every(isContractLink) || !isCount(data.total) ||
      !(data.next_cursor === null || typeof data.next_cursor === "string") ||
      data.truncated !== (data.next_cursor !== null)) throw new Error("Invalid contract evidence page.");
  return { items: data.items, total: data.total, next: data.next_cursor, documents: data.documents_available,
    freshness: data.freshness, verified: data.verification_evidence_present === true };
}

interface FileFinding {
  count: number;
  path: string;
  module?: string;
  id: string | null;
  rule: string;
  cause: string | null;
  status: string | null;
  line: number | null;
  source: string;
  target: string | null;
  question_ids: string[];
  source_reference: string | null;
}

interface Coupling extends AtlasMetric {
  path: string;
  module: string;
  part: string | null;
  component: string | null;
}

interface Dependency {
  count: number;
  consumer: string;
  provider: string;
  covered: number | null;
  undecided: number | null;
}

export type HotspotPage = {
  snapshot: string;
  partial_scope: boolean;
  capped_evidence: boolean;
  verified: boolean;
  freshness: "fresh" | "stale" | "unknown";
  total: number;
  truncated: boolean;
  next_cursor: string | null;
} & (
  | { view: "findings"; items: FileFinding[]; verified: true; unlocated: number; unavailable: null }
  | { view: "coupling"; items: Coupling[]; unlocated: null; unavailable: number }
  | { view: "surface"; items: (AtlasMetric & {component: string})[]; unlocated: null; unavailable: number }
  | { view: "dependencies"; items: Dependency[]; unlocated: null; unavailable: null }
);

export type HotspotView = HotspotPage["view"];

export interface ReviewQuestion {
  id: string;
  title: string;
  view: string;
  principles: string[];
  ask: string;
  probe: string;
  method: string;
  evidence: string;
  kinds: string[];
  tools: string[];
}

function nullableText(value: unknown) {
  return value === null || typeof value === "string";
}

// A mixed row could expose an action from a different view, even when all required fields exist.
const findingFields = ["rule", "line", "cause", "source", "target", "source_reference", "id", "status", "question_ids"];
const dependencyFields = ["consumer", "provider", "covered", "undecided"];

function validRow(item: unknown, view: HotspotView, verified: boolean) {
  if (!isRecord(item)) return false;
  if (view !== "findings" && findingFields.some(key => key in item)) return false;
  if (view !== "dependencies" && dependencyFields.some(key => key in item)) return false;
  if ((view === "dependencies" || view === "surface") && ("module" in item || "path" in item)) return false;
  if ((view === "findings" || view === "dependencies") &&
      ("level" in item || "lower_bound" in item || "component" in item)) return false;
  if (view !== "coupling" && "part" in item) return false;
  switch (view) {
    case "findings":
      return isCount(item.count) && typeof item.path === "string" && typeof item.rule === "string" &&
        nullableText(item.cause) && nullableText(item.status) && nullableText(item.id) &&
        (item.line === null ? item.source_reference === null : isLineNumber(item.line)) &&
        typeof item.source === "string" && nullableText(item.target) && isStringList(item.question_ids) &&
        nullableText(item.source_reference) && (item.module === undefined || typeof item.module === "string");
    case "dependencies":
      return isCount(item.count) && typeof item.consumer === "string" && typeof item.provider === "string" &&
        (verified ? isCount(item.covered) && isCount(item.undecided) : item.covered === null && item.undecided === null);
    case "coupling":
      return typeof item.path === "string" && typeof item.module === "string" &&
        nullableText(item.part) && nullableText(item.component) && isAtlasMetric(item);
    case "surface":
      return typeof item.component === "string" && isAtlasMetric(item);
  }
}

function page(value: unknown, snapshot: string, view: HotspotView): value is HotspotPage {
  return isRecord(value) && value.snapshot === snapshot && value.view === view &&
    typeof value.partial_scope === "boolean" && typeof value.capped_evidence === "boolean" &&
    typeof value.verified === "boolean" && (view !== "findings" || value.verified) &&
    (value.freshness === "fresh" || value.freshness === "stale" || value.freshness === "unknown") &&
    (view === "findings" ? isCount(value.unlocated) : value.unlocated === null) &&
    (view === "surface" || view === "coupling" ? isCount(value.unavailable) : value.unavailable === null) &&
    isCount(value.total) && typeof value.truncated === "boolean" && nullableText(value.next_cursor) &&
    Array.isArray(value.items) && value.items.length <= value.total &&
    value.items.every(item => validRow(item, view, value.verified === true));
}

export function decodeHotspots(value: unknown, snapshot: string, view: HotspotView): HotspotPage | { reason: string } {
  if (page(value, snapshot, view)) return value;
  if (isRecord(value) && value.snapshot === snapshot && value.status === "not_available" &&
      typeof value.reason === "string") return { reason: value.reason };
  throw new Error("Hotspots unavailable. Check the snapshot and retry.");
}

export function decodeQuestions(value: unknown, snapshot: string): ReviewQuestion[] {
  if (!isRecord(value) || value.snapshot !== snapshot || value.view !== "catalog" ||
      value.truncated !== false || value.next_cursor !== null || !Array.isArray(value.items) ||
      value.items.length !== value.total || !value.items.every(row => isRecord(row) &&
        typeof row.id === "string" && typeof row.title === "string" && typeof row.view === "string" &&
        typeof row.ask === "string" && typeof row.probe === "string" && isStringList(row.principles) &&
        typeof row.method === "string" && typeof row.evidence === "string" &&
        isStringList(row.tools) && isStringList(row.kinds))) {
    throw new Error("Incomplete review guide. Check the snapshot and retry.");
  }
  return value.items;
}
