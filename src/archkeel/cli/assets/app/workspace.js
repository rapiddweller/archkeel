import { useEffect, useState } from "react";
import { loadMapScope } from "./map-scope.js";
import { beginScope, canOpenScope, failScope, facetRefusal, finishScope, initialScope, visibleFacet, } from "./workspace-state.js";
export function useWorkspace(artifact, active) {
    const [state, setState] = useState(initialScope);
    const [chosenFacet, setChosenFacet] = useState(null);
    const { request, target, scope, response, status, error, selection, edge, bundle } = state;
    const loading = status === "loading";
    useEffect(() => {
        if (!active || !loading)
            return;
        let current = true;
        void loadMapScope(target, () => current).then(page => { if (page && current)
            setState(state => finishScope(state, request, page)); }, (error) => {
            if (current)
                setState(state => failScope(state, request, error instanceof Error ? error.message : "The map request failed."));
        });
        return () => { current = false; };
    }, [active, loading, request, target]);
    return {
        artifact, scope, response, status, error, selection, edge, bundle,
        facet: response ? visibleFacet(response, artifact, chosenFacet) : "structure",
        open(item) {
            if (canOpenScope(item))
                setState(state => beginScope(state, item));
            else
                setState(state => ({ ...state, selection: item, edge: null, bundle: null }));
        },
        up(index) {
            setState(state => {
                const ancestor = state.scope[index];
                return ancestor ? beginScope(state, ancestor) : state;
            });
        },
        setFacet(facet) {
            if (!facetRefusal(facet, artifact, response?.coverage?.observed_only === true))
                setChosenFacet(facet);
        },
        select(item) {
            setState(state => ({ ...state, selection: item, edge: null, bundle: null }));
        },
        selectEdge(edge) {
            setState(state => ({ ...state, edge, bundle: null, selection: null }));
        },
        selectBundle(bundle) {
            setState(state => ({ ...state, bundle, edge: null, selection: null }));
        },
        retry() {
            setState(state => beginScope(state, state.target));
        },
    };
}
