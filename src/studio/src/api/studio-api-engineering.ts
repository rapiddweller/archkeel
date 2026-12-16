import { type AtlasMetric, isAtlasMetric, isCount, isRecord, isStringList } from "./studio-api-records.js";
import { isLineNumber } from "./studio-api-source.js";
import { isReviewLocation } from "./studio-api-review.js";
import type { ReviewLocation } from "../model/review-model.js";
import { validFileLimit } from "./studio-api-verification.js";
import { type FileLimit, verdictWords, type VerdictWord } from "../model/verification-model.js";

type ContractLink = FileLimit & {
  effect?: "measure" | "warn";
  premise_kind?: string | null; subject?: string; window_rule?: string;
  kind: string; rule?: string | null; declaration?: string | null; component?: string | null;
  premise?: string | null; reason?: string | null; status?: string; window?: string;
  open?: boolean; gap?: string | null; path?: string; line?: number | null;
  gap_reason?: string; locations?: ReviewLocation[]; source_references?: (string | null)[];
  accepted?: number; expected?: number; declared_in?: string;
  complete?: boolean; hold_kind?: string; gap_ids?: string[];
  files_selected?: number; files_read?: number; files_unattributed?: number; component_files?: number;
  component_proven?: boolean;
  source?: string; fact_ids?: string[]; evidence?: string[];
  detail_truncated?: true; detail_row?: string;
};

const engineeringKinds = ["engineering coverage", "engineering hold", "engineering observation"] as const;

function isEngineeringKind(value: unknown) {
  return engineeringKinds.some(kind => value === kind);
}

function isEngineeringHold(value: unknown): value is { kind: string; reason: string; gap_ids: string[] } {
  return isRecord(value) && typeof value.kind === "string" && typeof value.reason === "string" &&
    isStringList(value.gap_ids);
}

function isTexts(value: unknown): value is Record<string, string> {
  return isRecord(value) && Object.values(value).every(text => typeof text === "string");
}

function isContractLink(row: unknown): row is ContractLink {
  if (isRecord(row) && row.detail_truncated === true) {
    return Object.keys(row).every(key => ["kind", "detail_truncated", "detail_row", "id", "rule"].includes(key)) &&
      typeof row.kind === "string" && typeof row.detail_row === "string" && row.detail_row.length > 0 &&
      (row.id === undefined || typeof row.id === "string") &&
      (row.rule === undefined || typeof row.rule === "string");
  }
  return isRecord(row) && typeof row.kind === "string" && validFileLimit(row) &&
    (row.effect === undefined || row.effect === "measure" || row.effect === "warn") &&
    (row.gap_reason === undefined || typeof row.gap_reason === "string") &&
    (row.locations === undefined || (Array.isArray(row.locations) && row.locations.every(isReviewLocation))) &&
    (row.source_references === undefined || (Array.isArray(row.source_references) && Array.isArray(row.locations) &&
      row.source_references.length === row.locations.length && row.source_references.every(v => v === null || typeof v === "string"))) &&
    [row.rule, row.declaration, row.component, row.premise, row.reason, row.gap, row.premise_kind].every(
      v => v == null || typeof v === "string") &&
    [row.component_proven].every(v => v === undefined || typeof v === "boolean") &&
    [row.status, row.window, row.path, row.declared_in, row.subject, row.window_rule, row.hold_kind, row.source].every(
      v => v === undefined || typeof v === "string") &&
    (row.line == null || isLineNumber(row.line)) && (row.open === undefined || typeof row.open === "boolean") &&
    [row.accepted, row.expected, row.files_selected, row.files_read, row.files_unattributed, row.component_files].every(
      v => v === undefined || isCount(v)) &&
    [row.gap_ids, row.fact_ids, row.evidence].every(v => v === undefined || isStringList(v)) &&
    (isEngineeringKind(row.kind)
      ? typeof row.rule === "string" && typeof row.complete === "boolean" && row.status === undefined &&
        (row.kind !== "engineering hold" || (typeof row.reason === "string" &&
          typeof row.hold_kind === "string" && isStringList(row.gap_ids)))
      : row.complete === undefined);
}

export function decodeBasis(data: unknown, snapshot: string, section?: "engineering") {
  if (!isRecord(data) || data.snapshot !== snapshot || data.view !== "contract" || data.untrusted !== true ||
      typeof data.documents_available !== "boolean" || typeof data.freshness !== "string" ||
      !Array.isArray(data.items) || !data.items.every(isContractLink) || !isCount(data.total) ||
      data.items.length > data.total || (data.total > 0 && data.items.length === 0) ||
      (section === "engineering" && !data.items.every(row => isEngineeringKind(row.kind))) ||
      (data.engineering_unavailable !== undefined && !isEngineeringHold(data.engineering_unavailable)) ||
      !(data.next_cursor === null || (typeof data.next_cursor === "string" && data.next_cursor &&
        data.items.length < data.total)) ||
      (data.rationales !== undefined && !isTexts(data.rationales)) ||
      data.truncated !== (data.next_cursor !== null)) throw new Error("Invalid contract evidence page.");
  return { rationales: isTexts(data.rationales) ? data.rationales : {},
    items: data.items, total: data.total, next: data.next_cursor, documents: data.documents_available,
    freshness: data.freshness, verified: data.verification_evidence_present === true,
    engineeringUnavailable: data.engineering_unavailable };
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
  | { view: "findings"; items: FileFinding[]; verified: true; unlocated: number; unavailable: null;
      check_status_counts: Partial<Record<VerdictWord, number>> }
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
    (view === "findings" ? isCount(value.unlocated) && isRecord(value.check_status_counts) &&
      Object.entries(value.check_status_counts).every(([status, count]) =>
        verdictWords.some(word => word === status) && isCount(count)) : value.unlocated === null) &&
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

export interface AtlasComponent {
  declared_interfaces?: AtlasMetric;
  id: string; label: string; part: string | null; layer: string | null;
  module_count: number; physical_lines: number; unmeasured_modules: number;
}
export interface AtlasModule {
  overview?: { id: string; label: string };
  import_targets?: AtlasMetric;
  calls_total?: number; typing_positions?: number; untyped_private_accesses?: number;
  id: string; path: string; parent: string; part: string | null;
  physical_lines: number | null; window_violations: number; gap_count: number; window_lines: number[];
}
export interface AtlasData {
  line_limit: number;
  hidden_test_paths: number;
  grants?: [string, string][];
  access_without_import_count: { source: string; target: string; covered: number; undecided: number }[];
  components: AtlasComponent[];
  modules: AtlasModule[];
  module_imports?: { source: string; target: string; count: number }[] | null;
  overview_imports?: AtlasData["module_imports"];
  currents: { source: string; target: string; count: number; covered: number; undecided: number }[];
  partial_scope: boolean; capped_evidence: boolean;
  total_violations: number | null; total_gaps: number | null; total_window_violations: number | null;
}

function isAtlas(data: unknown, snapshot: string): data is AtlasData {
  return isRecord(data) && data.snapshot === snapshot &&
    isCount(data.line_limit) && data.line_limit > 0 && isCount(data.hidden_test_paths) &&
    typeof data.partial_scope === "boolean" && typeof data.capped_evidence === "boolean" &&
    [data.total_violations, data.total_gaps, data.total_window_violations].every(n =>
      data.total_violations === null ? n === null : isCount(n)) &&
    Array.isArray(data.components) && data.components.every(c => isRecord(c) &&
      typeof c.id === "string" && typeof c.label === "string" && (c.part === null || typeof c.part === "string") &&
      (c.layer === null || typeof c.layer === "string") &&
      (c.declared_interfaces === undefined || isAtlasMetric(c.declared_interfaces)) &&
      isCount(c.module_count) && isCount(c.physical_lines) && isCount(c.unmeasured_modules)) &&
    Array.isArray(data.modules) && data.modules.every(m => isRecord(m) &&
      (m.overview === undefined || (isRecord(m.overview) && typeof m.overview.id === "string" && typeof m.overview.label === "string")) &&
      typeof m.id === "string" && typeof m.path === "string" && typeof m.parent === "string" &&
      (m.part === null || typeof m.part === "string") && (m.physical_lines === null || isCount(m.physical_lines)) &&
      (m.import_targets === undefined || isAtlasMetric(m.import_targets)) &&
      (m.calls_total === undefined || isCount(m.calls_total)) &&
      (m.typing_positions === undefined || isCount(m.typing_positions)) &&
      (m.untyped_private_accesses === undefined || isCount(m.untyped_private_accesses)) &&
      isCount(m.window_violations) && isCount(m.gap_count) && Array.isArray(m.window_lines) &&
      m.window_lines.every(isCount) && m.window_lines.length === m.window_violations) &&
    [data.module_imports, data.overview_imports].every(rows => rows == null || (Array.isArray(rows) &&
      rows.every(r => isRecord(r) && typeof r.source === "string" &&
        typeof r.target === "string" && isCount(r.count) && r.count > 0))) &&
    (data.grants === undefined || (Array.isArray(data.grants) && data.grants.every(g => isStringList(g) && g.length === 2))) &&
    Array.isArray(data.currents) && data.currents.every(r => isRecord(r) && isCount(r.count)) &&
    Array.isArray(data.access_without_import_count) && [...data.currents, ...data.access_without_import_count].every(r => isRecord(r) &&
      typeof r.source === "string" && typeof r.target === "string" &&
      isCount(r.covered) && isCount(r.undecided));
}

export function decodeAtlas(data: unknown, snapshot: string): AtlasData {
  if (!isAtlas(data, snapshot)) throw new Error("Atlas cannot read this snapshot. Refresh Studio.");
  const ids = new Set(data.components.map(c => c.id));
  if (data.grants?.some(g => g.some(id => !ids.has(id))) || data.currents.some(r => !ids.has(r.source) || !ids.has(r.target) || !r.count)) {
    throw new Error("Invalid Atlas route.");
  }
  if (data.overview_imports) {
    const groups = new Set(data.modules.map(m => m.overview?.id));
    if (groups.has(undefined) || data.overview_imports.some(r => !groups.has(r.source) || !groups.has(r.target))) throw new Error("Invalid overview endpoint.");
  }
  if (data.module_imports) {
    const modules = new Set(data.modules.map(m => m.id));
    if (modules.size !== data.modules.length ||
        data.module_imports.some(r => !modules.has(r.source) || !modules.has(r.target))) {
      throw new Error("Invalid module import endpoint.");
    }
  }
  return data;
}
