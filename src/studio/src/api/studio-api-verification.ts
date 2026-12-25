import { verdictWords as WORDS, type Verification, type VerificationPage } from "../model/verification-model.js";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function nullableText(value: unknown): boolean {
  return value === null || typeof value === "string";
}

function nonNegInt(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
}

export function validFileLimit(row: Record<string, unknown>): boolean {
  if (row.max === undefined && row.limit_scope === undefined) {
    return row.value === undefined || nonNegInt(row.value);
  }
  return nonNegInt(row.value) && nonNegInt(row.max) && row.max > 0 &&
    typeof row.metric === "string" && typeof row.unit === "string" && typeof row.limit_scope === "string";
}

function rows(value: unknown, check: (row: Record<string, unknown>) => boolean): boolean {
  return Array.isArray(value) && value.every(row => isRecord(row) && check(row));
}

function locatedRow(row: Record<string, unknown>): boolean {
  const { locations, source_references: references } = row;
  return rows(locations, place => typeof place.path === "string" && Number.isSafeInteger(place.line)) &&
    (references === undefined || (Array.isArray(references) && Array.isArray(locations) &&
      references.length === locations.length && references.every(nullableText)));
}

// The reply of the query `verification`. The checks cover what the view reads: a wrong shape is refused, never repaired.
export function isVerificationPage(value: unknown): value is VerificationPage {
  if (!isRecord(value)) return false;
  if (value.snapshot !== undefined && (typeof value.snapshot !== "string" || !value.snapshot)) return false;
  const holds = value.target_holds;
  if (holds !== undefined && (!isRecord(holds) || !Array.isArray(holds.items) || !nonNegInt(holds.total) ||
      typeof holds.truncated !== "boolean" || typeof holds.total !== "number" || holds.items.length > holds.total ||
      !holds.items.every(isTargetHold))) return false;
  const { kind, verification, next_cursor: next, freshness } = value;
  if (!isRecord(value.rationales) || !Object.values(value.rationales).every(text => typeof text === "string")) return false;
  if (typeof value.identity_known !== "boolean" || (value.run_at !== null && typeof value.run_at !== "number")) return false;
  if (value.has_previous !== undefined && typeof value.has_previous !== "boolean") return false;
  if (value.previous_snapshot !== undefined && (typeof value.previous_snapshot !== "string" || !value.previous_snapshot)) return false;
  if ((kind !== "current" && kind !== "historical" && kind !== "discovery") || !nullableText(next) ||
      (freshness !== "fresh" && freshness !== "stale" && freshness !== "unknown")) return false;
  if (value.changed_inputs !== undefined &&
      (!Array.isArray(value.changed_inputs) || !value.changed_inputs.every(item => typeof item === "string"))) return false;
  if (value.changed_inputs_cut !== undefined && typeof value.changed_inputs_cut !== "boolean") return false;
  if (value.freshness_reason !== undefined && typeof value.freshness_reason !== "string") return false;
  if (value.contract_state !== undefined && typeof value.contract_state !== "string") return false;
  if (value.action !== undefined && typeof value.action !== "string") return false;
  if (verification === null) return kind === "discovery";
  return kind !== "discovery" && isVerification(verification) && verification.kind === kind;
}

// A later page with a freshness is refused: it would be a second statement about the inputs.
export function isLaterVerificationPage(value: unknown): value is Omit<VerificationPage, "kind" | "freshness"> {
  if (!isRecord(value) || !isRecord(value.verification) || "kind" in value || "freshness" in value) return false;
  const kind = "historical";
  return isVerificationPage({ ...value, kind, freshness: "unknown", verification: { ...value.verification, kind } });
}

function isTargetHold(row: unknown): boolean {
  if (!isRecord(row) || typeof row.fact_id !== "string" || !row.fact_id || typeof row.source !== "string" ||
      !row.source || !nullableText(row.part) || !Array.isArray(row.evidence) ||
      typeof row.evidence_total !== "number" || !nonNegInt(row.evidence_total) ||
      row.evidence.length > row.evidence_total || row.evidence_truncated !== (row.evidence_total > row.evidence.length)) return false;
  return row.evidence.every((site: unknown) => {
    if (!isRecord(site) || typeof site.id !== "string" || !site.id || !nullableText(site.part)) return false;
    const loc = site.location;
    return loc === null || (typeof row.part === "string" && !!row.part && row.part === site.part &&
      isRecord(loc) && typeof loc.path === "string" && !!loc.path && typeof loc.line === "number" &&
      Number.isSafeInteger(loc.line) && loc.line > 0 && nullableText(loc.reference));
  });
}

function strings(value: unknown): boolean {
  return Array.isArray(value) && value.every(item => typeof item === "string");
}

function isStream(state: unknown): boolean {
  return state === "complete" || state === "partial" || state === "not_requested" || state === "unsupported";
}

function isVerification(value: unknown): value is Verification {
  if (!isRecord(value) || !WORDS.some(word => word === value.status) || typeof value.scope !== "string") return false;
  if (value.contract_mode !== undefined && value.contract_mode !== "structural" &&
      value.contract_mode !== "static_structure") return false;
  const { counts, revision, gap_breakdown: gapBreakdown } = value;
  return isRecord(counts) && WORDS.every(word => nonNegInt(counts[word])) &&
    (value.declared_rules_count === undefined || nonNegInt(value.declared_rules_count)) &&
    (value.builtin_checks_count === undefined || nonNegInt(value.builtin_checks_count)) &&
    (value.evaluated_rules_count === undefined || nonNegInt(value.evaluated_rules_count)) &&
    (value.coverage === undefined || rows(value.coverage, ({part, states}) =>
      nullableText(part) && (states === null || (isRecord(states) &&
        isStream(states.source) && isStream(states.windows) && isStream(states.source_calls))))) &&
    (value.access_causes === undefined || rows(value.access_causes, row =>
      nonNegInt(row.count) && row.count > 0 && locatedRow(row) && isRecord(row.example) &&
      typeof row.example.rule === "string" && nullableText(row.example.reason) &&
      typeof row.example.source_component === "string" && typeof row.example.target_component === "string" &&
      strings(row.example.evidence))) &&
    [value.undecided_accesses, value.undecided_evidence_ids, value.applied_premises, value.shared_window_gap_ids]
      .every(count => count === undefined || nonNegInt(count)) &&
    nonNegInt(value.findings_count) && nonNegInt(value.gaps_count) &&
    (gapBreakdown === undefined || (isRecord(gapBreakdown) &&
      nonNegInt(gapBreakdown.collection) && nonNegInt(gapBreakdown.contract) &&
      gapBreakdown.collection + gapBreakdown.contract === value.gaps_count)) &&
    isRecord(revision) && nullableText(revision.git_head) && typeof revision.dirty === "boolean" &&
    (revision.contract_revision === undefined || nullableText(revision.contract_revision)) &&
    rows(value.findings, row => typeof row.rule === "string" && row.status === "FAIL" &&
      nullableText(row.id) && nullableText(row.source_component) && nullableText(row.target_component) && nullableText(row.source_element) &&
      nullableText(row.target_element) && nullableText(row.source_module_element) &&
      typeof row.source === "string" && nullableText(row.target) && typeof row.cause === "string" && validFileLimit(row) &&
      (row.path === undefined || rows(row.path, step => typeof step.from === "string" && typeof step.to === "string" &&
        (step.possible === undefined || typeof step.possible === "boolean") &&
        (step.imports === undefined || nonNegInt(step.imports)) && (step.locations === undefined || locatedRow(step)))) &&
      Array.isArray(row.evidence) && locatedRow(row) && nullableText(row.guidance)) &&
    rows(value.gaps, row => typeof row.id === "string" && typeof row.reason === "string" &&
      (row.detail === undefined || nullableText(row.detail)) &&
      ((row.diagnostic_group === undefined && row.diagnostic_total === undefined) ||
        (typeof row.diagnostic_group === "string" && typeof row.detail === "string" &&
          nonNegInt(row.diagnostic_total) && row.diagnostic_total > 1)) &&
      (row.affected_rules === undefined || strings(row.affected_rules)) &&
      (row.evidence === undefined || strings(row.evidence)) &&
      ((row.locations === undefined && row.source_references === undefined) || locatedRow(row)) &&
      (row.source === "collection" || row.source === "contract") && nullableText(row.rule) && nullableText(row.action)) &&
    rows(value.unknown, row => typeof row.rule === "string" && nullableText(row.why) && nullableText(row.missing)) &&
    rows(value.premises, row => typeof row.rule === "string" && typeof row.subject === "string") &&
    rows(value.rules, row => typeof row.id === "string" && typeof row.kind === "string" &&
      (row.origin === undefined || row.origin === "declared" || row.origin === "built_in") &&
      WORDS.some(word => word === row.status) && nullableText(row.rationale));
}

// A row that is too big for one answer comes in parts: `{row_part: {offset, text}}` at its place in the list, and
// the next parts in the next answers. The texts of a list join to one row, which is read again as JSON.
export function joinRowParts(first: unknown, later: readonly unknown[]): unknown {
  if (!isRecord(first) || !isRecord(first.verification)) return first;
  const topology = Symbol("target_holds");
  const texts = new Map<string | symbol, string>();
  const collect = (answer: unknown) => {
    if (!isRecord(answer) || !isRecord(answer.verification)) return;
    const fields: [string | symbol, unknown][] = Object.entries(answer.verification);
    if (isRecord(answer.target_holds)) fields.push([topology, answer.target_holds.items]);
    for (const [name, list] of fields) {
      for (const row of Array.isArray(list) ? list : []) {
        if (isRecord(row) && isRecord(row.row_part) && typeof row.row_part.text === "string") {
          texts.set(name, (texts.get(name) ?? "") + row.row_part.text);
        }
      }
    }
  };
  [first, ...later].forEach(collect);
  if (texts.size === 0) return first;
  const verification: Record<string, unknown> = { ...first.verification };
  function restore(name: string | symbol, list: unknown[]) {
    return list.map(row => isRecord(row) && isRecord(row.row_part)
      ? JSON.parse(texts.get(name) ?? "null") as unknown : row);
  }
  for (const [name, list] of Object.entries(verification)) {
    if (Array.isArray(list)) {
      verification[name] = restore(name, list);
    }
  }
  const last = later.length > 0 ? later[later.length - 1] : first;
  const targetHolds = first.target_holds;
  const extra = isRecord(targetHolds) && Array.isArray(targetHolds.items)
    ? { target_holds: { ...targetHolds, items: restore(topology, targetHolds.items) } } : {};
  return { ...first, ...extra, verification, next_cursor: isRecord(last) ? last.next_cursor : null };
}
