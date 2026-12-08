import type { Verification, VerificationPage } from "../model/verification-model.js";

const WORDS = ["PASS", "CONDITIONAL_PASS", "UNKNOWN", "FAIL"] as const;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function nullableText(value: unknown): boolean {
  return value === null || typeof value === "string";
}

function rows(value: unknown, check: (row: Record<string, unknown>) => boolean): boolean {
  return Array.isArray(value) && value.every(row => isRecord(row) && check(row));
}

// The reply of the query `verification`. The checks cover what the view reads: a wrong shape is refused, never repaired.
export function isVerificationPage(value: unknown): value is VerificationPage {
  if (!isRecord(value)) return false;
  const { kind, verification, next_cursor: next, freshness } = value;
  if (!isRecord(value.rationales) || !Object.values(value.rationales).every(text => typeof text === "string")) return false;
  if ((kind !== "current" && kind !== "historical" && kind !== "discovery") || !nullableText(next) ||
      (freshness !== "fresh" && freshness !== "stale" && freshness !== "unknown")) return false;
  if (verification === null) return kind === "discovery";
  return kind !== "discovery" && isVerification(verification) && verification.kind === kind;
}

function isVerification(value: unknown): value is Verification {
  if (!isRecord(value) || !WORDS.some(word => word === value.status) || typeof value.scope !== "string") return false;
  const { counts, revision } = value;
  return isRecord(counts) && WORDS.every(word => Number.isSafeInteger(counts[word]) && Number(counts[word]) >= 0) &&
    Number.isSafeInteger(value.findings_count) && Number.isSafeInteger(value.gaps_count) &&
    isRecord(revision) && nullableText(revision.git_head) && typeof revision.dirty === "boolean" &&
    rows(value.findings, row => typeof row.rule === "string" && row.status === "FAIL" &&
      nullableText(row.id) && nullableText(row.source_component) && nullableText(row.target_component) && nullableText(row.source_element) &&
      nullableText(row.target_element) && nullableText(row.source_module_element) &&
      typeof row.source === "string" && nullableText(row.target) && typeof row.cause === "string" &&
      Array.isArray(row.evidence) && rows(row.locations, place =>
        typeof place.path === "string" && Number.isSafeInteger(place.line)) && nullableText(row.guidance)) &&
    rows(value.gaps, row => typeof row.id === "string" && typeof row.reason === "string" &&
      (row.source === "collection" || row.source === "contract") && nullableText(row.rule) && nullableText(row.action)) &&
    rows(value.unknown, row => typeof row.rule === "string" && nullableText(row.why) && nullableText(row.missing)) &&
    rows(value.premises, row => typeof row.rule === "string" && typeof row.subject === "string");
}
