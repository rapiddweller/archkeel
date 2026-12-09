import { useCallback, useEffect, useState } from "react";
import { EditRejected, readContract, readContractRevision, sendEdit } from "../api/studio-api.js";
import {
  afterLostAnswer, refusalOf, type ContractEdit, type ContractTree, type Refusal,
} from "../model/contract-edit-model.js";

// One edit that the Writer applied in this session: the revision before and after, and the files it wrote.
export interface Applied { edit: ContractEdit; from: string; to: string; files: readonly string[] }

// The pending edits against the loaded revision. Save sends each edit as one Writer call, in order, and stops at the
// first refusal. The Writer decides every edit; this hook writes nothing and keeps no copy of the Contract.
export type Rescan = { phase: "idle" | "running" | "done" | "failed"; text: string };

const REVISION_POLL_MS = 3000;

export function useContractDraft(onPersisted?: () => Promise<void>, enabled = true) {
  const [tree, setTree] = useState<ContractTree | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [draft, setDraft] = useState<readonly ContractEdit[]>([]);
  const [applied, setApplied] = useState<readonly Applied[]>([]);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [busy, setBusy] = useState(false);
  const [rescan, setRescan] = useState<Rescan>({ phase: "idle", text: "" });
  // The component that the editor shows: it survives the new scan, which mounts the page again.
  const [chosen, setChosen] = useState("");
  // The revision that the disk holds now, read in the background: it differs when another writer saved.
  const [onDisk, setOnDisk] = useState<string | null>(null);
  const [requested, setRequested] = useState(false);

  const reload = useCallback(async (): Promise<ContractTree | null> => {
    setRequested(true);
    try {
      const value = await readContract();
      if ("documents" in value) { setTree(value); setOnDisk(null); setLoadError(null); return value; }
      setLoadError(value.message ?? "The Contract cannot be read.");
    } catch (error) {
      setLoadError(error instanceof Error ? error.message : "The Contract cannot be read.");
    }
    return null;
  }, []);

  const checkRevision = useCallback(async (): Promise<string | null> => {
    try {
      const value = await readContractRevision();
      if (value !== null) setOnDisk(value);
      return value;
    } catch {
      return null;
    }
  }, []);

  useEffect(() => {
    if (!enabled || requested) return;
    void reload();
  }, [enabled, requested, reload]);

  // Detect external contract edits (e.g. MCP `contract_edit`) via the lightweight revision endpoint:
  // on focus, on tab visibility return, and every ~3s while visible and idle. Never overwrites pending local edits.
  const hasTree = tree !== null;
  useEffect(() => {
    if (!hasTree || busy) return;
    const check = () => { void checkRevision(); };
    const onVisibility = () => {
      if (document.visibilityState === "visible") check();
    };
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") check();
    }, REVISION_POLL_MS);
    window.addEventListener("focus", check);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", check);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [hasTree, busy, checkRevision]);

  const save = useCallback(async () => {
    const start = tree;
    if (busy || start === null || draft.length === 0) return;
    setBusy(true);
    setRefusal(null);
    let revision = start.revision;
    let done = 0;
    // The revision that the call in flight carried. When the answer is lost, it is compared with the disk.
    let sent: string | null = null;
    let failure: Refusal | null = null;
    try {
      for (const edit of draft) {
        sent = revision;
        const answer = await sendEdit(revision, edit);
        const stopped = refusalOf(answer);
        if (stopped?.kind === "lost") break;
        sent = null;
        if (stopped !== null || answer.revision === null) { failure = stopped; break; }
        setApplied(previous => [...previous, { edit, from: revision, to: answer.revision as string, files: answer.files }]);
        revision = answer.revision;
        done += 1;
      }
    } catch (error) {
      // A rejection before the Writer is a failure before the write. Any other error is a lost answer.
      if (error instanceof EditRejected) { sent = null; failure = { kind: "failed", revision: null, text: `Not saved. ${error.message}` }; }
    }
    // Whatever happened, the revision on disk is read again: one revision, the one that is on disk.
    const now = await reload();
    setRefusal(sent === null ? failure : afterLostAnswer(sent, now?.revision ?? null));
    setDraft(previous => previous.slice(done));
    // Every edit is saved and nothing is unknown: notify caller to refresh views (or rescan when requested).
    const persisted = sent === null && failure === null && done === draft.length && now !== null;
    if (persisted && onPersisted) setRescan({ phase: "running", text: "Scanning the saved revision. The map and the verification are historical until the scan ends." });
    setBusy(false);
    if (persisted && onPersisted) {
      try { await onPersisted(); setRescan({ phase: "done", text: "The map and the verification show the saved revision." }); }
      catch (error) {
        setRescan({ phase: "failed",
          text: `The scan failed (${error instanceof Error ? error.message : "no reason"}). The map and the verification stay historical.` });
      }
    }
  }, [busy, draft, tree, reload, onPersisted]);

  return {
    tree, loadError, draft, applied, refusal, busy, rescan, reload, checkRevision, save, chosen, setChosen, onDisk,
    stage: (edit: ContractEdit) => { setRefusal(null); setDraft(previous => [...previous, edit]); },
    unstage: (index: number) => setDraft(previous => previous.filter((_, at) => at !== index)),
    discard: () => { setDraft([]); setRefusal(null); },
  };
}

export type ContractDraft = ReturnType<typeof useContractDraft>;
