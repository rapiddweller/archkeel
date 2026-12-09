import { useEffect, useState } from "react";
import type { CardPositions, StudioArtifact, StudioItem } from "../model/studio-model.js";
import type { FacetId, VerificationSummary, Workspace } from "./contracts.js";
import { fetchSearch, fetchVerification } from "../api/studio-api.js";
import { loadArchitectureTree, publishedRoot, type ArchitectureTree } from "./architecture-tree.js";
import { modeFor, modeRefusal, viewOwner } from "./design-navigation.js";
import { useDesignData } from "./design-data.js";
import { loadMapScope } from "./map-scope.js";
import {
  applyReveal, beginScope, canOpenScope, choose, failReveal, failScope, facetRefusal, finishLookup, finishScope, initialScope,
  startLookup, system, visibleFacet,
} from "./workspace-state.js";

const searchLimit = 50;
const definitionFailed = "Could not open the published type definition.";

export function useWorkspace(artifact: StudioArtifact, active: boolean): Workspace {
  const { kind, contract_revision: revision } = artifact;
  const [state, setState] = useState(initialScope);
  const [chosenFacet, setChosenFacet] = useState<FacetId | null>(null);
  const [mode, setMode] = useState(() => modeFor(kind));
  const [tree, setTree] = useState<ArchitectureTree | null>(null);
  const [treeError, setTreeError] = useState<string | null>(null);
  const [treeRequest, setTreeRequest] = useState(0);
  const [positions, setPositions] = useState<CardPositions>(new Map());
  const [verificationSummary, setVerificationSummary] = useState<VerificationSummary | null>(null);
  const {
    request, lookup, target, view, scope, response, status, error, selection, interfaceId, edge, bundle, entity, reveal, back,
    revealError,
  } = state;
  const loading = status === "loading";
  const snapshotId = response?.snapshot ?? null;
  const observedOnly = response?.coverage?.observed_only === true;

  useEffect(() => {
    if (!active || kind !== "verification" || !snapshotId || observedOnly) {
      setVerificationSummary(null);
      return;
    }
    let current = true;
    const parts = (artifact.identity?.parts ?? [])
      .map(entry => entry.part)
      .filter((part): part is string => typeof part === "string" && part.length > 0);
    void fetchVerification().then(
      page => {
        if (!current) return;
        const v = page.verification;
        if (page.kind === "discovery" || v === null) {
          setVerificationSummary(null);
          return;
        }
        const evaluated = v.revision.contract_revision ?? null;
        const unknownIdentity = !page.identity_known || !evaluated;
        const shownKind = unknownIdentity && page.kind === "current" ? "historical" : page.kind;
        setVerificationSummary({
          status: v.status,
          kind: shownKind,
          freshness: page.freshness,
          scope: v.scope,
          parts,
          contractRevision: evaluated,
          snapshot: snapshotId,
          counts: v.counts,
          findingsCount: v.findings_count,
          gapsCount: v.gaps_count,
        });
      },
      () => { if (current) setVerificationSummary(null); },
    );
    return () => { current = false; };
  }, [active, artifact.identity, kind, observedOnly, snapshotId]);

  useEffect(() => {
    if (!active || tree) return;
    let current = true;
    void loadArchitectureTree(() => current).then(
      tree => { if (tree && current) setTree(tree); },
      (error: unknown) => {
        if (current) setTreeError(error instanceof Error ? error.message : "The architecture tree request failed.");
        current = false;
      },
    );
    return () => { current = false; };
  }, [active, tree, treeRequest]);

  useEffect(() => {
    if (!active || !loading) return;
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
  }, [active, loading, mode, request, target]);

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

  const design = useDesignData({ mode, response, scope, tree, treeError, view, revision });

  return {
    artifact: kind, revision, verificationSummary, mode, view, tree, treeError, scope, response, status, error, selection, interfaceId, edge, bundle, entity,
    design, positions,
    back: back && selection?.id === back.to ? back.from : null,
    revealError: revealError && revealError.item === selection?.id ? revealError.text : null,
    facet: response ? visibleFacet(response, kind, chosenFacet) : "structure",
    open(item) {
      if (mode === "design" && tree) {
        if (item.id === tree.root.id) setState(state => beginScope(state, item, "system"));
        else if (tree.children.get(item.id)?.length) {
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
        const view = ancestor.id === tree?.root.id || ancestor.id === system.id ? "system" : "components";
        return beginScope(state, ancestor, view);
      });
    },
    setFacet(facet) {
      if (!facetRefusal(facet, kind, response?.coverage?.observed_only === true)) setChosenFacet(facet);
    },
    setView(view) {
      if (mode !== "design" || !tree) return;
      setState(state => {
        const owner = viewOwner(view, tree, state.scope.at(-1) ?? tree.root, state.selection);
        return owner ? beginScope(state, owner, view) : state;
      });
    },
    setMode(next) {
      if (!modeRefusal(next, kind)) setMode(next);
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
