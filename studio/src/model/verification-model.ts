// The verification result that Studio shows. The fields are a PROPOSAL until the Data owner publishes the stored
// frame (counts, findings, gaps, premises, scope and revision): the client reads them and decides nothing.
export type VerdictWord = "PASS" | "CONDITIONAL_PASS" | "UNKNOWN" | "FAIL";

// `current`: the snapshot is the verification of the tree on disk. `historical`: an older verification.
// `discovery`: a scan without a verdict: it never reads PASS.
export type SnapshotKind = "current" | "historical" | "discovery";

export interface VerificationFinding {
  id: string;
  rule: string;
  status: VerdictWord;
  component: string | null;
  cause: string;
  evidence: readonly string[];
  action: string | null;
}

export interface VerificationGap {
  id: string;
  rule: string | null;
  component: string | null;
  cause: string;
}

export interface VerificationPremise {
  id: string;
  rule: string;
  subject: string;
  decided_by: string;
}

export interface VerificationResult {
  kind: SnapshotKind;
  revision: string;
  scope: string;
  status: VerdictWord | null;
  counts: Readonly<Record<VerdictWord, number>>;
  findings: readonly VerificationFinding[];
  gaps: readonly VerificationGap[];
  premises: readonly VerificationPremise[];
}

export interface VerificationFilter {
  status?: VerdictWord;
  rule?: string;
  component?: string;
}

// The verdict a page may show for the whole result: a discovery has none, and no missing verdict reads PASS.
export function shownStatus(result: VerificationResult): VerdictWord | null {
  return result.kind === "discovery" ? null : result.status;
}

// A selection of the findings the server gave. It adds nothing and counts nothing.
export function selectFindings(result: VerificationResult, filter: VerificationFilter): VerificationFinding[] {
  return result.findings.filter(
    (finding) =>
      (filter.status === undefined || finding.status === filter.status) &&
      (filter.rule === undefined || finding.rule === filter.rule) &&
      (filter.component === undefined || finding.component === filter.component),
  );
}

// A component is PASS only when a finding of PASS names it; a component no finding names is unverified.
export function componentStatus(result: VerificationResult, component: string): VerdictWord | "UNVERIFIED" {
  if (result.kind === "discovery") return "UNVERIFIED";
  const own = result.findings.filter((finding) => finding.component === component);
  if (own.length === 0) return "UNVERIFIED";
  for (const word of ["FAIL", "UNKNOWN", "CONDITIONAL_PASS"] as const) {
    if (own.some((finding) => finding.status === word)) return word;
  }
  return "PASS";
}
