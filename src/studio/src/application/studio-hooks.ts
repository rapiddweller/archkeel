import { createElement, useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { DesignAuthoringProps } from "../shell/DesignCanvas.js";
import type { InspectorTab } from "../shell/InspectorPanel.js";
import type { VerdictWord } from "../model/verification-model.js";
import type { Workspace } from "../workspace/contracts.js";
import { NewComponent, PendingComponents } from "./ContractEditor.js";
import type { ContractDraft } from "./useContractDraft.js";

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
        if (!doc?.provides) return [];
        return doc.provides.flatMap(iface => iface.operations.map(op => `${iface.id}.${op.name}`));
      },
      existingGrant(consumerContractId, providerContractId) {
        const doc = documents.find(candidate => candidate.id === consumerContractId);
        const found = doc?.requires?.find(entry => entry.component === providerContractId);
        if (!found) return null;
        return { through: found.through ?? [], rationale: found.rationale ?? "" };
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
  const previousFocusRef = useRef<HTMLElement | null>(null);
  const preOpenViewportRef = useRef<{ key: string; vp: { x: number; y: number; zoom: number } } | null>(null);
  const wasOpenRef = useRef(verificationOpen);

  const openVerification = useCallback((verdict: VerdictWord | "") => {
    if (!verificationOpen && typeof document !== "undefined" && document.activeElement instanceof HTMLElement) {
      previousFocusRef.current = document.activeElement;
      const details = document.activeElement.closest<HTMLDetailsElement>(".studio-measurements");
      if (details) details.open = false;
    }
    setVerificationVerdict(verdict);
    setVerificationOpen(true);
  }, [verificationOpen, setVerificationOpen, setVerificationVerdict]);

  useEffect(() => {
    const prev = wasOpenRef.current;
    wasOpenRef.current = verificationOpen;
    if (!prev && verificationOpen) {
      if (!previousFocusRef.current && typeof document !== "undefined" && document.activeElement instanceof HTMLElement) {
        previousFocusRef.current = document.activeElement;
      }
      const vp = activeViewportKey ? workspace.getViewport(activeViewportKey) : null;
      preOpenViewportRef.current = activeViewportKey && vp ? { key: activeViewportKey, vp } : null;
    } else if (prev && !verificationOpen) {
      const saved = preOpenViewportRef.current;
      if (saved) {
        workspace.setViewport(saved.key, saved.vp);
        setViewportRestoreKey(n => n + 1);
      }
      const targetEl = previousFocusRef.current;
      previousFocusRef.current = null;
      if (targetEl?.isConnected) {
        const details = targetEl.closest<HTMLDetailsElement>(".studio-measurements");
        if (details) details.open = true;
        targetEl.focus();
        requestAnimationFrame(() => {
          if (targetEl.isConnected && document.activeElement !== targetEl) targetEl.focus();
        });
      }
    }
  }, [verificationOpen, activeViewportKey, workspace]);

  return { viewportRestoreKey, openVerification };
}
