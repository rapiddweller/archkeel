import { useMemo, useState } from "react";
import type { StudioItem } from "../model/studio-model.js";
import type { WhiteboardProps } from "../workspace/contracts.js";
import { canOpenScope } from "../workspace/workspace-state.js";
import { fileLabel, folderPath, itemName, languageName } from "./card-details.js";
import { Measure } from "./nodes.js";
import { incompleteInventory, matchesItem } from "./StructureInventory.js";
import "./folders.css";

interface Folder {
  name: string;
  path: string;
  children: Map<string, Folder>;
  items: StudioItem[];
  count: number;
}

function folder(name: string, path: string): Folder {
  return { name, path, children: new Map(), items: [], count: 0 };
}

// These are display groups. Selection and navigation always use the published item.
function groupPaths(items: StudioItem[], owner?: string | null) {
  const parts = new Map<string, Folder>();
  for (const item of items) {
    const key = JSON.stringify([item.part, item.language]);
    let group = parts.get(key);
    if (!group) {
      const language = item.language ? languageName(item.language) : "Language unknown";
      group = folder(item.part ? language + " · " + item.part : language, "");
      parts.set(key, group);
    }
    group.count++;
    const path = folderPath(item);
    if (path && path !== "." && path !== owner) {
      const relative = owner && path.startsWith(owner + "/") ? path.slice(owner.length + 1) : path;
      for (const name of relative.split("/")) {
        let next: Folder | undefined = group.children.get(name);
        if (!next) {
          next = folder(name, group.path ? group.path + "/" + name : name);
          group.children.set(name, next);
        }
        next.count++;
        group = next;
      }
    }
    group.items.push(item);
  }
  return parts;
}

export function FolderOverview({ response, selectedId, onOpen, onSelect }:
  Pick<WhiteboardProps, "response" | "selectedId" | "onOpen" | "onSelect">) {
  const [query, setQuery] = useState("");
  const [measure, setMeasure] = useState("lines");
  const filter = query.trim().toLowerCase();
  const matches = useMemo(() => response.items.filter(item => matchesItem(item, filter)), [response.items, filter]);
  const owner = response.scope_chain.find(item => item.id === response.parent);
  const parts = useMemo(() => groupPaths(matches, owner?.path), [matches, owner?.path]);
  function tile(item: StudioItem) {
    const file = item.kind === "module";
    const opens = canOpenScope(item) && (!file || item.has_children);
    const metric = measure === "lines" ? item.physical_lines : item.import_targets;
    const label = fileLabel(item);
    return <div key={item.id} className="ak-folder-entry">
      <button type="button" className="ak-folder-tile" data-id={item.id} title={item.path ?? itemName(item)}
        aria-pressed={selectedId === item.id} onClick={() => file ? onSelect(item) : onOpen(item)}>
        <strong>{label}</strong>
        {file ? metric ? <Measure value={metric} unit={measure === "lines" ? "line" : "import target"} />
          : <span>Unknown</span> : <span>{item.module_count == null ? "Open" : item.module_count + " modules"} ↗</span>}
      </button>
      {file && opens && <button type="button" aria-label={"Open members of " + label}
        title="Open members" onClick={() => onOpen(item)}>↗</button>}
    </div>;
  }
  function contents(group: Folder, depth: number) {
    return <>
      {!!group.children.size && <div className="ak-folder-grid">
        {Array.from(group.children.values()).sort((a, b) => b.count - a.count || a.name.localeCompare(b.name)).map(child =>
          <details className="ak-folder" data-path={child.path} key={child.path} open={!!filter || depth < 2}>
            <summary title={child.path}><strong>{child.name}</strong> <span>{child.count}</span></summary>
            {contents(child, depth + 1)}
          </details>)}
      </div>}
      {!!group.items.length && <div className="ak-folder-files">{group.items.map(tile)}</div>}
    </>;
  }
  return <section className="ak-folders" aria-label="Folder overview">
    <header>
      <input type="search" aria-label="Filter folders and files" placeholder="Filter folders and files"
        value={query} onChange={event => setQuery(event.currentTarget.value)} />
      <span role="status">{matches.length} of {response.items.length} entries</span>
      {incompleteInventory(response) ? <strong>Incomplete scope</strong> :
        response.coverage?.complete !== true && <strong>Coverage unknown</strong>}
      <label>File measure <select value={measure} onChange={event => setMeasure(event.currentTarget.value)}>
        <option value="lines">Lines</option><option value="imports">Import targets</option>
      </select></label>
    </header>
    {!matches.length && <p>No matching files or folders in this scope.</p>}
    {Array.from(parts, ([key, group]) => <section key={key} className="ak-folder-part">
      <h3>{group.name} · {group.count}</h3>
      {contents(group, 0)}
    </section>)}
  </section>;
}
