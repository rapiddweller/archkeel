import { useCallback, useEffect, useMemo, useState } from "react";
import type { ContractDocumentSnapshot } from "../design-model/contracts.js";
import type { CardPositions, StudioArtifact, StudioItem } from "../model/studio-model.js";
import type { FacetId, VerificationRows, VerificationSummary, Workspace } from "./contracts.js";
import { fetchPreviousVerification, fetchSearch, fetchVerification } from "../api/studio-api.js";
import { loadArchitectureTree, publishedRoot, treeFromContract, type ArchitectureTree } from "./architecture-tree.js";
import { modeFor, modeRefusal, viewOwner } from "./design-navigation.js";
import { useDesignData } from "./design-data.js";
import { loadMapScope } from "./map-scope.js";
import {
  applyReveal, beginScope, canOpenScope, choose, failReveal, failScope, facetRefusal, finishLookup, finishScope, initialScope,
  startLookup, system, visibleFacet,
} from "./workspace-state.js";

const searchLimit = 50;
const definitionFailed = "Could not open the published type definition.";
const emptyVerificationRows: VerificationRows = {
  findings: [], gaps: [], unknown: [], premises: [], rules: [],
};
type VerificationPage = Awaited<ReturnType<typeof fetchVerification>>;

export function useWorkspace(
  artifact: StudioArtifact,
  active: boolean,
  contractSnapshot: ContractDocumentSnapshot | null = null,
  rescanning = false,
): Workspace {
  const { kind, contract_revision: revision } = artifact;
  const [state, setState] = useState(initialScope);
  const [chosenFacet, setChosenFacet] = useState<FacetId | null>(null);
  const [mode, setMode] = useState(() => modeFor(kind));
  const [tree, setTree] = useState<ArchitectureTree | null>(null);
  const [treeError, setTreeError] = useState<string | null>(null);
  const [treeRequest, setTreeRequest] = useState(0);
  const [positions, setPositions] = useState<CardPositions>(new Map());
  const [verificationHead, setVerificationHead] = useState<VerificationPage | null>(null);
  const [verificationRows, setVerificationRows] = useState<VerificationRows>(emptyVerificationRows);
  const [verificationNext, setVerificationNext] = useState<string | null>(null);
  const [verificationPrevious, setVerificationPrevious] = useState<VerificationPage | null>(null);
  const [verificationError, setVerificationError] = useState<string | null>(null);
  const [verificationRequest, setVerificationRequest] = useState<{
    snapshot: string; cursor: string; attempt: number;
  } | null>(null);
  const {
    request, lookup, target, view, scope, response, status, error, selection, interfaceId, edge, bundle, entity, reveal, back,
    revealError,
  } = state;
  const loading = status === "loading";
  const snapshotId = response?.snapshot ?? null;
  const observedOnly = response?.coverage?.observed_only === true;

  // One verification fetch per snapshot id; toggling Story <-> Explore keeps the loaded result.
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
    setVerificationRequest({ snapshot: snapshotId, cursor: "", attempt: 0 });
  }, [kind, observedOnly, snapshotId]);

  useEffect(() => {
    if (!verificationRequest) return;
    let current = true;
    const { cursor } = verificationRequest;
    setVerificationError(null);
    void fetchVerification(cursor || undefined).then(
      page => {
        if (!current) return;
        if (!cursor) setVerificationHead(page);
        const more = page.verification;
        setVerificationRows(previous => ({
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

  // The run before this one stays inspectable as history only when the server reports a previous run.
  useEffect(() => {
    if (!verificationHead?.has_previous) {
      setVerificationPrevious(null);
      return;
    }
    let current = true;
    void fetchPreviousVerification().then(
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
    const loadedRevision = contractSnapshot?.architectureRevision ?? null;
    const contractChanged = loadedRevision !== null && evaluated !== null && loadedRevision !== evaluated;
    const outdated = rescanning || contractChanged;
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
      freshness: verificationHead.freshness,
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
  }, [artifact.identity, contractSnapshot?.architectureRevision, kind, observedOnly, rescanning, snapshotId, verificationHead]);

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

  const systemName = artifact.identity?.system_name ?? null;
  useEffect(() => {
    if (!active || tree) return;
    let current = true;
    void loadArchitectureTree(() => current, systemName).then(
      tree => { if (tree && current) setTree(tree); },
      (error: unknown) => {
        if (current) setTreeError(error instanceof Error ? error.message : "The architecture tree request failed.");
        current = false;
      },
    );
    return () => { current = false; };
  }, [active, tree, treeRequest, systemName]);

  const designTree = useMemo(
    () => (contractSnapshot ? treeFromContract(contractSnapshot, tree) : tree),
    [contractSnapshot, tree],
  );
  const activeTree = mode === "design" ? (designTree ?? tree) : tree;

  useEffect(() => {
    if (!active || !loading) return;
    // In Design mode on a Verification artifact, navigate the live ContractTree without querying `/api/v1/map`
    // so newly added contract components work immediately without running a source scan.
    if (mode === "design" && kind === "verification" && designTree) {
      const owner = target.id === system.id ? designTree.root : (designTree.items.get(target.id) ?? designTree.root);
      const chain = designTree.chain(owner.id);
      setState(previous => previous.request !== request ? previous : {
        ...previous,
        target: owner,
        scope: chain.length ? chain : [owner],
        view: previous.requestedView,
        status: "ready",
        selection: previous.after,
        interfaceId: null,
        edge: null,
        bundle: null,
        entity: null,
        error: null,
        after: null,
        reveal: null,
        back: null,
        revealError: null,
      });
      return;
    }
    let current = true;
    async function readScope() {
      try {
        let page = await loadMapScope(target, () => current);
        let owner = target;
        if (page && mode === "design" && target.id === system.id) {
          owner = publishedRoot(page.items);
          if (owner.id !== system.id) page = await loadMapScope(owner, () => current);
        }
        if (page && current) {
          const completed = page;
          setState(state => finishScope(state, request, completed, owner));
        }
      } catch (error) {
        if (current) setState(state => failScope(
          state, request, error instanceof Error ? error.message : "The map request failed.",
        ));
      }
    }
    void readScope();
    return () => { current = false; };
  }, [active, loading, mode, kind, designTree, request, target]);

  useEffect(() => {
    if (!reveal) return;
    const { id, from, text } = reveal;
    async function find(): Promise<StudioItem | undefined> {
      if (text === undefined) {
        return (await fetchSearch({ id, limit: 1 })).items.find(row => row.id === id && !row.stub);
      }
      const known = [...(response?.items ?? []), ...(response?.groups ?? []), ...(response?.stubs ?? []), ...(response?.scope_chain ?? [])];
      return known.find(entry => entry.id === id) ?? (await fetchSearch({ text, limit: searchLimit })).items.find(entry => entry.id === id);
    }
    async function run() {
      let found: StudioItem | undefined;
      try { found = await find(); }
      catch { return setState(state => failReveal(state, reveal!, text === undefined ? definitionFailed : "Could not load the related item.")); }
      if (found) setState(state => applyReveal(state, reveal!, found, text === undefined ? { from, to: id } : null));
      else setState(state => failReveal(state, reveal!, text === undefined ? definitionFailed : "The related item is not in the search results."));
    }
    void run();
  }, [reveal]);

  const design = useDesignData({
    artifact: kind, mode, response, scope, tree: activeTree, treeError, view, revision, contractSnapshot,
  });

  return {
    artifact: kind, revision, verificationSummary, verification, mode, view, tree: activeTree, treeError, scope, response, status, error, selection, interfaceId, edge, bundle, entity,
    design, positions,
    back: back && selection?.id === back.to ? back.from : null,
    revealError: revealError && revealError.item === selection?.id ? revealError.text : null,
    facet: response ? visibleFacet(response, kind, chosenFacet) : "structure",
    open(item) {
      if (mode === "design" && activeTree) {
        if (item.id === activeTree.root.id) setState(state => beginScope(state, item, "system"));
        else if (activeTree.children.get(item.id)?.length) {
          setState(state => beginScope(state, item, view === "system" ? "components" : "internal"));
        } else if (item.public?.length) setState(state => beginScope(state, item, "interface"));
        else setState(state => choose(state, item));
        return;
      }
      if (canOpenScope(item)) setState(state => beginScope(state, item));
      else setState(state => choose(state, item));
    },
    showResult(item) {
      if (canOpenScope(item) && mode === "explore") {
        setState(state => beginScope(state, item, undefined, item));
        return;
      }
      if (canOpenScope(item) || !item.parent) {
        this.open(item);
        return;
      }
      const asked = lookup + 1;
      const owner = item.parent;
      setState(startLookup);
      // The reply applies only while the person has chosen and opened nothing else since.
      void fetchSearch({ id: owner, limit: 1 }).then(
        page => setState(state => finishLookup(
          state, asked, page.items.find(row => row.id === owner && !row.stub), item)),
        () => setState(state => finishLookup(state, asked, undefined, item)),
      );
    },
    up(index) {
      setState(state => {
        const ancestor = state.scope[index];
        if (!ancestor) return state;
        if (mode === "explore") return beginScope(state, ancestor);
        const view = ancestor.id === activeTree?.root.id || ancestor.id === system.id ? "system" : "components";
        return beginScope(state, ancestor, view);
      });
    },
    setFacet(facet) {
      if (!facetRefusal(facet, kind, response?.coverage?.observed_only === true)) setChosenFacet(facet);
    },
    setView(view) {
      if (mode !== "design" || !activeTree) return;
      setState(state => {
        const owner = viewOwner(view, activeTree, state.scope.at(-1) ?? activeTree.root, state.selection);
        return owner ? beginScope(state, owner, view) : state;
      });
    },
    setMode(next) {
      if (modeRefusal(next, kind)) return;
      if (next === mode) {
        if (next === "explore") {
          // Clicking Explore while already in Explore (or returning from Story) resets to the measured System root.
          setState(state => beginScope(state, system, "system"));
        }
        return;
      }
      setMode(next);
      if (next === "design") {
        const root = (designTree ?? tree)?.root ?? system;
        setState(state => beginScope(state, root, "system"));
      } else if (next === "explore") {
        // Switching back to Explore restores the measured snapshot root without running a source scan.
        setState(state => beginScope(state, system, "system"));
      }
    },
    select(item) {
      setState(state => choose(state, item));
    },
    movePosition(page, card, point) {
      setPositions(previous => new Map(previous).set(page, new Map(previous.get(page)).set(card, point)));
    },
    openDefinition(id) {
      if (selection) setState(state => ({ ...state, reveal: { id, from: selection }, revealError: null }));
    },
    openRelated(id, name) {
      if (selection) setState(state => ({ ...state, reveal: { id, from: selection, text: name }, revealError: null }));
    },
    goBack() {
      if (back) setState(state => choose(state, back.from));
    },
    selectInterface(id) {
      setState(state => ({ ...state, interfaceId: id, edge: null, bundle: null }));
    },
    selectEdge(edge) {
      setState(state => choose(state, null, { edge }));
    },
    selectBundle(bundle) {
      setState(state => choose(state, null, { bundle }));
    },
    selectEntity(entity) {
      setState(state => choose(state, null, { entity }));
    },
    retry() {
      setState(state => beginScope(state, state.target));
    },
    retryTree() {
      setTreeError(null);
      setTreeRequest(request => request + 1);
    },
  };
}
