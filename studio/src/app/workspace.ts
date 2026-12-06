import { useEffect, useState } from "react";
import type { StudioArtifact } from "../studio-model.js";
import type { FacetId, Workspace } from "./contracts.js";
import { loadArchitectureTree, publishedRoot, type ArchitectureTree } from "./architecture-tree.js";
import { modeFor, modeRefusal, viewOwner } from "./design-navigation.js";
import { useDesignData } from "./design-data.js";
import { loadMapScope } from "./map-scope.js";
import {
  beginScope, canOpenScope, failScope, facetRefusal, finishScope, initialScope, system, visibleFacet,
} from "./workspace-state.js";

export function useWorkspace(artifact: StudioArtifact, active: boolean): Workspace {
  const { kind, contract_revision: revision } = artifact;
  const [state, setState] = useState(initialScope);
  const [chosenFacet, setChosenFacet] = useState<FacetId | null>(null);
  const [mode, setMode] = useState(() => modeFor(kind));
  const [tree, setTree] = useState<ArchitectureTree | null>(null);
  const [treeError, setTreeError] = useState<string | null>(null);
  const [treeRequest, setTreeRequest] = useState(0);
  const { request, target, view, scope, response, status, error, selection, interfaceId, edge, bundle } = state;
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

  const design = useDesignData({ mode, response, scope, tree, treeError, view, revision });

  return {
    artifact: kind, revision, mode, view, tree, treeError, scope, response, status, error, selection, interfaceId, edge, bundle,
    design,
    facet: response ? visibleFacet(response, kind, chosenFacet) : "structure",
    open(item) {
      if (mode === "design" && tree) {
        if (item.id === tree.root.id) setState(state => beginScope(state, item, "system"));
        else if (tree.children.get(item.id)?.length) {
          setState(state => beginScope(state, item, view === "system" ? "components" : "internal"));
        } else if (item.public?.length) setState(state => beginScope(state, item, "interface"));
        else setState(state => ({ ...state, selection: item, interfaceId: null, edge: null, bundle: null }));
        return;
      }
      if (canOpenScope(item)) setState(state => beginScope(state, item));
      else setState(state => ({ ...state, selection: item, interfaceId: null, edge: null, bundle: null }));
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
      setState(state => ({ ...state, selection: item, interfaceId: null, edge: null, bundle: null }));
    },
    selectInterface(id) {
      setState(state => ({ ...state, interfaceId: id, edge: null, bundle: null }));
    },
    selectEdge(edge) {
      setState(state => ({ ...state, edge, bundle: null, selection: null, interfaceId: null }));
    },
    selectBundle(bundle) {
      setState(state => ({ ...state, bundle, edge: null, selection: null, interfaceId: null }));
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
