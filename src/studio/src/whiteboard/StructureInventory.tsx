import { useEffect, useState } from "react";
import { loadMapScope } from "../workspace/map-scope.js";
import type { MapResponse, StudioItem } from "../model/studio-model.js";
import type { WhiteboardProps } from "../workspace/contracts.js";
import { canOpenScope } from "../workspace/workspace-state.js";
import { itemName, moduleLabels } from "./card-details.js";
import "./structure.css";
import { LanguageMarks } from "./LanguageMarks.js";

type Props = Pick<WhiteboardProps, "response" | "selectedId" | "onOpen" | "onSelect">;

export function isInventory(response: MapResponse) {
  const owner = response.scope_chain.at(-1);
  return response.groups.length === 0 && response.parent !== "system" &&
    (response.items.length > 0 || owner?.kind === "directory" || owner?.kind === "file_group" || owner?.kind === "module") &&
    (owner?.kind === "module" || response.items.every(item => item.kind === "module" || item.kind === "directory" || item.kind === "file_group"));
}

function ItemIcon({ folder }: { folder: boolean }) {
  return <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.4" aria-hidden="true">
    {folder ? <path d="M2.5 5a1 1 0 0 1 1-1H8l2 2h6.5a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1h-13a1 1 0 0 1-1-1Z" />
      : <><path d="M5 2.5h6l4 4v11H5Z M11 2.5v4h4"/><path d="M7.5 10h5m-5 3h4"/></>}
  </svg>;
}

// A recorded Python initializer identifies a regular package. Other directories keep their published kind.
function regularPackage(modules: readonly StudioItem[]) {
  const marker = modules.find(item => item.kind === "module" && item.language === "python" &&
    item.path?.endsWith("/__init__.py"));
  if (!marker?.path) return null;
  const folder = marker.path.slice(0, -"/__init__.py".length);
  return modules.every(item => item.path?.slice(0, item.path.lastIndexOf("/")) === folder) ? marker : null;
}

export function StructureInventory({ response, selectedId, onOpen, onSelect }: Props) {
  const owner = response.scope_chain.at(-1);
  const [hierarchy, setHierarchy] = useState<MapResponse | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let active = true;
    setHierarchy(null);
    setFailed(false);
    if (owner?.kind === "component" && response.items.some(item => item.kind === "directory")) {
      void loadMapScope(owner, () => active, false, "modules").then(page => {
        if (!active || !page) return;
        if (page.snapshot === response.snapshot) setHierarchy(page);
        else setFailed(true);
      }).catch(() => { if (active) setFailed(true); });
    }
    return () => { active = false; };
  }, [owner, response]);
  const groups = hierarchy?.snapshot === response.snapshot && hierarchy.parent === response.parent ? hierarchy : null;
  const labels = moduleLabels(groups?.items ?? response.items);
  const sections = [
    { title: "Components", items: response.items.filter(item => item.kind === "component") },
    { title: "Parts", items: response.items.filter(item => item.kind === "part") },
    { title: "Directories", items: response.items.filter(item => item.kind === "directory") },
    { title: "Inventory ranges", items: response.items.filter(item => item.kind === "file_group") },
    { title: "Modules", items: response.items.filter(item => item.kind === "module") },
  ];
  const containers = new Set(sections.flatMap(section => section.items.map(item => item.id)));
  for (const item of response.items) {
    if (containers.has(item.id)) continue;
    const title = item.class_kind ?? item.kind;
    const section = sections.find(existing => existing.title === title);
    if (section) section.items.push(item);
    else sections.push({ title, items: [item] });
  }
  function row(item: StudioItem) {
    const name = labels.get(item.id) ?? itemName(item);
    const folder = item.kind === "directory" || item.kind === "file_group";
    const canOpen = canOpenScope(item) && (item.has_children !== false || !!item.source || !!item.declaration_evidence?.length);
    const relativePath = item.path && owner?.path && item.path.startsWith(owner.path + "/")
      ? item.path.slice(owner.path.length + 1) : item.path;
    return <li key={item.id} data-id={item.id} className={selectedId === item.id ? "is-selected" : undefined}>
      <button type="button" className="ak-inventory-item" aria-pressed={selectedId === item.id}
        title={itemName(item)} onClick={() => onSelect(item)}>
        <ItemIcon folder={folder} /><span className="ak-inventory-name">{name}</span><LanguageMarks item={item} />
        {item.declaration_evidence?.[0] ? <small>{item.declaration_evidence[0].path}:{item.declaration_evidence[0].line}</small>
          : item.responsibilities?.length ? <small>{item.responsibilities[0]}</small>
          : relativePath && relativePath !== name && <small>{relativePath}</small>}
      </button>
      {canOpen && <button type="button" className="ak-inventory-open"
        aria-label={item.kind === "directory" ? `Open directory ${name}` : `Open ${name}`}
        onClick={() => onOpen(item)}>Open <span aria-hidden="true">›</span></button>}
    </li>;
  }
  function folderGroup(item: StudioItem) {
    const direct = groups?.items.filter(child => child.parent === item.id && child.kind === "module") ?? [];
    const nested = groups?.groups.filter(child => child.parent === item.id && child.kind === "directory") ?? [];
    const marker = regularPackage(direct);
    const marked = marker?.path === item.path + "/__init__.py";
    return <section className="ak-package-boundary" data-id={item.id} key={item.id}
      aria-label={marked ? `Python package ${marker?.name}` : `Directory ${item.name}`}>
      <details>
        <summary><strong>{marked ? marker?.name : itemName(item)}</strong>
          <span>{marked ? "Python package" : "Directory"}{item.module_count != null &&
            ` · ${item.module_count} ${item.module_count === 1 ? "module" : "modules"}`}</span></summary>
        <button type="button" className="ak-inventory-open" aria-label={`Open directory ${itemName(item)}`}
          onClick={() => onOpen(item)}>Explore directory</button>
        {!!nested.length && <ul>{nested.map(row)}</ul>}
        {!!direct.length && <ul>{direct.map(row)}</ul>}
        {groups && !direct.length && !nested.length && <small>No members published in this view.</small>}
      </details>
    </section>;
  }
  function rangeRow(item: StudioItem, index: number) {
    return <li key={item.id} data-id={item.id}><button className="ak-inventory-item ak-range-row" type="button"
      title={itemName(item)} aria-pressed={selectedId === item.id}
      onClick={event => event.shiftKey ? onSelect(item) : onOpen(item)}
      onKeyDown={event => { if (event.key === " ") { event.preventDefault(); onSelect(item); } }}>
      <strong>Page {index + 1}</strong><span>{itemName(item)}</span>
      {item.module_count != null && <small>{item.module_count} modules</small>}
    </button></li>;
  }
  const modules = response.items.filter(item => item.kind === "module");
  const marker = regularPackage(modules);
  return <section className="ak-inventory" aria-label="Scope contents">
    {owner?.path && <header><h2>{owner.path}</h2></header>}
    {failed && <small>Directory groups unavailable for this snapshot.</small>}
    {!response.items.length && <p>No items published in this scope. {owner &&
      <button type="button" onClick={() => onSelect(owner)}>Inspect {itemName(owner)}</button>}</p>}
    {sections.map(({ title, items }) => items.length > 0 && <section key={title} aria-label={title}>
        <h3>{title} <span>{items.length.toLocaleString()}</span></h3>
        {title === "Inventory ranges" ? <ul>{items.map(rangeRow)}</ul> : title === "Directories" && groups ? items.map(folderGroup) :
          title === "Modules" && marker ? <section className="ak-package-boundary" aria-label={`Python package ${marker.name}`}>
            <header><strong>{marker.name}</strong><span>Python package · {items.length} direct modules</span></header>
            <ul>{items.map(row)}</ul>
          </section> : <ul>{items.map(row)}</ul>}
      </section>)}
  </section>;
}
