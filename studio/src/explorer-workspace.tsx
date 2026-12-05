import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, type Page } from "./studio-api.js";
import type { MapEdge, MapResponse, StudioItem } from "./studio-model.js";
import {
  button, cards, details, element, get, notice, selectionHeading, showError,
} from "./studio-dom.js";
import { loadMapScope } from "./explorer-map-layout.js";
import {
  activeFacet, facets, mapSearchArgs, onRepaint, paintFacets,
} from "./explorer-map-view.js";
import { known, state, system } from "./studio-state.js";
import { markTreeSelection, paintStructure } from "./explorer-tree.js";
import type { CardActions } from "./explorer-uml.js";
import {
  prepareTargetFlow, TargetFlow, visibleTargetRelations, type DiagramNode, type FlowActions,
} from "./explorer-react-flow";

interface WorkspaceActions extends CardActions {
  showEvidence(edge: MapEdge, scope?: StudioItem[]): Promise<void>;
  showRelationList(
    edges: MapEdge[], title: string, response?: MapResponse, shown?: ReadonlySet<string>,
    backScope?: StudioItem[],
  ): void;
  open(item: StudioItem, ancestors?: StudioItem[]): Promise<void>;
  select(
    item: StudioItem, active?: () => boolean, response?: MapResponse | null, scope?: StudioItem[],
  ): Promise<void>;
}

interface SearchPage {
  text: string;
  cursor: string;
  previous: string[];
  next: string | null;
  items: StudioItem[];
}

interface Workspace {
  scope: StudioItem[];
  response: MapResponse | null;
  layout: DiagramNode[];
  selection: StudioItem | null;
  search: SearchPage | null;
  loading: boolean;
  error: string | null;
}

export interface WorkspaceController {
  showScope(ancestors: StudioItem[]): Promise<void>;
  search(text: string): Promise<void>;
  changePage(forward: boolean): Promise<void>;
  currentScope(): StudioItem[];
}

interface WorkspaceProps {
  actions: WorkspaceActions;
  onReady(controller: WorkspaceController): void;
  onScopeChange(scope: StudioItem[], response: MapResponse): void;
}
export type { WorkspaceProps };

function scopeChain(response: MapResponse, requested: StudioItem[]) {
  const current = requested.at(-1) ?? system;
  const chain = response.scope_chain[0]?.id === system.id
    ? response.scope_chain : [system, ...response.scope_chain];
  const published = chain.at(-1);
  if (published?.id === current.id) {
    return [...chain.slice(0, -1), { ...current, ...published }];
  }
  return current.id === system.id ? chain : [...chain, current];
}

function SearchResults({
  page, selected, onSelect, onOpen, onPage,
}: {
  page: SearchPage;
  selected: string | null;
  onSelect(item: StudioItem): void;
  onOpen(item: StudioItem): void;
  onPage(forward: boolean): void;
}) {
  return <div className="target-search">
    <div className="plate-grid">{page.items.map((item) => <button
      key={item.id}
      type="button"
      className="card uml-card"
      aria-pressed={selected === item.id}
      onClick={() => onSelect(item)}
      onDoubleClick={() => onOpen(item)}
      onKeyDown={(event) => {
        if (event.key !== "Enter") return;
        event.preventDefault();
        onOpen(item);
      }}
    >
      <span className="uml-head">
        <span className="uml-stereotype">{item.kind}</span>
        <strong className="uml-name">{item.display_name ?? item.name}</strong>
      </span>
    </button>)}</div>
    {!page.items.length && <p>No matching declarations.</p>}
    <nav aria-label="Search result pages">
      <button type="button" disabled={!page.previous.length} onClick={() => onPage(false)}>
        Previous elements
      </button>
      <button type="button" disabled={!page.next} onClick={() => onPage(true)}>
        More elements
      </button>
    </nav>
  </div>;
}

export function WorkspaceRoot({ actions, onReady, onScopeChange }: WorkspaceProps) {
  const [workspace, setWorkspace] = useState<Workspace>({
    scope: [system], response: null, layout: [], selection: null,
    search: null, loading: true, error: null,
  });
  const workspaceRef = useRef(workspace);
  workspaceRef.current = workspace;
  const request = useRef(0);
  const selectionRequest = useRef(0);
  const [facetRefresh, setFacetRefresh] = useState(0);

  const commit = useCallback((next: Workspace) => {
    workspaceRef.current = next;
    setWorkspace(next);
  }, []);

  const showScope = useCallback(async (ancestors: StudioItem[]) => {
    const sequence = ++request.current;
    ++selectionRequest.current;
    ++state.request;
    const current = ancestors.at(-1) ?? system;
    const previous = workspaceRef.current;
    commit({ ...previous, loading: true, error: null, search: null });
    notice.dataset.scopeState = "loading";
    notice.textContent = "Loading scope: " + current.name;
    try {
      const response = await loadMapScope(current, () => sequence === request.current);
      if (!response || sequence !== request.current) return;
      const layout = await prepareTargetFlow(response);
      if (sequence !== request.current) return;
      const scope = scopeChain(response, ancestors);
      const sameScope = scope.at(-1)?.id === workspaceRef.current.scope.at(-1)?.id
        && workspaceRef.current.search === null;
      const selection = sameScope ? workspaceRef.current.selection : null;
      for (const item of [...scope, ...response.groups, ...response.items, ...response.stubs]) {
        known.set(item.id, item);
      }
      commit({
        ...workspaceRef.current, scope, response, layout,
        selection, search: null, loading: false, error: null,
      });
      notice.textContent = "";
      notice.dataset.scopeState = "complete";
    } catch (error) {
      if (sequence !== request.current) return;
      commit({ ...workspaceRef.current, loading: false, error: error instanceof Error ? error.message : "The request failed." });
      showError(error, () => showScope(ancestors));
      notice.dataset.scopeState = "partial";
      notice.prepend("Partial scope: " + current.name + ". ");
    }
  }, [commit]);

  const searchPage = useCallback(async (text: string, cursor: string, previous: string[]) => {
    const sequence = ++request.current;
    ++selectionRequest.current;
    ++state.request;
    const current = workspaceRef.current;
    commit({
      ...current, selection: null,
      search: { text, cursor, previous, next: null, items: [] },
      loading: true, error: null,
    });
    selectionHeading("Search results", "Search");
    details.append(element("p", "Search target declarations."));
    notice.textContent = "Searching: " + text;
    notice.dataset.scopeState = "loading";
    try {
      const args = mapSearchArgs(current.scope.at(-1)?.id ?? system.id, text, current.response);
      const result = await api<Page<StudioItem>>("search", { ...args, limit: 12, cursor });
      if (sequence !== request.current) return;
      for (const item of result.items) known.set(item.id, item);
      commit({
        ...workspaceRef.current,
        search: { text, cursor, previous, next: result.next_cursor, items: result.items },
        loading: false, error: null,
      });
      get("previous").hidden = get("more").hidden = true;
      notice.textContent = "";
      delete notice.dataset.scopeState;
    } catch (error) {
      if (sequence !== request.current) return;
      commit({ ...workspaceRef.current, loading: false, error: error instanceof Error ? error.message : "The request failed." });
      showError(error, () => searchPage(text, cursor, previous));
      notice.dataset.scopeState = "partial";
    }
  }, [commit]);

  const search = useCallback((text: string) => {
    const query = text.trim();
    return query ? searchPage(query, "", []) : Promise.resolve();
  }, [searchPage]);

  const changePage = useCallback((forward: boolean) => {
    const page = workspaceRef.current.search;
    if (!page) return Promise.resolve();
    if (forward && page.next) {
      return searchPage(page.text, page.next, [...page.previous, page.cursor]);
    }
    if (!forward && page.previous.length) {
      const cursor = page.previous.at(-1);
      if (cursor !== undefined) return searchPage(page.text, cursor, page.previous.slice(0, -1));
    }
    return Promise.resolve();
  }, [searchPage]);

  const open = useCallback((item: StudioItem) =>
    actions.open(item, workspaceRef.current.scope), [actions]);
  const select = useCallback((item: StudioItem) => {
    const sequence = ++selectionRequest.current;
    const current = workspaceRef.current;
    ++state.request;
    const inspectorRequest = state.request;
    commit({ ...current, selection: item });
    return actions.select(item,
      () => sequence === selectionRequest.current && state.request === inspectorRequest
        && workspaceRef.current.selection?.id === item.id,
      current.response, current.scope);
  }, [actions, commit]);
  const flowActions = useMemo<FlowActions>(() => ({
    open, select,
    showEvidence: (edge) => actions.showEvidence(edge, workspaceRef.current.scope),
    showError,
  }), [actions.showEvidence, open, select]);
  const treeActions = useMemo(() => ({
    open,
    select,
    drawArrows: actions.drawArrows,
  } satisfies CardActions), [actions.drawArrows, open, select]);

  useEffect(() => {
    const controller = {
      showScope, search, changePage, currentScope: () => workspaceRef.current.scope,
    };
    onReady(controller);
    onRepaint(() => setFacetRefresh((value) => value + 1));
    void showScope([system]);
    return () => {
      ++request.current;
      ++selectionRequest.current;
      onRepaint(null);
    };
  }, [changePage, onReady, search, showScope]);

  useEffect(() => {
    cards.classList.add("target-flow-active");
    return () => cards.classList.remove("target-flow-active");
  }, []);

  useEffect(() => {
    if (!workspace.response) return;
    onScopeChange(workspace.scope, workspace.response);
  }, [onScopeChange, workspace.response, workspace.scope]);

  useEffect(() => {
    if (!workspace.response) return;
    paintStructure(workspace.response, treeActions, workspace.scope, workspace.selection?.id ?? null);
    markTreeSelection(workspace.selection?.id ?? null);
  }, [treeActions, workspace.response, workspace.scope, workspace.selection]);

  const response = workspace.response;
  const facet = response ? activeFacet(response, "target") : "structure";
  const kinds = useMemo(() => facets.find((entry) => entry.id === facet)?.kinds ?? [], [facet]);
  const shown = useMemo(() => new Set(response
    ? visibleTargetRelations(response, workspace.layout, kinds).map((edge) => edge.id) : []),
  [kinds, response, workspace.layout]);

  useEffect(() => {
    if (!response) return;
    paintFacets(response, "target");
    notice.replaceChildren(button(`${response.edges.length} declared relations · View all`,
      () => actions.showRelationList(response.edges, "Map relations", response, shown, workspace.scope), "map-summary"));
  }, [actions, facetRefresh, response, shown, workspace.scope]);

  return <section className="target-flow" aria-label="Target workspace" data-revision={response?.snapshot ?? ""}>
    {workspace.search
      ? <SearchResults page={workspace.search} selected={workspace.selection?.id ?? null}
          onSelect={select} onOpen={open} onPage={changePage} />
      : response
        ? <TargetFlow key={`${response.snapshot}:${response.parent}`} response={response}
            actions={flowActions} nodes={workspace.layout} kinds={kinds}
            selected={workspace.selection?.id ?? null} />
        : <p role={workspace.error ? "alert" : "status"}>
          {workspace.error ?? "Loading scope: System"}
          {workspace.error && <button type="button" onClick={() => void showScope(workspace.scope)}>Retry</button>}
        </p>}
    {workspace.loading && workspace.search && <p role="status">Searching…</p>}
    {workspace.error && response && !workspace.search && <p role="alert">{workspace.error}</p>}
  </section>;
}
