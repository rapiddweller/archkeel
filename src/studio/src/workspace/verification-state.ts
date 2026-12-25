import { useCallback, useEffect, useMemo, useState } from "react";
import { fetchLaterVerification, fetchPreviousVerification, fetchVerification } from "../api/studio-api.js";
import type { StudioArtifact } from "../model/studio-model.js";
import type { VerificationRows, VerificationState, VerificationSummary } from "./contracts.js";

const emptyVerificationRows: VerificationRows = {
  findings: [], gaps: [], unknown: [], premises: [], rules: [],
};

type VerificationPage = Awaited<ReturnType<typeof fetchVerification>>;

// Manage paginated verification fetches and summary freshness for the active snapshot.
export function useVerificationState(input: {
  artifact: StudioArtifact;
  snapshotId: string | null;
  observedOnly: boolean;
  // Undefined before the first live read, null if a requested read failed.
  checkedRevision: string | null | undefined;
  rescanning: boolean;
  artifactVersion?: number;
}): { verification: VerificationState; verificationSummary: VerificationSummary | null } {
  const { artifact, snapshotId, observedOnly, checkedRevision, rescanning, artifactVersion = 0 } = input;
  const { kind } = artifact;
  const [verificationHead, setVerificationHead] = useState<VerificationPage | null>(null);
  const [verificationRows, setVerificationRows] = useState<VerificationRows>(emptyVerificationRows);
  const [verificationNext, setVerificationNext] = useState<string | null>(null);
  const [verificationPrevious, setVerificationPrevious] = useState<VerificationPage | null>(null);
  const [verificationError, setVerificationError] = useState<string | null>(null);
  const [verificationRequest, setVerificationRequest] = useState<{
    snapshot: string; cursor: string; attempt: number;
  } | null>(null);

  useEffect(() => {
    setVerificationHead(null);
    setVerificationRows(emptyVerificationRows);
    setVerificationNext(null);
    setVerificationPrevious(null);
    setVerificationError(null);
    if (kind !== "verification" || !snapshotId || observedOnly) {
      setVerificationRequest(null);
      return;
    }
    setVerificationRequest({ snapshot: snapshotId, cursor: "", attempt: artifactVersion });
  }, [kind, observedOnly, snapshotId, artifactVersion]);

  useEffect(() => {
    if (!verificationRequest) return;
    let current = true;
    const { cursor } = verificationRequest;
    setVerificationError(null);
    const { snapshot } = verificationRequest;
    // Only the first page sets the head, so a later page never changes the shown freshness.
    const read = cursor ? fetchLaterVerification(cursor, snapshot) : fetchVerification(false, snapshot).then(head => {
      if (current) setVerificationHead(head);
      return head;
    });
    void read.then(
      page => {
        if (!current) return;
        const more = page.verification;
        setVerificationRows(previous => ({
          targetHolds: [...(cursor ? previous.targetHolds ?? [] : []), ...(page.target_holds?.items ?? [])],
          coverage: [...(cursor ? previous.coverage ?? [] : []), ...(more?.coverage ?? [])],
          access_causes: [...(cursor ? previous.access_causes ?? [] : []), ...(more?.access_causes ?? [])],
          findings: [...(cursor ? previous.findings : []), ...(more?.findings ?? [])],
          gaps: [...(cursor ? previous.gaps : []), ...(more?.gaps ?? [])],
          unknown: [...(cursor ? previous.unknown : []), ...(more?.unknown ?? [])],
          premises: [...(cursor ? previous.premises : []), ...(more?.premises ?? [])],
          rules: [...(cursor ? previous.rules : []), ...(more?.rules ?? [])],
        }));
        setVerificationNext(page.next_cursor);
      },
      (reason: unknown) => {
        if (current) setVerificationError(reason instanceof Error ? reason.message : "The verification request failed.");
      },
    );
    return () => { current = false; };
  }, [verificationRequest]);

  useEffect(() => {
    if (!verificationHead?.previous_snapshot) {
      setVerificationPrevious(null);
      return;
    }
    let current = true;
    void fetchPreviousVerification(verificationHead.previous_snapshot).then(
      page => { if (current) setVerificationPrevious(page); },
      () => { if (current) setVerificationPrevious(null); },
    );
    return () => { current = false; };
  }, [verificationHead]);

  const verificationSummary = useMemo<VerificationSummary | null>(() => {
    if (kind !== "verification" || !snapshotId || observedOnly || !verificationHead) return null;
    const v = verificationHead.verification;
    if (verificationHead.kind === "discovery" || v === null) return null;
    const evaluated = v.revision.contract_revision ?? null;
    const contractChanged = checkedRevision != null && evaluated !== null && checkedRevision !== evaluated;
    // A failed live read cannot erase an already proven mismatch in the measured inputs.
    const stale = verificationHead.freshness === "stale" || rescanning || contractChanged;
    const outdated = stale || checkedRevision === null;
    const unknownIdentity = !verificationHead.identity_known || !evaluated;
    const shownKind = (outdated || unknownIdentity) && verificationHead.kind === "current"
      ? "historical"
      : verificationHead.kind;
    const parts = (artifact.identity?.parts ?? [])
      .map(entry => entry.part)
      .filter((part): part is string => typeof part === "string" && part.length > 0);
    return {
      status: v.status,
      kind: shownKind,
      freshness: stale ? "stale" : checkedRevision === null ? "unknown" : verificationHead.freshness,
      scope: v.scope,
      parts,
      contractRevision: evaluated,
      contractChanged,
      rescanning,
      snapshot: snapshotId,
      counts: v.counts,
      declaredRulesCount: v.declared_rules_count ?? null,
      builtinChecksCount: v.builtin_checks_count ?? null,
      evaluatedRulesCount: v.evaluated_rules_count ?? null,
      findingsCount: v.findings_count,
      gapsCount: v.gaps_count,
    };
  }, [artifact.identity, checkedRevision, kind, observedOnly, rescanning, snapshotId, verificationHead]);

  const loadMoreVerification = useCallback(() => {
    if (!snapshotId || !verificationNext) return;
    setVerificationRequest(previous => ({
      snapshot: snapshotId, cursor: verificationNext, attempt: (previous?.attempt ?? 0) + 1,
    }));
  }, [snapshotId, verificationNext]);

  const retryVerification = useCallback(() => {
    if (!snapshotId || kind !== "verification" || observedOnly) return;
    setVerificationRequest(previous => ({
      snapshot: snapshotId, cursor: "", attempt: (previous?.attempt ?? 0) + 1,
    }));
  }, [kind, observedOnly, snapshotId]);

  const verification = useMemo(() => ({
    head: verificationHead,
    rows: verificationRows,
    nextCursor: verificationNext,
    previous: verificationPrevious,
    error: verificationError,
    loadMore: loadMoreVerification,
    retry: retryVerification,
  }), [
    verificationHead, verificationRows, verificationNext, verificationPrevious,
    verificationError, loadMoreVerification, retryVerification,
  ]);

  return { verification, verificationSummary };
}
