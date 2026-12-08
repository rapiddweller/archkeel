import { useCallback, useEffect, useRef, useState } from "react";
import { readContract, sendEdit } from "../api/studio-api.js";
import { refusalOf, type ContractEdit, type ContractTree, type Refusal } from "../model/contract-edit-model.js";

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

  const reload = useCallback(async () => {
    try {
      const value = await readContract();
      if ("documents" in value) { loaded.current = value; setTree(value); setLoadError(null); }
      else setLoadError(value.message ?? "The Contract cannot be read.");
    } catch (error) {
      setLoadError(error instanceof Error ? error.message : "The Contract cannot be read.");
    }
  }, []);

  useEffect(() => { void reload(); }, [reload]);

  const save = useCallback(async () => {
    const start = loaded.current;
    if (busy || start === null || draft.length === 0) return;
    setBusy(true);
    setRefusal(null);
    let revision = start.revision;
    let done = 0;
    try {
      for (const edit of draft) {
        const answer = await sendEdit(revision, edit);
        const stopped = refusalOf(answer);
        if (stopped !== null || answer.revision === null) { setRefusal(stopped); break; }
        setApplied(previous => [...previous, { edit, from: revision, to: answer.revision as string, files: answer.files }]);
        revision = answer.revision;
        done += 1;
      }
    } catch (error) {
      setRefusal({ kind: "failed", revision: null, text: error instanceof Error ? error.message : "The edit failed." });
    }
    // Whatever happened, the loaded revision is read again: one revision, the one that is on disk.
    await reload();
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
