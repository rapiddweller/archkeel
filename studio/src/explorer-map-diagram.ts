import { button, cards, details, element, selectionHeading, showError } from "./studio-dom.js";
import { artifactNow, state } from "./studio-state.js";
import type { MapResponse, StudioItem } from "./studio-model.js";
import { architecturePorts } from "./explorer-map-graph.js";
import type { ArchitecturePort } from "./explorer-map-graph.js";
import { placeArchitectureBands, tileWidth, tileHeight } from "./explorer-map-bands.js";
import { inspector, mapPosition, zoomMap } from "./explorer-map-layout.js";
import { activeFacet, declaredSignature, externalResources, facets, type FacetId } from "./explorer-map-view.js";
import { paintEdges, routeEdges, type EdgeCounts } from "./explorer-map-edges.js";
import { itemKind, itemLanguage, umlCard } from "./explorer-uml.js";
import type { MapActions } from "./explorer-map.js";

type Prepared = Map<string, HTMLElement>;
export interface DiagramPaint {
  facet: FacetId;
  counts: EdgeCounts;
  shown: ReadonlySet<string>;
}
const bandChoices = new Map<string, Map<string, boolean>>();
const text = (item: StudioItem) => item.display_name ?? item.name;
const isPlanned = (item: StudioItem) => item.is_planned === true || item.planned === true;

export function prepareDiagram(response: MapResponse, actions: MapActions): Prepared {
  const tiles = new Map<string, HTMLElement>();
  const ports = architecturePorts(response);
  const groupIds = new Set(response.groups.map((group) => group.id));
  for (const item of response.items) {
    const tile = element("div", "", `map-tile tile-${item.kind}`);
    tile.style.width = `${tileWidth}px`;
    const card = umlCard(item, actions, false);
    card.querySelector(".uml-purpose")?.remove();
    card.title = text(item);
    const head = card.querySelector(".uml-head");
    const stereotype = head?.querySelector(".uml-stereotype");
    if (response.coverage?.observed_only && item.kind === "component" && stereotype) {
      stereotype.textContent = `${itemKind(item, true)} · ${itemLanguage(item)}`;
    }
    if (stereotype) {
      const kind = item.layer && !groupIds.has(item.parent ?? "") ? item.layer : stereotype.textContent;
      stereotype.textContent = isPlanned(item) ? `${kind} · planned` : kind;
    }
    if (isPlanned(item)) tile.classList.add("planned");
    const signature = declaredSignature(item);
    if (signature) card.title += ` ${signature}`;
    if (item.kind === "module" && item.path) {
      const name = head?.querySelector(".uml-name");
      if (name) name.textContent = item.path.split("/").at(-1) ?? text(item);
    }

    const entries = ports.filter((port) => port.node === item.id);
    tile.append(card);
    if (entries.length) {
      const publicCount = entries.filter((entry) => entry.kind === "public").length;
      const label = publicCount ? `${publicCount} public` : `${entries.length} interface${entries.length === 1 ? "" : "s"}`;
      tile.append(button(label, () => openPorts(item, entries, response, actions), "map-port-group"));
    }
    tiles.set(item.id, tile);

  }
  return tiles;
}

function openPorts(item: StudioItem, ports: ArchitecturePort[], response: MapResponse, actions: MapActions) {
  inspector(true);
  selectionHeading(text(item), "Published interfaces");
  for (const port of ports) {
    const records = response.edges.filter((edge) => port.kind === "public"
      ? edge.target === item.id && port.identity !== undefined && edge.through?.includes(port.identity)
      : edge.kind === "interface" && JSON.stringify(["interface", edge.id, port.side]) === port.id);
    const opening = button(port.label, () => actions.showAggregates(records, port.label), "detail-btn", port.identity ?? port.label);
    opening.disabled = records.length === 0;
    details.append(opening);
    if (!records.length) details.append(element("p", "No published use of this port in this map.", "meta"));
  }
}

type OutsideGroup = { label: string; members: StudioItem[]; children: Map<string, OutsideGroup> };

function outsidePanel(response: MapResponse, actions: MapActions, facet: FacetId) {
  const panel = element("aside", "", "map-outside-panel");
  const resources = externalResources(response);
  const kinds = facets.find((item) => item.id === facet)?.kinds ?? [];
  const edges = response.edges.filter((edge) => facet === "structure" || kinds.includes(edge.kind));
  const endpoints = new Set(edges.flatMap((edge) => edge.target ? [edge.source, edge.target] : [edge.source]));
  const root: OutsideGroup = {
    label: "Outside scope",
    members: response.stubs.filter((stub) => endpoints.has(stub.id)),
    children: new Map(),
  };
  for (const stub of root.members) {
    let branch = root;
    for (const item of [...(stub.context ?? []), stub]) {
      if (item.kind !== "part" && item.kind !== "layer" && item.kind !== "component") continue;
      let child = branch.children.get(item.id);
      if (!child) {
        child = { label: text(item), members: [], children: new Map() };
        branch.children.set(item.id, child);
      }
      child.members.push(stub);
      branch = child;
    }
  }
  function branchElement(group: OutsideGroup) {
    const branch = element("details", "");
    const summary = element("summary", `${group.label} · ${group.members.length}`, undefined, group.label);
    branch.append(summary, button("Relations", () => {
      const ids = new Set(group.members.map((item) => item.id));
      actions.showRelationList(edges.filter((edge) => ids.has(edge.source)
        || (edge.target !== null && ids.has(edge.target))), group.label);
    }, "map-outside-action"));
    const grouped = new Set<string>();
    for (const child of group.children.values()) {
      branch.append(branchElement(child));
      for (const item of child.members) grouped.add(item.id);
    }
    for (const item of group.members) {
      if (grouped.has(item.id)) continue;
      branch.append(button(text(item), () => actions.open(item), "map-outside-action", text(item)));
    }
    return branch;
  }
  if (root.members.length) panel.append(branchElement(root));
  if (resources.size) {
    const group = element("details", "");
    group.append(element("summary", `External resources (imports) · ${resources.size}`));
    for (const [id, records] of resources) {
      const name = records[0].target_name ?? id;
      group.append(button(name, () => actions.showRelationList(records, name), "map-outside-action"));
    }
    panel.append(group);
  }
  return panel;
}

export function paintDiagram(prepared: Prepared, response: MapResponse, actions: MapActions, painted: (paint: DiagramPaint) => void) {
  const scope = state.ancestors.at(-1);
  const key = `${response.snapshot}:${response.parent}`;
  const choices = bandChoices.get(key) ?? new Map<string, boolean>();
  const layout = placeArchitectureBands(response, choices);
  const plane = element("section", "", "map-plane");
  plane.setAttribute("aria-label", "Architecture diagram");
  const underlay = element("section", "", "map-scope-underlay");
  underlay.dataset.scopeKind = scope?.kind ?? "system";
  const heading = scope ? text(scope) : response.parent;
  underlay.append(element("h2", heading, undefined, heading));

  mapPosition(underlay, 0, 0, layout.underlay.width, layout.underlay.height);
  plane.append(underlay);
  const facet = activeFacet(response, artifactNow().kind);
  const { routed, counts } = routeEdges(response, layout, facet);
  paintEdges(plane, routed, layout.underlay.width, layout.underlay.height,
    [...layout.boxes.values(), ...[...layout.folded].flatMap((id) => layout.frames.get(id) ?? [])],
    (edges) => {
      if (edges.length === 1) actions.showEvidence(edges[0]).catch(showError);
      else actions.showRelationList(edges, `${edges.length} relations on this line`);
    });
  const sidebar = outsidePanel(response, actions, facet);
  const width = layout.underlay.width + (sidebar.childElementCount ? 218 : 0);
  const height = Math.max(layout.underlay.height, sidebar.childElementCount ? 112 : 0);
  if (sidebar.childElementCount) {
    mapPosition(sidebar, layout.underlay.width + 12, 0, 206);
    sidebar.style.maxHeight = `${Math.max(260, height)}px`;
    plane.append(sidebar);
  }

  mapPosition(plane, 0, 0, width, height);
  function toggleScope(id: string) {
    choices.set(id, layout.folded.has(id));
    bandChoices.set(key, choices);
    paintDiagram(prepared, response, actions, painted);
    zoomMap(0);
  }
  if (layout.folded.has(response.parent) || choices.has(response.parent)) {
    const toggle = button(`${layout.folded.has(response.parent) ? "Show" : "Hide"} contents · ${response.items.length}`,
      () => toggleScope(response.parent), "map-content-toggle");
    toggle.setAttribute("aria-expanded", String(!layout.folded.has(response.parent)));
    underlay.append(toggle);
  }
  if (!response.items.length && !response.groups.length) {
    const message = artifactNow().kind === "target" && state.ancestors.length < 2
      ? "No components declared yet" : scope && declaredSignature(scope) || "No contents in this scope";
    underlay.append(element("p", message, "map-empty", message));
  }
  const containers = new Map<string, HTMLElement>();
  const scopeGroups = new Map(response.groups.map((group) => [group.id, group]));
  function frame(id: string): HTMLElement {
    const existing = containers.get(id);
    if (existing) return existing;
    const group = scopeGroups.get(id)!;
    const at = layout.frames.get(id)!;
    const parentAt = layout.frames.get(group.parent ?? "");
    const host = parentAt && group.parent ? frame(group.parent) : underlay;
    const rank = group.layer_rank;
    const section = element("section", "", `map-group ${rank === undefined ? "navigation-group" : "layer"}`);
    section.dataset.group = id;
    section.setAttribute("aria-label", text(group));
    mapPosition(section, at.left - (parentAt?.left ?? 0), at.top - (parentAt?.top ?? 0),
      at.right - at.left, at.bottom - at.top);
    const header = element("div", "", "map-band-heading");
    const caption = rank === undefined ? text(group) : `LAYER ${rank + 1}  ${text(group)}`;
    header.append(element("strong", caption, undefined, caption));
    const count = response.items.filter((item) => item.parent === id).length;
    const collapsed = layout.folded.has(id);
    const toggle = button(`Components ${collapsed ? "›" : "⌄"} ${count}`, () => {
      toggleScope(id);
    });
    toggle.setAttribute("aria-expanded", String(!collapsed));
    header.append(toggle, button("Open", () => actions.open(group), "map-band-open"));
    section.append(header);
    containers.set(id, section);
    host.append(section);
    return section;
  }
  for (const id of layout.frames.keys()) frame(id);
  for (const item of response.items) {
    const box = layout.boxes.get(item.id);
    const tile = prepared.get(item.id);
    if (!box || !tile) continue;
    const host = item.parent ? containers.get(item.parent) : undefined;
    const at = host ? layout.frames.get(item.parent ?? "") : undefined;
    mapPosition(tile, box.left - (at?.left ?? 0), box.top - (at?.top ?? 0), tileWidth, tileHeight);
    (host ?? underlay).append(tile);
  }
  cards.replaceChildren(plane);
  painted({ facet, counts, shown: new Set(routed.flatMap(({ edges }) => edges.map((edge) => edge.id))) });
}
