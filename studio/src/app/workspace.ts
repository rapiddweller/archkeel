import { useEffect, useState } from "react";
import type { CardPositions, StudioArtifact, StudioItem } from "../studio-model.js";
import type { FacetId, Workspace } from "./contracts.js";
import { fetchSearch } from "../studio-api.js";
import { loadArchitectureTree, publishedRoot, type ArchitectureTree } from "./architecture-tree.js";
import { modeFor, modeRefusal, viewOwner } from "./design-navigation.js";
import { useDesignData } from "./design-data.js";
import { loadMapScope } from "./map-scope.js";
import {
  applyReveal, beginScope, canOpenScope, choose, failReveal, failScope, facetRefusal, finishScope, initialScope, system, visibleFacet,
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
  const {
    request, target, view, scope, response, status, error, selection, interfaceId, edge, bundle, entity, reveal, back, revealError,
  } = state;
  const loading = status === "loading";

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
    artifact: kind, revision, mode, view, tree, treeError, scope, response, status, error, selection, interfaceId, edge, bundle, entity,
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
      const asked = request;
      const owner = item.parent;
      // The reply applies only while no other scope has been asked for since.
      void fetchSearch({ id: owner, limit: 1 }).then(
        page => setState(state => {
          const found = page.items.find(row => row.id === owner && !row.stub);
          if (state.request !== asked) return state;
          return found ? beginScope(state, found, undefined, item) : choose(state, item);
        }),
        () => setState(state => state.request === asked ? choose(state, item) : state),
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
