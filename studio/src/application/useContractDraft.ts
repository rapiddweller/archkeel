import { useCallback, useEffect, useRef, useState } from "react";
import { EditRejected, readContract, sendEdit } from "../api/studio-api.js";
import {
  afterLostAnswer, refusalOf, type ContractEdit, type ContractTree, type Refusal,
} from "../model/contract-edit-model.js";

// One edit that the Writer applied in this session: the revision before and after, and the files it wrote.
export interface Applied { edit: ContractEdit; from: string; to: string; files: readonly string[] }

// The pending edits against the loaded revision. Save sends each edit as one Writer call, in order, and stops at the
// first refusal. The Writer decides every edit; this hook writes nothing and keeps no copy of the Contract.
export function useContractDraft() {
  const [tree, setTree] = useState<ContractTree | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [draft, setDraft] = useState<readonly ContractEdit[]>([]);
  const [applied, setApplied] = useState<readonly Applied[]>([]);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [busy, setBusy] = useState(false);
  const loaded = useRef<ContractTree | null>(null);

  const reload = useCallback(async (): Promise<ContractTree | null> => {
    try {
      const value = await readContract();
      if ("documents" in value) { loaded.current = value; setTree(value); setLoadError(null); return value; }
      setLoadError(value.message ?? "The Contract cannot be read.");
    } catch (error) {
      setLoadError(error instanceof Error ? error.message : "The Contract cannot be read.");
    }
    return null;
  }, []);

  useEffect(() => { void reload(); }, [reload]);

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
    setBusy(false);
  }, [busy, draft, reload]);

  return {
    tree, loadError, draft, applied, refusal, busy, reload, save,
    stage: (edit: ContractEdit) => { setRefusal(null); setDraft(previous => [...previous, edit]); },
    unstage: (index: number) => setDraft(previous => previous.filter((_, at) => at !== index)),
    discard: () => { setDraft([]); setRefusal(null); },
  };
}

export type ContractDraft = ReturnType<typeof useContractDraft>;
