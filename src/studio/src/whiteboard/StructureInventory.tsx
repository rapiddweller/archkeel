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

export function StructureInventory({ response, selectedId, onOpen, onSelect }: Props) {
  const owner = response.scope_chain.at(-1);
  const labels = moduleLabels(response.items);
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
    const canOpen = canOpenScope(item) && item.has_children !== false;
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
  return <section className="ak-inventory" aria-label="Scope contents">
    {owner?.path && <header><h2>{owner.path}</h2></header>}
    {!response.items.length && <p>No items published in this scope. {owner &&
      <button type="button" onClick={() => onSelect(owner)}>Inspect {itemName(owner)}</button>}</p>}
    {sections.map(({ title, items }) => items.length > 0 && <section key={title} aria-label={title}>
        <h3>{title} <span>{items.length.toLocaleString()}</span></h3>
        <ul>{items.map(row)}</ul>
      </section>)}
  </section>;
}
