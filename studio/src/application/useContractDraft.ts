import { useCallback, useEffect, useRef, useState } from "react";
import { EditRejected, readContract, readContractRevision, sendEdit } from "../api/studio-api.js";
import {
  afterLostAnswer, refusalOf, type ContractEdit, type ContractTree, type Refusal,
} from "../model/contract-edit-model.js";

// One edit that the Writer applied in this session: the revision before and after, and the files it wrote.
export interface Applied { edit: ContractEdit; from: string; to: string; files: readonly string[] }

// The pending edits against the loaded revision. Save sends each edit as one Writer call, in order, and stops at the
// first refusal. The Writer decides every edit; this hook writes nothing and keeps no copy of the Contract.
export type Rescan = { phase: "idle" | "running" | "done" | "failed"; text: string };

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
  const loaded = useRef<ContractTree | null>(null);
  const [requested, setRequested] = useState(false);

  const reload = useCallback(async (): Promise<ContractTree | null> => {
    setRequested(true);
    try {
      const value = await readContract();
      if ("documents" in value) { loaded.current = value; setTree(value); setOnDisk(null); setLoadError(null); return value; }
      setLoadError(value.message ?? "The Contract cannot be read.");
    } catch (error) {
      setLoadError(error instanceof Error ? error.message : "The Contract cannot be read.");
    }
    return null;
  }, []);

  useEffect(() => {
    if (!enabled || requested) return;
    void reload();
  }, [enabled, requested, reload]);

  // No timer: the disk is looked at when the page gets the focus back, and by the Reload button. The loaded tree is
  // never replaced by this, and a save from an old revision is refused by the Writer. Only attach once loaded.
  const hasTree = tree !== null;
  useEffect(() => {
    if (!hasTree) return;
    const check = () => { void readContractRevision().then(value => { if (value !== null) setOnDisk(value); }, () => undefined); };
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  }, [hasTree]);

  const save = useCallback(async () => {
    const start = loaded.current;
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
    // Every edit is saved and nothing is unknown: the views are scanned again from the revision on disk.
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
  }, [busy, draft, reload, onPersisted]);

  return {
    tree, loadError, draft, applied, refusal, busy, rescan, reload, save, chosen, setChosen, onDisk,
    stage: (edit: ContractEdit) => { setRefusal(null); setDraft(previous => [...previous, edit]); },
    unstage: (index: number) => setDraft(previous => previous.filter((_, at) => at !== index)),
    discard: () => { setDraft([]); setRefusal(null); },
  };
}

export type ContractDraft = ReturnType<typeof useContractDraft>;
