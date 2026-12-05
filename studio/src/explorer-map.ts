import { button, cards, details, element, get, notice, showError } from "./studio-dom.js";
import type { MapResponse, StudioEdge, StudioItem } from "./studio-model.js";
import { artifactNow, known, pageTrails, state, system } from "./studio-state.js";
import { bindMapPanes, inspector, structure, zoomMap, showMapPanes } from "./explorer-map-layout.js";
import { paintDiagram, prepareDiagram, type DiagramPaint } from "./explorer-map-diagram.js";
import { describeCounts, edgeRelations } from "./explorer-map-edges.js";
import { chooseFacet, facetRefusal, facets, mapView, onRepaint, relationLabel } from "./explorer-map-view.js";
import { markTreeSelection, paintStructure, treeMapAnchor } from "./explorer-tree.js";
import { canOpenScope, paintCards, type CardActions } from "./explorer-uml.js";
import { paintTargetFlow, prepareTargetFlow } from "./explorer-react-flow.js";
import { activeFacet } from "./explorer-map-view.js";
export { prepareTargetFlow } from "./explorer-react-flow.js";

export type MapActions = CardActions & {
  showEvidence(edge: StudioEdge): Promise<void>;
  showAggregates(edges: StudioEdge[], title: string): Promise<void>;
  showRelationList(edges: StudioEdge[], title: string, scope?: MapResponse, shown?: ReadonlySet<string>): void;
};

export function mapSearchArgs(parent: string, text: string) {
  return mapView.response?.scope_truncated && mapView.response.parent === parent
    ? { text, parent } : { text };
}

export function setStoryLink(id: string | null) {
  const url = new URL(location.href);
  if (id) url.searchParams.set("story", id);
  else url.searchParams.delete("story");
  if (url.href !== location.href) history.replaceState(null, "", url);
}

export function setMapControls(active: boolean) {
  cards.classList.remove("target-flow-active");
  get("structure-tree").replaceChildren();
  get("map-modes").hidden = true;
  get("map-components").setAttribute("aria-pressed", String(mapView.mode === "components"));
  get("map-modules").setAttribute("aria-pressed", String(mapView.mode === "modules"));
  showMapPanes(active);
}

export function setMapTree(current: StudioItem, response: { items: StudioItem[] }, query: string | null, actions: CardActions) {
  if (query) structure(false);
  get("structure-toggle").disabled = Boolean(query);
  paintStructure({ parent: current.id, items: query ? [] : response.items }, actions);
}

export function mapParents(item: StudioItem) {
  if (item.stub) return [system, ...(item.context ?? []), { ...item, stub: false }];
  const index = state.ancestors.findIndex((ancestor) => ancestor.id === item.id);
  if (index >= 0) return state.ancestors.slice(0, index + 1);
  const current = state.ancestors.at(-1)?.id ?? system.id;
  const ancestors: StudioItem[] = [];
  let owner = known.get(item.parent ?? "");
  while (owner && owner.id !== current && !state.ancestors.includes(owner) && !ancestors.includes(owner)) {
    ancestors.unshift(owner);
    owner = known.get(owner.parent ?? "");
  }
  return [...state.ancestors, ...ancestors.filter(canOpenScope), item];
}

export function unknownCalls(item: StudioItem, compact = false) {
  const total = item.recorded_calls;
  if (!total || !item.unresolved_calls) return null;
  const missing = item.unresolved_calls.toLocaleString();
  const badge = element("span", "", "map-call-count");
  badge.append(element("span", missing, "unknown"), " / " + total.toLocaleString() +
    (compact ? " unlinked" : " indexed calls unlinked"));
  badge.title = missing + " of " + total.toLocaleString() + " indexed call sites have no linked target. Counts include child scopes.";
  return badge;
}

function componentPublic(item: StudioItem) {
  const section = document.createDocumentFragment();
  if (item.kind === "component" && item.public?.length) {
    section.append(element("h3", "Declared public surface"));
    for (const name of item.public_names ?? []) {
      section.append(element("p", name.display_name, "meta"));
      if (name.identity !== name.display_name) section.append(element("code", name.identity));
    }
  }
  if (Array.isArray(item.planned) && item.planned.length) {
    section.append(element("h3", "Planned public surface"));
    for (const name of item.planned) section.append(element("code", name));
  }
  return section;
}

export function appendSelectionNotes(item: StudioItem, showAggregates: (edges: StudioEdge[], title: string) => Promise<void>) {
  for (const responsibility of item.responsibilities ?? []) details.append(element("p", responsibility));
  details.append(componentPublic(item), mapConnections(item.id, showAggregates));
}

export const prepareMap = prepareDiagram;

function mapContains(scope: string, endpoint: string | null) {
  const visited = new Set();
  for (let id: string | null | undefined = endpoint; id && !visited.has(id); id = known.get(id)?.parent) {
    if (scope === id) return true;
    visited.add(id);
  }
  return false;
}

function focusedMapEdges(id: string | null) {
  if (!id) return [];
  return (mapView.response?.edges ?? [])
    .filter((edge) => edge.source === id || edge.target === id
      || mapContains(id, edge.source) !== mapContains(id, edge.target))
    .sort((a, b) => (b.count ?? 1) - (a.count ?? 1));
}

function mapConnections(id: string, showAggregates: (edges: StudioEdge[], title: string) => Promise<void>) {
  const section = element("section", "");
  const edges = cards.querySelector<HTMLElement>(".map-plane") ? focusedMapEdges(id) : [];
  if (!edges.length) return section;
  section.append(element("h3", "On this map"));
  const groups = new Map<string, StudioEdge[]>();
  for (const edge of edges) {
    const direction = mapContains(id, edge.source) ? "Outgoing" : "Incoming";
    const key = direction + " " + relationLabel(edge);
    groups.set(key, [...(groups.get(key) ?? []), edge]);
  }
  for (const [name, relations] of groups) {
    const count = relations.reduce((total, edge) => total + (edge.count ?? 1), 0);
    section.append(button(name + " × " + count.toLocaleString(),
      () => showAggregates(relations, name), "detail-btn"));
  }
  return section;
}

export function focusMap(id: string | null) {
  markTreeSelection(id);
  const plane = cards.querySelector<HTMLElement>(".map-plane");
  if (!plane) return;
  const selection = id;
  id = treeMapAnchor(id)?.dataset.element ?? null;
  for (const node of plane.querySelectorAll<HTMLElement>("[data-element], [data-group]")) {
    if (node.dataset.element) node.setAttribute("aria-pressed", String(node.dataset.element === selection));
    node.classList.toggle("map-context", id !== selection && node.dataset.element === id);
  }
  plane.querySelector(".map-edges")?.classList.toggle("selecting", selection !== null);
  for (const edge of plane.querySelectorAll<SVGElement>(".map-edge")) {
    const relations = edgeRelations.get(edge) ?? [];
    edge.classList.toggle("dim", selection !== null && !relations.some((relation) =>
      mapContains(selection, relation.source) || mapContains(selection, relation.target)));
  }

}

function paintFacets(response: MapResponse, selected: DiagramPaint["facet"]) {
  const observedOnly = response.coverage?.observed_only === true;
  for (const node of get("map-facets").querySelectorAll<HTMLButtonElement>("button")) {
    const id = facets.find((facet) => facet.id === node.dataset.facet)!.id;
    const refusal = facetRefusal(id, artifactNow().kind, observedOnly);
    node.disabled = refusal !== null;
    node.setAttribute("aria-pressed", String(id === selected));
    node.title = refusal ?? (id === "diff" ? "Diff is shown in the Native report" : "Show " + node.textContent!.toLowerCase() + " relations");
  }
}

function setCounter(response: MapResponse, paint: DiagramPaint, actions: MapActions) {
  paintFacets(response, paint.facet);
  notice.querySelector(".map-summary")?.remove();
  if (!response.edges.length && paint.facet === "structure") return;
  const coverage = response.coverage;
  const incomplete = artifactNow().kind !== "target" && (coverage?.complete === false || coverage?.truncated === true);
  const label = facets.find((facet) => facet.id === paint.facet)!.label;
  notice.append(button(describeCounts(label, paint.counts, incomplete),
    () => actions.showRelationList(response.edges, "Map relations", response, paint.shown), "map-summary"));
}

export function showMapResponse(response: MapResponse, actions: MapActions, prepared: Awaited<ReturnType<typeof prepareMap>> | null, targetLayout: Awaited<ReturnType<typeof prepareTargetFlow>> | null) {
  mapView.response = response;
  for (const stub of response.stubs) {
    for (const node of stub.context ?? []) if (!known.has(node.id)) known.set(node.id, node);
    if (!known.has(stub.id)) known.set(stub.id, stub);
  }
  for (const item of [...response.groups, ...response.items]) known.set(item.id, item);
  cards.classList.toggle("target-flow-active", artifactNow().kind === "target");
  if (artifactNow().kind === "target") {
    if (!targetLayout) throw new Error("The Target layout is unavailable.");
    const repaint = () => {
      const facet = activeFacet(response, "target");
      const kinds = facets.find((entry) => entry.id === facet)?.kinds ?? [];
      paintFacets(response, facet);
      const shown = paintTargetFlow(cards, response, { ...actions, showError }, kinds, targetLayout);
      notice.replaceChildren(button(`${response.edges.length} declared relations · View all`,
        () => actions.showRelationList(response.edges, "Map relations", response, shown), "map-summary"));
    };
    onRepaint(repaint);
    paintStructure(response, actions);
    repaint();
    get("structure-toggle").disabled = false;
    get("inspector-toggle").disabled = false;
    return;
  }
  if (response.scope_truncated && response.module_total != null) {
    notice.textContent = response.module_total.toLocaleString() + " indexed modules · Search this scope to find any module.";
  } else if (response.module_overview && response.module_total != null) {
    notice.textContent = response.module_total.toLocaleString() + " indexed modules · Open a group to explore its contents.";
  }
  const painted = (paint: DiagramPaint) => {
    setCounter(response, paint, actions);
    focusMap(state.selected);
  };
  if (!prepared) {
    onRepaint(null);
    paintStructure(response, actions);
    paintCards(actions);
  } else {
    const repaint = () => {
      paintDiagram(prepared, response, actions, painted);
      zoomMap(0);
    };
    onRepaint(repaint);
    paintDiagram(prepared, response, actions, painted);
    paintStructure(response, actions);
  }
  get("structure-toggle").disabled = false;
  get("inspector-toggle").disabled = false;
  focusMap(state.selected);
  zoomMap(0);
}

export function bindMap(showScope: (ancestors: StudioItem[]) => Promise<void>) {
  bindMapPanes();
  for (const facet of facets) {
    const choice = button(facet.label, () => {
      if (facet.id === "diff") {
        location.assign("/report");
        return;
      }
      chooseFacet(facet.id);
    });
    choice.dataset.facet = facet.id;
    get("map-facets").append(choice);
  }
  for (const mode of (["components", "modules"] as const)) {
    get("map-" + mode).addEventListener("click", () => {
      if (mapView.mode === mode) return;
      mapView.mode = mode;
      pageTrails.delete(state.ancestors.at(-1)?.id ?? system.id);
      showScope(state.ancestors).catch(showError);
    });
  }
  cards.addEventListener("click", (event) => {
    if (event.target instanceof Element && !event.target.closest("button, a, summary, [role=button]") && event.target.closest(".map-plane")) {
      state.selected = null;
      for (const node of cards.querySelectorAll("[data-element]")) node.setAttribute("aria-pressed", "false");
      focusMap(null);
      inspector(false);
    }
  });
}
