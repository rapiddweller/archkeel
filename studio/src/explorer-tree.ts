import { breakPath, button, cards, element, get, showError, svgElement } from "./studio-dom.js";
import type { MapResponse, StudioItem } from "./studio-model.js";
import { known, state, system } from "./studio-state.js";
import { loadMapScope, panMapTo } from "./explorer-map-layout.js";
import { canOpenScope, type CardActions } from "./explorer-uml.js";

type TreeItems = { items: StudioItem[]; groups?: StudioItem[]; coverage?: MapResponse["coverage"] };
type ChildrenByParent = Map<string | null | undefined, StudioItem[]>;

const treeTypes: Record<string, [string, string]> = {
  system: ["System", "M2 3h12v10H2z M5 6h6v4H5z"],
  part: ["System part", "M2 2h12v12H2z M2 6h12"],
  layer: ["Layer", "M2 5l6-3 6 3-6 3z M2 8l6 3 6-3 M2 11l6 3 6-3"],
  component: ["Component", "M5 2h9v12H5 M2 4h6v3H2z M2 9h6v3H2z"],
  file_group: ["File group", "M1.5 4h5l2 2h6v7h-13z M1.5 4v-2h5l2 2h6v2"],
  directory: ["Folder", "M1.5 4h5l2 2h6v7h-13z M1.5 4v-2h5l2 2h6v2"],
  module: ["Module", "M3 2h7l3 3v9H3z M10 2v3h3 M5 8h6 M5 11h6"],
  file: ["File", "M3 2h7l3 3v9H3z M10 2v3h3"],
  class: ["Class", "M2 2h12v12H2z M2 6h12 M2 10h12"],
  function: ["Function", "M5 13l2-9c.4-2 2-2.5 4-1 M4 7h7"],
  method: ["Method", "M2 11V5l4 4 4-4v6 M12 10l2 2 1-2"],
  property: ["Property", "M4 13V3h5a3 3 0 010 6H4"],
  interface: ["Interface", "M8 13v-4 M5 6a3 3 0 106 0 3 3 0 10-6 0z"],
};
const treeExpansion = new Map<string, boolean>();
let treeDescription = 0;

function treeGlyph(parent: HTMLElement, path: string, className: string) {
  const svg = svgElement("svg", { class: className, viewBox: "0 0 16 16", "aria-hidden": "true" }, parent);
  svgElement("path", { d: path }, svg);
}

export function treeMapAnchor(id: string | null) {
  const visible = new Map([...cards.querySelectorAll<HTMLElement>("[data-element]")].map((node) => [node.dataset.element, node]));
  const visited = new Set();
  for (let next: string | null | undefined = id; next && !visited.has(next); next = known.get(next)?.parent) {
    if (visible.has(next)) return visible.get(next);
    visited.add(next);
  }
  return null;
}

export function markTreeSelection(id: string | null) {
  for (const node of get("structure-tree").querySelectorAll<HTMLButtonElement>("button[data-tree-node]")) {
    const selected = node.dataset.treeNode === id;
    node.setAttribute("aria-pressed", String(selected));
    if (!selected) continue;
    for (let branch = node.closest<HTMLElement>(".tree-children"); branch; branch = branch.parentElement?.closest<HTMLElement>(".tree-children") ?? null) {
      if (branch.hidden) branch.parentElement?.querySelector<HTMLButtonElement>(":scope > .tree-row .tree-disclosure")?.click();
    }
  }
}

function pickTreeNode(item: StudioItem, select: CardActions["select"]) {
  const card = treeMapAnchor(item.id);
  const result = select(item);
  panMapTo(card);
  return result;
}

function treeBranch(actions: Pick<CardActions, "open" | "select">, scope: string, item: StudioItem, name: string, type: string, description: HTMLElement,
  row: HTMLElement, branch: HTMLUListElement, seeded: StudioItem[] | undefined, byParent: ChildrenByParent,
  selected: string | null, observedOnly: boolean) {
  const prefix = scope + "\0" + item.id;
  const caption = name + " (" + type.toLowerCase() + ")";
  const toggle = button("", () => setExpanded(branch.hidden), "tree-disclosure");
  toggle.setAttribute("aria-describedby", description.id);
  branch.id = description.id + "-children";
  toggle.setAttribute("aria-controls", branch.id);
  treeGlyph(toggle, "M6 4l4 4-4 4", "tree-chevron");
  row.prepend(toggle);
  let loaded = Boolean(seeded?.length);
  let busy = false;
  const appendChildren = async () => {
    if (busy) return;
    busy = true;
    branch.setAttribute("aria-busy", "true");
    const pending = element("li", "Loading…", "tree-message");
    branch.append(pending);
    try {
      const result = await loadMapScope(item, () => branch.isConnected, true);
      if (!result) return;
      loaded = true;
      for (const child of [...(result.groups ?? []), ...result.items]) known.set(child.id, child);
      appendTreeItems(actions, scope, item.id, branch, treeByParent(result), selected, observedOnly);
      if (!result.items.length) {
        branch.append(element("li", "No indexed children", "tree-message"));
      }
    } catch {
      pending.replaceChildren("Partial scope. ", button("Retry loading children", () => {
        pending.remove();
        return appendChildren();
      }));
      return;
    } finally {
      busy = false;
      branch.removeAttribute("aria-busy");
      if (pending.textContent === "Loading…") pending.remove();
    }
  };

  function setExpanded(expanded: boolean) {
    branch.hidden = !expanded;
    treeExpansion.set(prefix, expanded);
    toggle.setAttribute("aria-expanded", String(expanded));
    toggle.setAttribute("aria-label", (expanded ? "Collapse " : "Expand ") + caption);
    if (expanded && !loaded) return appendChildren();
  }

  row.addEventListener("keydown", (event) => {
    if (event.key === "ArrowRight") {
      event.preventDefault();
      if (branch.hidden) setExpanded(true);
      else branch.querySelector<HTMLButtonElement>("button:not([disabled])")?.focus();
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      if (!branch.hidden) setExpanded(false);
      else row.closest("ul")?.parentElement?.querySelector<HTMLButtonElement>(":scope > .tree-row button")?.focus();
    }
  });

  if (seeded) for (const child of seeded) {
    branch.append(treeItem(actions, scope, child, byParent, selected, observedOnly));
  }
  const expanded = treeExpansion.get(prefix) ?? loaded;
  branch.hidden = !expanded;
  toggle.setAttribute("aria-expanded", String(expanded));
  toggle.setAttribute("aria-label", (expanded ? "Collapse " : "Expand ") + caption);
  if (expanded && !loaded) queueMicrotask(() => {
    if (branch.isConnected) setExpanded(true);
  });
}

function treeItem(
  actions: Pick<CardActions, "open" | "select">, scope: string, item: StudioItem,
  byParent: ChildrenByParent, selected: string | null, observedOnly: boolean,
) {
  const li = element("li", "", "tree-item");
  li.dataset.treeItem = item.id;
  const row = element("div", "", "tree-row");
  const filename = ["module", "file", "directory"].includes(item.kind) && item.path?.split("/").at(-1);
  const name = filename || item.display_name || item.name;
  const [baseType, outline] = treeTypes[item.kind] ?? ["Symbol", "M4 4h8v8H4z"];
  const type = item.kind === "directory" || item.kind === "component" && observedOnly
    ? "Package group" : baseType;
  const hint = element("span", type + (item.path ? " · Source " + item.path : ""), "tree-kind-text");
  hint.id = "structure-type-" + ++treeDescription;
  const action = button("", () => pickTreeNode(item, actions.select), "tree-select");
  action.title = item.path ?? item.name;
  action.setAttribute("aria-describedby", hint.id);
  action.dataset.treeNode = item.id;
  action.setAttribute("aria-pressed", String(selected === item.id));
  if (item.id === scope) action.setAttribute("aria-current", "location");
  action.addEventListener("dblclick", () => actions.open(item).catch(showError));
  treeGlyph(action, outline, "tree-type-glyph type-" + item.kind);
  const nameNode = element("span", "", "tree-node-name");
  breakPath(nameNode, name);
  action.append(nameNode);
  row.append(action, hint);
  li.append(row);
  const seeded = byParent.get(item.id);
  if (seeded?.length || (item.has_children ?? canOpenScope(item))) {
    const branch = element("ul", "", "tree-children");
    li.append(branch);
    treeBranch(actions, scope, item, name, type, hint, row, branch, seeded, byParent, selected, observedOnly);
  } else {
    row.prepend(element("span", "", "tree-leaf-dot"));
    row.addEventListener("keydown", (event) => {
      if (event.key === "ArrowLeft") {
        event.preventDefault();
        li.parentElement?.parentElement?.querySelector<HTMLButtonElement>(":scope > .tree-row button")?.focus();
      }
    });
  }
  return li;
}

function treeByParent(response: TreeItems) {
  const byParent: ChildrenByParent = new Map();
  for (const item of [...(response.groups ?? []), ...response.items]) {
    const items = byParent.get(item.parent);
    if (items) items.push(item);
    else byParent.set(item.parent, [item]);
  }
  for (const children of byParent.values()) children.sort((a, b) => (a.layer_rank ?? Infinity) - (b.layer_rank ?? Infinity));
  return byParent;
}

function appendTreeItems(
  actions: Pick<CardActions, "open" | "select">, scope: string, parent: string,
  list: HTMLUListElement, byParent: ChildrenByParent, selected: string | null, observedOnly: boolean,
) {
  for (const item of byParent.get(parent) ?? []) {
    const existing = [...list.children].find((child) => child.getAttribute("data-tree-item") === item.id);
    const branch = existing?.querySelector<HTMLUListElement>(":scope > .tree-children");
    if (branch) appendTreeItems(actions, scope, item.id, branch, byParent, selected, observedOnly);
    else if (!existing) list.append(treeItem(actions, scope, item, byParent, selected, observedOnly));
  }
}

export function paintStructure(
  response: TreeItems & { parent: string }, actions: Pick<CardActions, "open" | "select">,
  scope: StudioItem[] = state.ancestors, selected: string | null = state.selected,
) {
  const list = element("ul", "", "tree-root");
  const ancestors = new Set(scope.map((item) => item.id));
  const trail = new Map(scope.slice(1).map((item) => [item.id, item]));
  const observedOnly = response.coverage?.observed_only === true;
  for (const item of known.values()) {
    if (!item.stub && item.parent && ancestors.has(item.parent) && item.parent !== response.parent && !trail.has(item.id)) {
      trail.set(item.id, item);
    }
  }
  for (const item of [...response.items, ...(response.groups ?? [])]) {
    if (["part", "layer", "component", "directory", "file_group", "module"].includes(item.kind)) {
      trail.set(item.id, item);
    }
  }
  list.append(treeItem(actions, response.parent, { ...system, open_target: "map" },
    treeByParent({ items: [...trail.values()] }), selected, observedOnly));
  get("structure-tree").replaceChildren(list);
}
