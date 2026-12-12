import { useCallback, useEffect, useRef, useState } from "react";
import { EditRejected, readContract, readContractRevision, sendEdit } from "../api/studio-api.js";
import {
  afterLostAnswer, refusalOf, type ContractEdit, type ContractTree, type Refusal,
} from "../model/contract-edit-model.js";

// One edit that the Writer applied in this session: the revision before and after, and the files it wrote.
interface Applied { edit: ContractEdit; from: string; to: string; files: readonly string[] }

// The pending edits against the loaded revision. Save sends each edit as one Writer call, in order, and stops at the
// first refusal. The Writer decides every edit; this hook writes nothing and keeps no copy of the Contract.
type Rescan = { phase: "idle" | "running" | "done" | "failed"; text: string };
export type LiveRefreshStatus = "live" | "paused_dirty" | "paused_off" | "syncing" | "error";

const REVISION_POLL_MS = 3000;

export function useContractDraft(
  onPersisted?: () => Promise<void>,
  enabled = true,
  onExternalApplied?: () => Promise<void>,
  initialLiveRefresh = true,
) {
  const [tree, setTree] = useState<ContractTree | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [draft, setDraft] = useState<readonly ContractEdit[]>([]);
  const [applied, setApplied] = useState<readonly Applied[]>([]);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [busy, setBusy] = useState(false);
  const [rescan, setRescan] = useState<Rescan>({ phase: "idle", text: "" });
  // The component that the editor shows: survives rescans and contract reloads.
  const [chosen, setChosen] = useState("");
  // The revision that the disk holds now, read in the background: it differs when another writer saved.
  const [onDisk, setOnDisk] = useState<string | null>(null);
  const requested = useRef(false);
  const [liveRefresh, setLiveRefresh] = useState(initialLiveRefresh);
  const [syncing, setSyncing] = useState(false);

  // Refs prevent stale closures and race overwrites between polling, reloads, saves, and layout persistence.
  const revisionEpochRef = useRef(0);
  const treeRef = useRef(tree);
  treeRef.current = tree;
  const draftRef = useRef(draft);
  draftRef.current = draft;
  const busyRef = useRef(busy);
  busyRef.current = busy;
  const liveRefreshRef = useRef(liveRefresh);
  liveRefreshRef.current = liveRefresh;
  const onExternalAppliedRef = useRef(onExternalApplied);
  onExternalAppliedRef.current = onExternalApplied;
  const layoutQueueRef = useRef<Promise<void>>(Promise.resolve());

  const reload = useCallback(async (): Promise<ContractTree | null> => {
    const epoch = ++revisionEpochRef.current;
    requested.current = true;
    setSyncing(true);
    try {
      const value = await readContract();
      if (epoch !== revisionEpochRef.current) return null;
      if ("documents" in value) {
        treeRef.current = value;
        setTree(value);
        setOnDisk(null);
        setLoadError(null);
        return value;
      }
      setLoadError(value.message ?? "The Contract cannot be read.");
    } catch (error) {
      if (epoch === revisionEpochRef.current) {
        setLoadError(error instanceof Error ? error.message : "The Contract cannot be read.");
      }
    } finally {
      if (epoch === revisionEpochRef.current) setSyncing(false);
    }
    return null;
  }, []);

  const checkRevision = useCallback(async (allowAutoApply = true): Promise<string | null> => {
    const startEpoch = revisionEpochRef.current;
    try {
      const value = await readContractRevision();
      if (startEpoch !== revisionEpochRef.current || value === null) return null;
      setOnDisk(value);
      const currentTree = treeRef.current;
      if (
        allowAutoApply &&
        liveRefreshRef.current &&
        draftRef.current.length === 0 &&
        !busyRef.current &&
        currentTree !== null &&
        value !== currentTree.revision
      ) {
        const reloaded = await reload();
        if (reloaded && onExternalAppliedRef.current) {
          await onExternalAppliedRef.current();
        }
      }
      return value;
    } catch {
      return null;
    }
  }, [reload]);

  const ensureLoaded = useCallback(() => {
    if (!requested.current) void reload();
  }, [reload]);

  useEffect(() => { if (enabled) ensureLoaded(); }, [enabled, ensureLoaded]);

  // Detect external contract edits (e.g. MCP/CLI) via lightweight revision polling (~3s, focus, visibilitychange).
  // Auto-applies when liveRefresh is ON and there are no pending local edits; never overwrites unsaved edits.
  const hasTree = tree !== null;
  const wasLiveRef = useRef(liveRefresh);
  useEffect(() => {
    if (!hasTree || busy) return;
    if (liveRefresh && !wasLiveRef.current) {
      void checkRevision(true);
    }
    wasLiveRef.current = liveRefresh;
    if (!liveRefresh) return;
    const check = () => { void checkRevision(true); };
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
  }, [hasTree, busy, liveRefresh, checkRevision]);

  const save = useCallback(async () => {
    const start = treeRef.current;
    if (busyRef.current || start === null || draftRef.current.length === 0) return;
    revisionEpochRef.current += 1;
    setBusy(true);
    busyRef.current = true;
    setRefusal(null);
    let revision = start.revision;
    let done = 0;
    let sent: string | null = null;
    let failure: Refusal | null = null;
    const pending = draftRef.current;
    try {
      for (const edit of pending) {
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
      if (error instanceof EditRejected) { sent = null; failure = { kind: "failed", revision: null, text: `Not saved. ${error.message}` }; }
    }
    const now = await reload();
    setRefusal(sent === null ? failure : afterLostAnswer(sent, now?.revision ?? null));
    setDraft(previous => previous.slice(done));
    const persisted = sent === null && failure === null && done === pending.length && now !== null;
    if (persisted && onPersisted) setRescan({ phase: "running", text: "Scanning the saved revision. The map and the verification are historical until the scan ends." });
    setBusy(false);
    busyRef.current = false;
    if (persisted && onPersisted) {
      try { await onPersisted(); setRescan({ phase: "done", text: "The map and the verification show the saved revision." }); }
      catch (error) {
        setRescan({ phase: "failed",
          text: `The scan failed (${error instanceof Error ? error.message : "no reason"}). The map and the verification stay historical.` });
      }
    }
  }, [reload, onPersisted]);

  // Serialize layout writes so rapid drags, Auto Arrange, and rescans never race on revisions or disk.
  const persistLayout = useCallback((positions: readonly { id: string; x: number; y: number }[]): Promise<boolean> => {
    const task = layoutQueueRef.current.then(async () => {
      const current = treeRef.current;
      if (!current || busyRef.current || draftRef.current.length > 0) return false;
      const epoch = ++revisionEpochRef.current;
      try {
        const answer = await sendEdit(current.revision, { op: "set_layout", positions });
        if (epoch !== revisionEpochRef.current) return false;
        if (answer.outcome === "applied" && answer.revision) {
          const nextTree = { ...current, revision: answer.revision };
          treeRef.current = nextTree;
          setTree(nextTree);
          setOnDisk(null);
          return true;
        }
        if (answer.outcome === "refused" && answer.cause === "stale") {
          void checkRevision(true);
        }
      } catch {
        // Ignore layout-file persistence failures when Core/Writer is unavailable; local layout store keeps positions.
      }
      return false;
    });
    layoutQueueRef.current = task.then(() => undefined, () => undefined);
    return task;
  }, [checkRevision]);

  const waitForLayout = useCallback(() => layoutQueueRef.current, []);

  const liveStatus: LiveRefreshStatus = loadError ? "error"
    : (busy || syncing) ? "syncing"
    : !liveRefresh ? "paused_off"
    : draft.length > 0 ? "paused_dirty"
    : "live";

  return {
    tree, loadError, draft, applied, refusal, busy, rescan, ensureLoaded, reload, checkRevision, save, persistLayout,
    waitForLayout, chosen, setChosen, onDisk, liveRefresh, setLiveRefresh, liveStatus,
    stage: (edit: ContractEdit) => { setRefusal(null); setDraft(previous => [...previous, edit]); },
    unstage: (index: number) => setDraft(previous => previous.filter((_, at) => at !== index)),
    discard: () => { setDraft([]); setRefusal(null); },
  };
}

export type ContractDraft = ReturnType<typeof useContractDraft>;
