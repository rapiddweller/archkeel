// The verification result that Studio shows: the key `verification` of the stored frame, as the core publishes it
// (native/report/src/verification.rs). The client reads these fields and decides, counts and invents nothing.
export const verdictWords = ["PASS", "CONDITIONAL_PASS", "UNKNOWN", "FAIL"] as const;
export type VerdictWord = typeof verdictWords[number];

// `current`: the snapshot matches the tree now. `historical`: it does not, or its identity is not known.
// `discovery`: a scan without a verdict.
export type SnapshotKind = "current" | "historical" | "discovery";

export interface Located {
  path: string;
  line: number;
  column: number | null;
  end_line: number | null;
}

export interface FileLimit {
  metric?: string;
  unit?: string;
  value?: number;
  max?: number;
  limit_scope?: string;
}

export function fileLimitLabel(row: FileLimit): string {
  return row.max === undefined ? "" : ` · ${row.value} ${row.metric?.replaceAll("_", " ")} · limit ${row.max} (${row.limit_scope})`;
}

// A proven violation.
export interface VerificationFinding extends FileLimit {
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
  source_references?: readonly (string | null)[];
  guidance: string | null;
  from_declared_reach: boolean;
  path?: readonly {
    from: string; to: string; imports?: number; possible?: boolean;
    locations?: readonly Pick<Located, "path" | "line">[];
  }[];
}

// A coverage or contract gap: never a violation, never a dependency.
export interface VerificationGap {
  detail?: string | null;
  diagnostic_group?: string;
  diagnostic_total?: number;
  affected_rules?: readonly string[];
  evidence?: readonly string[];
  locations?: readonly Located[];
  source_references?: readonly (string | null)[];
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

// Whether a rule row came from the contract or from a built-in core check.
export type RuleOrigin = "declared" | "built_in";

// One rule with its verdict and the rationale of the contract, as the core publishes it (`rules`).
export interface VerificationRule {
  id: string;
  kind: string;
  origin?: RuleOrigin;
  status: VerdictWord;
  rationale: string | null;
}

type StreamState = "complete" | "partial" | "unsupported" | "not_requested";

export interface Verification {
  coverage?: readonly { part: string | null; states: Record<"source" | "windows" | "source_calls", StreamState> | null }[];
  undecided_accesses?: number;
  undecided_evidence_ids?: number;
  applied_premises?: number;
  shared_window_gap_ids?: number;
  access_causes?: readonly {
    count: number;
    example: { rule: string; reason: string | null; evidence: readonly string[];
      source_component: string; target_component: string };
    locations: readonly Located[];
    source_references?: readonly (string | null)[];
  }[];
  kind: SnapshotKind;
  mode: "verification";
  contract_mode?: "structural" | "static_structure";
  status: VerdictWord;
  scope: string;
  revision: { git_head: string | null; dirty: boolean; contract_revision: string | null };
  counts: Readonly<Record<VerdictWord, number>>;
  declared_rules_count?: number;
  builtin_checks_count?: number;
  evaluated_rules_count?: number;
  findings_count: number;
  gaps_count: number;
  gap_breakdown?: { collection: number; contract: number };
  findings: readonly VerificationFinding[];
  gaps: readonly VerificationGap[];
  unknown: readonly VerificationUnknown[];
  premises: readonly VerificationPremise[];
  rules: readonly VerificationRule[];
}

// The reply of the shared query `verification`: one page of the rows, or `null` for a Discovery.
export interface TargetHold {
  fact_id: string; source: string; part: string | null;
  evidence_total: number; evidence_truncated: boolean;
  evidence: readonly { id: string; part: string | null;
    location: { path: string; line: number; reference: string | null } | null }[];
}

export interface VerificationPage {
  target_holds?: { items: readonly TargetHold[]; total: number; truncated: boolean };
  snapshot?: string;
  kind: SnapshotKind;
  verification: Verification | null;
  // The rationale of each rule that a row of this page names, as the frame publishes it (`rule_rationales`).
  rationales: Readonly<Record<string, string>>;
  next_cursor: string | null;
  // False for an older snapshot that does not record the revision that it evaluated: it is never current.
  identity_known: boolean;
  // When the snapshot was published (seconds since the epoch).
  run_at: number | null;
  has_previous?: boolean;
  previous_snapshot?: string;
  freshness: "fresh" | "stale" | "unknown";
  changed_inputs?: readonly string[];
  changed_inputs_cut?: boolean;
  freshness_reason?: string;
  action?: string;
}

// A page that a cursor selects. The first page alone states the freshness and the kind.
export type LaterVerificationPage =
  Pick<VerificationPage, "target_holds" | "snapshot" | "verification" | "rationales" | "next_cursor">;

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
export function violatingPairs(
  page: VerificationPage,
  findings: readonly VerificationFinding[] | undefined = page.verification?.findings,
): ReadonlySet<string> {
  if (page.kind !== "current" || page.verification === null || !findings) return new Set();
  return new Set(findings.flatMap(finding =>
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

const CONTRACT_HYGIENE_GAP_KINDS = new Set(["contract_hygiene_not_ported", "contract_hygiene_not_read"]);

// What the run says about the conformity of a written signature. Reads the published `signature_conformity` rule row
// or explicit contract-hygiene hold gap across all loaded rows. Nothing is claimed that the frame does not state.
export function signatureEnforcement(
  page: VerificationPage | null,
  rows?: { readonly rules: readonly VerificationRule[]; readonly gaps: readonly VerificationGap[] },
): string {
  if (page === null || page.verification === null) {
    return "Not enforced: no verification result is loaded (a Discovery gives none).";
  }
  const rules = rows?.rules ?? page.verification.rules;
  const gaps = rows?.gaps ?? page.verification.gaps;
  const rule = rules.find(row => row.kind === "signature_conformity");
  if (rule !== undefined) {
    return `${rule.id}: ${rule.status.replace("_", " ")} (signature_conformity rule).`;
  }
  const gap = gaps.find(row => row.source === "contract" && CONTRACT_HYGIENE_GAP_KINDS.has(row.kind));
  return gap ? `Not enforced: ${gap.reason}` : "Not established: the frame publishes no verdict row for signature conformity.";
}
