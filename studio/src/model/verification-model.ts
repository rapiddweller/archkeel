// The verification result that Studio shows: the key `verification` of the stored frame, as the core publishes it
// (native/report/src/verification.rs). The client reads these fields and decides, counts and invents nothing.
export type VerdictWord = "PASS" | "CONDITIONAL_PASS" | "UNKNOWN" | "FAIL";

// `current`: the snapshot matches the tree now. `historical`: it does not, or its identity is not known.
// `discovery`: a scan without a verdict.
export type SnapshotKind = "current" | "historical" | "discovery";

export interface Located {
  path: string;
  line: number;
  column: number | null;
  end_line: number | null;
}

// A proven violation.
export interface VerificationFinding {
  id: string | null;
  rule: string;
  status: "FAIL";
  source_component: string | null;
  target_component: string | null;
  // The ids of the same components and of the source module in the snapshot (the map), or null when the snapshot has
  // none or several: the id of the core and the id of the snapshot are two domains.
  source_element: string | null;
  target_element: string | null;
  source_module_element: string | null;
  source: string;
  target: string | null;
  cause: string;
  evidence: readonly string[];
  locations: readonly Located[];
  guidance: string | null;
  from_declared_reach: boolean;
}

// A coverage or contract gap: never a violation, never a dependency.
export interface VerificationGap {
  id: string;
  source: "collection" | "contract";
  kind: string;
  rule: string | null;
  reason: string;
  action: string | null;
}

// One rule that the core did not decide.
export interface VerificationUnknown {
  rule: string;
  why: string | null;
  missing: string | null;
}

export interface VerificationPremise {
  rule: string;
  kind: string;
  subject: string;
  premise_id: string | null;
  decided_by: string | null;
  authored_by: string | null;
  approved_by: string | null;
}

// One rule with its verdict and the rationale of the contract, as the core publishes it (`rules`).
export interface VerificationRule {
  id: string;
  kind: string;
  status: VerdictWord;
  rationale: string | null;
}

export interface Verification {
  kind: SnapshotKind;
  mode: "verification";
  status: VerdictWord;
  scope: string;
  revision: { git_head: string | null; dirty: boolean; contract_digest: string | null };
  counts: Readonly<Record<VerdictWord, number>>;
  findings_count: number;
  gaps_count: number;
  findings: readonly VerificationFinding[];
  gaps: readonly VerificationGap[];
  unknown: readonly VerificationUnknown[];
  premises: readonly VerificationPremise[];
  rules: readonly VerificationRule[];
}

// The reply of the shared query `verification`: one page of the rows, or `null` for a Discovery.
export interface VerificationPage {
  kind: SnapshotKind;
  verification: Verification | null;
  // The rationale of each rule that a row of this page names, as the frame publishes it (`rule_rationales`).
  rationales: Readonly<Record<string, string>>;
  next_cursor: string | null;
  // The revision of the Contract that this scan started and ended on, as the Core reads it; null when not established.
  evaluated_revision: string | null;
  // When the snapshot was published (seconds since the epoch).
  run_at: number | null;
  freshness: "fresh" | "stale" | "unknown";
}

export interface VerificationFilter {
  status?: VerdictWord;
  rule?: string;
  component?: string;
}

// The verdict that a page may show: a Discovery has none, and a missing verdict never reads PASS.
export function shownStatus(page: VerificationPage): VerdictWord | null {
  return page.kind === "discovery" || page.verification === null ? null : page.verification.status;
}

// A selection of the rows the server gave: it adds nothing and counts nothing. A component filter keeps a finding
// that names the component as source or target. An UNKNOWN or PASS verdict filter keeps no finding (a finding is FAIL).
export function selectFindings(
  rows: readonly VerificationFinding[], filter: VerificationFilter,
): VerificationFinding[] {
  return rows.filter(finding =>
    (filter.status === undefined || finding.status === filter.status) &&
    (filter.rule === undefined || finding.rule === filter.rule) &&
    (filter.component === undefined ||
      finding.source_component === filter.component || finding.target_component === filter.component));
}

// The pairs of snapshot elements with a proven violation, for the diagram. Only a current result draws them.
export function violatingPairs(page: VerificationPage): ReadonlySet<string> {
  if (page.kind !== "current" || page.verification === null) return new Set();
  return new Set(page.verification.findings.flatMap(finding =>
    finding.source_element !== null && finding.target_element !== null
      ? [`${finding.source_element}\u0000${finding.target_element}`] : []));
}

// A component is FAIL when a finding names it. No other word is drawn from findings: a component that no finding names
// is not PASS, it is not claimed.
export function componentHasViolation(page: VerificationPage, element: string): boolean {
  return page.kind === "current" && page.verification !== null &&
    page.verification.findings.some(finding =>
      finding.source_element === element || finding.target_element === element);
}

// What the run says about the conformity of a written signature. The words come from the frame: a gap that the Core
// publishes for the contract hygiene names the capability limit. Nothing is claimed that the frame does not state.
export function signatureEnforcement(page: VerificationPage | null): string {
  if (page === null || page.verification === null) {
    return "Not enforced: no verification result is loaded (a Discovery gives none).";
  }
  const gap = page.verification.gaps.find(row => row.kind.startsWith("contract_hygiene"));
  return gap ? `Not enforced for this language: ${gap.reason}` : "Not established: the frame publishes no verdict row for signature conformity.";
}
