import { createElement, useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { DesignAuthoringProps } from "../shell/DesignCanvas.js";
import type { InspectorTab } from "../shell/InspectorPanel.js";
import type { VerdictWord } from "../model/verification-model.js";
import type { Workspace } from "../workspace/contracts.js";
import { NewComponent, PendingComponents } from "./ContractEditor.js";
import type { ContractDraft } from "./useContractDraft.js";
import { describeGrantPermissions, offeredSelectors } from "../model/contract-edit-model.js";

export function useDesignAuthoring(
  contractDraft: ContractDraft,
  onTab: (tab: InspectorTab) => void,
  setShowInspector: (open: boolean) => void,
): DesignAuthoringProps {
  const documents = useMemo(() => Object.values(contractDraft.tree?.documents ?? {}), [contractDraft.tree]);
  return useMemo<DesignAuthoringProps>(() => {
    function showChanges() {
      onTab("changes");
      setShowInspector(true);
    }
    return {
      available: contractDraft.tree !== null,
      providerOperations(providerContractId) {
        const doc = documents.find(candidate => candidate.id === providerContractId);
        return offeredSelectors(doc);
      },
      providerInterfaces(providerContractId) {
        return documents.find(candidate => candidate.id === providerContractId)?.provides ?? [];
      },
      existingGrant(consumerContractId, providerContractId) {
        const doc = documents.find(candidate => candidate.id === consumerContractId);
        const found = doc?.requires?.find(entry => entry.component === providerContractId);
        if (!found) return null;
        const { types, uses } = found;
        return { through: found.through ?? [], rationale: found.rationale ?? "", planned: found.lifecycle === "planned",
          otherPermissions: types?.length || uses?.length ? describeGrantPermissions({ types, uses }) : undefined };
      },
      pendingComponents: createElement(PendingComponents, { edits: contractDraft.draft, showChanges }),
      renderComponentForm(parentId, close) {
        return createElement(NewComponent, { draft: contractDraft, parentId, close, onStaged: showChanges });
      },
      onStageGrant({ consumerId, providerId, through, rationale, existing }) {
        const doc = documents.find(candidate => candidate.id === consumerId);
        const saved = doc?.requires?.find(entry => entry.component === providerId);
        contractDraft.stage({
          op: existing ? "set_grant" : "add_grant",
          component: consumerId,
          grant: { ...saved, component: providerId, rationale, through },
        });
        showChanges();
      },
    };
  }, [contractDraft, documents, onTab, setShowInspector]);
}

export function useVerificationDrawerFocus(input: {
  verificationOpen: boolean;
  setVerificationOpen: (open: boolean) => void;
  setVerificationVerdict: (verdict: VerdictWord | "") => void;
  activeViewportKey: string | null;
  workspace: Workspace;
}) {
  const { verificationOpen, setVerificationOpen, setVerificationVerdict, activeViewportKey, workspace } = input;
  const [viewportRestoreKey, setViewportRestoreKey] = useState(0);
  const [gapRequest, setGapRequest] = useState(0);
  const [measurementsOpen, setMeasurementsOpen] = useState(false);
  const previousFocusRef = useRef<{ element: HTMLElement; fromMeasurements: boolean } | null>(null);
  const preOpenViewportRef = useRef<{ key: string; vp: { x: number; y: number; zoom: number } } | null>(null);
  const wasOpenRef = useRef(verificationOpen);

  const openVerification = useCallback((
    verdict: VerdictWord | "", trigger: HTMLButtonElement, fromMeasurements = false, section?: "gaps",
  ) => {
    if (!verificationOpen) {
      previousFocusRef.current = { element: trigger, fromMeasurements };
    }
    if (fromMeasurements) setMeasurementsOpen(false);
    if (section === "gaps") setGapRequest(n => n + 1);
    setVerificationVerdict(verdict);
    setVerificationOpen(true);
  }, [verificationOpen, setVerificationOpen, setVerificationVerdict]);

  const changeVerificationOpen = useCallback((open: boolean) => {
    const trigger = previousFocusRef.current;
    if (!open && trigger?.fromMeasurements && trigger.element.isConnected) {
      setMeasurementsOpen(true);
    }
    setVerificationOpen(open);
  }, [setVerificationOpen]);

  useEffect(() => {
    const prev = wasOpenRef.current;
    wasOpenRef.current = verificationOpen;
    if (!prev && verificationOpen) {
      if (!previousFocusRef.current && typeof document !== "undefined" && document.activeElement instanceof HTMLElement) {
        previousFocusRef.current = { element: document.activeElement, fromMeasurements: false };
      }
      const vp = activeViewportKey ? workspace.getViewport(activeViewportKey) : null;
      preOpenViewportRef.current = activeViewportKey && vp ? { key: activeViewportKey, vp } : null;
    } else if (prev && !verificationOpen) {
      const saved = preOpenViewportRef.current;
      if (saved) {
        workspace.setViewport(saved.key, saved.vp);
        setViewportRestoreKey(n => n + 1);
      }
      const targetEl = previousFocusRef.current?.element;
      previousFocusRef.current = null;
      if (targetEl?.isConnected) {
        targetEl.focus();
        requestAnimationFrame(() => {
          // The user can move on before this frame. Only a lost focus goes back.
          if (targetEl.isConnected && document.activeElement === document.body) targetEl.focus();
        });
      }
    }
  }, [verificationOpen, activeViewportKey, workspace]);

  return { gapRequest, viewportRestoreKey, openVerification, changeVerificationOpen, measurementsOpen, setMeasurementsOpen };
}

// Both review surfaces read the same interleaved verification pages until the rule list is complete.
export function useRulePages(open: boolean, state: Workspace["verification"], needGaps = false) {
  const { head, rows, nextCursor, error, loadMore } = state;
  const verification = head?.verification;
  const expectedRules = verification
    ? verification.evaluated_rules_count
      ?? (verification.counts.PASS + verification.counts.CONDITIONAL_PASS + verification.counts.UNKNOWN + verification.counts.FAIL)
    : 0;
  const [requestedCursor, setRequestedCursor] = useState<string | null>(null);
  useEffect(() => {
    if (!open || !nextCursor || error || (!needGaps && rows.rules.length >= expectedRules)) {
      if (requestedCursor !== null) setRequestedCursor(null);
      return;
    }
    if (requestedCursor === nextCursor) return;
    setRequestedCursor(nextCursor);
    loadMore();
  }, [open, nextCursor, error, needGaps, rows.rules.length, expectedRules, requestedCursor, loadMore]);
  return { expectedRules, loadingRules: !!nextCursor && !error && rows.rules.length < expectedRules };
}
