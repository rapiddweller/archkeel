import { decodeBasis, decodeHotspots, decodeQuestions, type HotspotView } from "./studio-api-engineering.js";
export type { HotspotPage, HotspotView, ReviewQuestion } from "./studio-api-engineering.js";
import type {
  MapResponse, StudioArtifact, StudioCoverage, StudioEdge, StudioItem,
} from "../model/studio-model.js";
import type { CanonicalFindingsPage, GroupedFindingsPage } from "../model/review-model.js";
import type { CheckedStory, StorySummary } from "../model/story-model.js";
import { decodeSource } from "./studio-api-source.js";
import { isMapPage } from "./studio-api-map.js";
import {
  type AtlasMetric, isAtlasMetric, isCheckedStep, isCount, isCoverage, isEdge, isEvidenceSite, isIdentity, isItem, isRecord,
  isStringList, optionalString, optionalStrings,
} from "./studio-api-records.js";
import { decodeCanonicalFindingsPage, decodeGroupedFindingsPage } from "./studio-api-review.js";
import { isVerificationPage, joinRowParts } from "./studio-api-verification.js";
export { EditRejected, isEditAnswer, readContract, readContractRevision, rescanViews, sendEdit } from "./studio-api-contract.js";
export { fetchReview, type ReviewQueryArgs } from "./studio-api-review.js";
import type { Located, VerificationFinding, VerificationPage } from "../model/verification-model.js";

export interface Page<T> {
  items: T[];
  next_cursor: string | null;
  total?: number | null;
  count?: number | null;
  coverage?: StudioCoverage | null;
  snapshot?: string;
}

export type ScanProgress = { project: string; stages: string[]; current: number; elapsed: number };

async function request(
  operation: string, args: Record<string, string | number | null | undefined> = {},
  progress?: (value: ScanProgress) => void, signal?: AbortSignal,
): Promise<unknown> {
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(args)) {
    if (value != null) query.set(key, String(value));
  }
  const url = "/api/v1/" + operation + "?" + query;
  for (;;) {
    const response = await fetch(url, { signal });
    if (!response.ok) throw new Error(await response.text());
    if (response.status !== 202) return response.json();
    const value: unknown = await response.json();
    if (!progress || !isRecord(value) || typeof value.project !== "string" ||
        !isStringList(value.stages) || !isCount(value.current) || value.current >= value.stages.length ||
        !isCount(value.elapsed)) {
      throw new Error("Invalid scan progress.");
    }
    progress({ project: value.project, stages: value.stages, current: value.current, elapsed: value.elapsed });
    await new Promise(resolve => setTimeout(resolve, 750));
    signal?.throwIfAborted();
  }
}

export const fetchScopedOverview = (parent: string) => request("overview", { parent, limit: 1 });

export async function fetchBasis(args: { snapshot: string; rule?: string; component?: string; declaration?: string; cursor?: string }) {
  return decodeBasis(await request("engineering_review", { ...args, view: "contract" }), args.snapshot);
}

export type { AtlasMetric } from "./studio-api-records.js";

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
    Array.isArray(data.currents) && data.currents.every(r => isRecord(r) &&
      typeof r.source === "string" && typeof r.target === "string" && isCount(r.count) &&
      isCount(r.covered) && isCount(r.undecided));
}

export async function fetchAtlas(snapshot: string, hideTests = false): Promise<AtlasData> {
  const data = await request("atlas", { hide_tests: hideTests ? 1 : undefined });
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
export async function fetchArtifact(
  progress?: (value: ScanProgress) => void, signal?: AbortSignal, retry = false,
): Promise<StudioArtifact> {
  if (retry) {
    const response = await fetch("/api/v1/startup/retry", { method: "POST", signal });
    if (!response.ok) throw new Error(await response.text());
  }
  const value = await request("overview", { limit: 1 }, progress, signal);
  if (!isRecord(value)) throw new Error("Invalid overview reply.");
  if (!("artifact" in value)) {
    if (!isLegacyOverview(value)) throw new Error("Invalid overview reply.");
    return { kind: "verification", ...(isIdentity(value.identity) ? { identity: value.identity } : {}) };
  }
  const artifact = value.artifact;
  if (typeof artifact !== "object" || artifact === null || !("kind" in artifact) ||
      (artifact.kind !== "target" && artifact.kind !== "discovery" && artifact.kind !== "verification") ||
      ("contract_revision" in artifact && typeof artifact.contract_revision !== "string") ||
      (value.identity !== undefined && !isIdentity(value.identity))) {
    throw new Error("Invalid overview reply.");
  }
  return {
    kind: artifact.kind,
    ...("contract_revision" in artifact && typeof artifact.contract_revision === "string"
      ? { contract_revision: artifact.contract_revision } : {}),
    ...(isIdentity(value.identity) ? { identity: value.identity } : {}),
  };
}

function isLegacyOverview(value: Record<string, unknown>): boolean {
  // The overview also publishes `identity` (AD-3418). It is no part of the old four-key shape, and it must be valid.
  const keys = Object.keys(value).filter(key => key !== "identity");
  return keys.length === 4 && ["snapshot", "coverage", "items", "next_cursor"].every(key => key in value) &&
    (value.identity === undefined || isIdentity(value.identity)) &&
    typeof value.snapshot === "string" && value.snapshot.length > 0 &&
    (value.coverage === null || isCoverage(value.coverage)) &&
    Array.isArray(value.items) && value.items.every(isItem) &&
    (value.next_cursor === null ||
      (typeof value.next_cursor === "string" && value.items.length === 1 &&
        value.next_cursor === value.items[0]?.id));
}

export async function fetchSource(reference: string, limit: number, start?: number, snapshot?: string) {
  const value = await request("source", { reference, limit, start, snapshot });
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

export async function fetchRelations(args: {
  element: string; direction?: string; kind?: string; scope?: string; cursor?: string; limit: number;
}, snapshot?: string): Promise<Page<StudioEdge>> {
  const value = await request("relations", args);
  if (!isRecord(value) || (snapshot !== undefined && value.snapshot !== snapshot) || !Array.isArray(value.items) || !value.items.every(isEdge) ||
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
      (value.next_cursor !== null && (value.items.length === 0 ||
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

export async function fetchEvidence(relation: string, limit: number, cursor?: string, snapshot?: string): Promise<EvidencePage> {
  const value = await request("evidence", { relation, limit, cursor });
  const offset = cursor ? Number(cursor) : 0;
  if (!isRecord(value) || (snapshot !== undefined && value.snapshot !== snapshot) || !isEdge(value.relation) || value.relation.id !== relation ||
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

export async function fetchItem(id: string, snapshot?: string | null): Promise<StudioItem | undefined> {
  const page = itemPage(await request("search", { id, limit: 1 }), 1, snapshot);
  const [item] = page.items;
  if (page.next_cursor !== null || (page.total !== undefined && page.total !== page.items.length) ||
      (item && (item.id !== id || item.stub))) throw new Error("Invalid exact search reply.");
  return item;
}

export async function fetchSearch(args: { text: string; parent?: string; limit: number; cursor?: string }, snapshot?: string | null) {
  return itemPage(await request("search", args), args.limit, snapshot, args.cursor);
}

export async function fetchChildren(
  parent: string, limit: number, cursor?: string, snapshot?: string,
) {
  return itemPage(await request("children", { parent, limit, cursor }), limit, snapshot, cursor);
}

function itemPage(value: unknown, limit: number, snapshot?: string | null, cursor?: string): Page<StudioItem> {
  if (!isRecord(value) || (snapshot != null && value.snapshot !== snapshot) ||
      !Array.isArray(value.items) || !value.items.every(isItem) ||
      value.items.length > limit ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor)) ||
      new Set(value.items.map(item => item.id)).size !== value.items.length ||
      value.items.some(item => item.id === cursor) ||
      (value.next_cursor !== null && (value.items.length === 0 ||
        value.next_cursor !== value.items.at(-1)?.id)) ||
      (value.total !== undefined && !isCount(value.total)) ||
      (value.count !== undefined && !isCount(value.count)) ||
      (value.snapshot !== undefined && (typeof value.snapshot !== "string" || !value.snapshot)) ||
      (value.coverage !== undefined && value.coverage !== null && !isCoverage(value.coverage))) {
    throw new Error("Invalid item page.");
  }
  return {
    items: value.items, next_cursor: value.next_cursor,
    ...(value.snapshot !== undefined ? { snapshot: value.snapshot } : {}),
    ...(value.total !== undefined ? { total: value.total } : {}),
    ...(value.count !== undefined ? { count: value.count } : {}),
    ...(value.coverage !== undefined ? { coverage: value.coverage } : {}),
  };
}

export async function fetchMapPage(parent: string, view: string, cursor: string | null, limit: number): Promise<MapResponse> {
  const value = await request("map", { parent, view, cursor, limit });
  let reason = "Invalid map reply.";
  if (!isMapPage(value, parent, view, cursor, limit, why => { reason = why; })) throw new Error(reason);
  return value;
}

interface AggregatePage extends Page<StudioEdge> {
  origin_counts: { part: string | null; kind: string; source_kind: string | null; total: number; count: number }[];
}

export async function fetchAggregate(aggregate: string, limit: number, cursor?: string | null, snapshot?: string): Promise<AggregatePage> {
  const value = await request("relations", { aggregate, limit, cursor });
  if (!isRecord(value) || (snapshot !== undefined && value.snapshot !== snapshot) || !Array.isArray(value.items) || !value.items.every(isEdge) ||
      value.items.length > limit || !Array.isArray(value.origin_counts) ||
      !value.origin_counts.every(origin => isRecord(origin) &&
        (origin.part === null || typeof origin.part === "string") && typeof origin.kind === "string" &&
        (origin.source_kind === null || typeof origin.source_kind === "string") &&
        isCount(origin.total) && isCount(origin.count)) ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor)) ||
      (value.next_cursor !== null && (value.items.length === 0 ||
        value.next_cursor !== value.items.at(-1)?.id)) ||
      (value.total !== undefined && value.total !== null && !isCount(value.total)) ||
      (value.count !== undefined && value.count !== null && !isCount(value.count))) {
    throw new Error("Invalid aggregate reply.");
  }
  return {
    items: value.items, next_cursor: value.next_cursor, origin_counts: value.origin_counts,
    ...(value.total !== undefined ? { total: value.total } : {}),
    ...(value.count !== undefined ? { count: value.count } : {}),
  };
}

export interface RulePage extends Page<{ rule: string; label: string; reason?: string }> {
  verdict: { label: string; reason?: string };
  freshness: "fresh" | "stale" | "unknown";
  /** Why the verdict is not fresh: the inputs that changed, and what to do. The scan publishes them. */
  changed_inputs?: string[];
  changed_inputs_cut?: boolean;
  freshness_reason?: string;
  action?: string;
}

// One page of the published verification result, or the answer for a Discovery.
export async function fetchVerification(cursor?: string, previous = false, snapshot?: string): Promise<VerificationPage> {
  const options = { limit: 50, previous: previous ? "1" : undefined };
  const first = await request("verification", { ...options, cursor });
  // A cursor with a colon names the next part of one big row: the parts are read until the row is whole.
  const later: unknown[] = [];
  let last: unknown = first;
  while (isRecord(last) && typeof last.next_cursor === "string" && last.next_cursor.includes(":")) {
    last = await request("verification", { ...options, cursor: last.next_cursor });
    if (!isRecord(first) || !isRecord(last) || !first.snapshot || first.snapshot !== last.snapshot) throw new Error("Verification snapshot changed.");
    later.push(last);
  }
  const value = joinRowParts(first, later);
  if (snapshot !== undefined && (!isRecord(value) || value.snapshot !== snapshot)) throw new Error("Verification snapshot changed.");
  if (!isVerificationPage(value)) throw new Error("Invalid verification reply.");
  return value;
}

type ComparisonExample = Pick<VerificationFinding, "rule" | "source" | "target"> & {
  id: string;
  location: Pick<Located, "path" | "line"> | null;
};

type ComparisonGroup = { count: number; examples: readonly ComparisonExample[]; truncated: boolean };

function isComparisonGroup(group: unknown): group is ComparisonGroup {
  return isRecord(group) && isCount(group.count) && Array.isArray(group.examples) &&
    group.examples.length <= group.count && group.truncated === (group.examples.length < group.count) &&
    group.examples.every((item: unknown) => isRecord(item) && typeof item.id === "string" && item.id &&
      typeof item.rule === "string" && typeof item.source === "string" &&
      (item.target === null || typeof item.target === "string") &&
      (item.location === null || (isRecord(item.location) && typeof item.location.path === "string" &&
        isCount(item.location.line))));
}

// A rescan can move either end of the pair while the drawer is open.
export async function fetchComparison(snapshot: string, previous: string) {
  const value = await request("comparison");
  if (!isRecord(value) || value.snapshot !== snapshot || value.previous_snapshot !== previous) {
    throw new Error("The run pair changed. Reload the verification results.");
  }
  if (value.status === "not_available" && typeof value.reason === "string") {
    return { status: value.status, reason: value.reason } as const;
  }
  if (value.status !== "available" || typeof value.caution !== "string" ||
      !(value.coverage_changed === null || typeof value.coverage_changed === "boolean") ||
      !isComparisonGroup(value.newly_reported) || !isComparisonGroup(value.no_longer_reported) ||
      !isComparisonGroup(value.persisting)) throw new Error("Invalid comparison reply.");
  return {
    status: value.status, caution: value.caution, coverage_changed: value.coverage_changed,
    newly_reported: value.newly_reported, no_longer_reported: value.no_longer_reported, persisting: value.persisting,
  } as const;
}

// The run before the current one, kept by the server: null when there is none.
export async function fetchPreviousVerification(): Promise<VerificationPage | null> {
  try { return await fetchVerification(undefined, true); }
  catch (error) {
    if (error instanceof Error && error.message === "There is no previous run.") return null;
    throw error;
  }
}

export async function fetchRules(cursor?: string): Promise<RulePage> {
  const value = await request("rules", { cursor });
  if (!isRecord(value) || !Array.isArray(value.items) ||
      !value.items.every(row => isRecord(row) && typeof row.rule === "string" && typeof row.label === "string" &&
        optionalString(row.reason)) ||
      (value.freshness !== "fresh" && value.freshness !== "stale" && value.freshness !== "unknown") ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor)) ||
      (value.total !== undefined && !isCount(value.total)) ||
      (value.count !== undefined && !isCount(value.count)) ||
      !optionalStrings(value.changed_inputs) || !optionalString(value.freshness_reason) || !optionalString(value.action) ||
      (value.changed_inputs_cut !== undefined && typeof value.changed_inputs_cut !== "boolean") ||
      (value.coverage !== undefined && value.coverage !== null && !isCoverage(value.coverage))) {
    throw new Error("Invalid rules reply.");
  }
  const verdict = value.verdict;
  if (!isRecord(verdict) || typeof verdict.label !== "string" || !optionalString(verdict.reason)) {
    throw new Error("Invalid rules reply.");
  }
  return {
    items: value.items, next_cursor: value.next_cursor,
    verdict: { label: verdict.label, ...(typeof verdict.reason === "string" ? { reason: verdict.reason } : {}) },
    freshness: value.freshness,
    ...(isStringList(value.changed_inputs) ? { changed_inputs: value.changed_inputs } : {}),
    ...(typeof value.changed_inputs_cut === "boolean" ? { changed_inputs_cut: value.changed_inputs_cut } : {}),
    ...(typeof value.freshness_reason === "string" ? { freshness_reason: value.freshness_reason } : {}),
    ...(typeof value.action === "string" ? { action: value.action } : {}),
    ...(value.total !== undefined ? { total: value.total } : {}),
    ...(value.count !== undefined ? { count: value.count } : {}),
    ...(value.coverage !== undefined ? { coverage: value.coverage } : {}),
  };
}

export interface FindingPage extends Page<{ rule: string; subject: string; at?: string }> {}

// The violations of one rule, each with the place where the core found it, when the scan published one.
export async function fetchFindings(rule: string, cursor?: string): Promise<FindingPage> {
  const value = await request("findings", { rule, cursor });
  if (!isRecord(value) || !Array.isArray(value.items) ||
      !value.items.every(row => isRecord(row) && typeof row.rule === "string" && typeof row.subject === "string" &&
        optionalString(row.at)) ||
      (value.next_cursor !== null && (typeof value.next_cursor !== "string" || !value.next_cursor))) {
    throw new Error("Invalid findings reply.");
  }
  return { items: value.items, next_cursor: value.next_cursor };
}

export interface FindingsFilterArgs {
  readonly rule?: string;
  readonly component?: string;
  readonly consumer?: string;
  readonly provider?: string;
  readonly cause?: string;
  readonly cursor?: string;
  readonly limit?: number;
}

export async function fetchGroupedFindings(args: FindingsFilterArgs = {}): Promise<GroupedFindingsPage> {
  return decodeGroupedFindingsPage(await request("findings", { ...args, group_by: "pair_cause" }));
}

export async function fetchCanonicalFindings(args: FindingsFilterArgs & { match?: "pair_cause" } = {}): Promise<CanonicalFindingsPage> {
  return decodeCanonicalFindingsPage(await request("findings", { ...args }));
}

export async function fetchStories(): Promise<StorySummary[]> {
  const value = await request("stories");
  if (!isRecord(value) || !Array.isArray(value.items) ||
      !value.items.every(story => isRecord(story) && typeof story.id === "string" &&
        (story.title === undefined || typeof story.title === "string"))) {
    throw new Error("Invalid stories reply.");
  }
  return value.items;
}

export async function fetchStory(id: string): Promise<CheckedStory> {
  const value = await request("stories", { id });
  return decodeStory(value, id);
}

function decodeStory(value: unknown, id?: string): CheckedStory {
  if (!isRecord(value) || (id !== undefined && value.id !== id) || typeof value.id !== "string" ||
      typeof value.title !== "string" ||
      !Array.isArray(value.chapters) || !value.chapters.every(chapter =>
        isRecord(chapter) && typeof chapter.id === "string" && typeof chapter.title === "string") ||
      !Array.isArray(value.steps) || !value.steps.every(isCheckedStep) ||
      !isRecord(value.coverage) ||
      (value.coverage.observed_only !== undefined && typeof value.coverage.observed_only !== "boolean")) {
    throw new Error("Invalid story reply.");
  }
  return {
    id: value.id, title: value.title, chapters: value.chapters,
    snapshot: typeof value.snapshot === "string" && value.snapshot ? value.snapshot : undefined,
    steps: value.steps, coverage: value.coverage,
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
  return decodeStory(await reply.json());
}

export async function fetchEngineeringReview(snapshot: string, view: HotspotView, cursor?: string, limit = 8) {
  return decodeHotspots(await request("engineering_review", { snapshot, view, cursor, limit }), snapshot, view);
}

export async function fetchReviewQuestions(snapshot: string) {
  return decodeQuestions(await request("engineering_review", { snapshot, view: "catalog", limit: 25 }), snapshot);
}
