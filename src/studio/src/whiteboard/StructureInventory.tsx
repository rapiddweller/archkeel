import { useEffect, useRef, useState } from "react";
import type { StudioItem } from "../model/studio-model.js";
import type { WhiteboardProps } from "../workspace/contracts.js";
import { canOpenScope } from "../workspace/workspace-state.js";
import { classifierLabel, fileLabel, folderPath, itemName } from "./card-details.js";
import { ItemCard, NodeActions } from "./nodes.js";
import "./structure.css";
import { LanguageMarks, languageName, publishedLanguages } from "./LanguageMarks.js";

type Props = Pick<WhiteboardProps, "response" | "selectedId" | "onOpen" | "onSelect" | "onSelectBundle">;

function matchesItem(item: StudioItem, filter: string) {
  return !filter || [item.name, item.display_name, item.path].some(value => value?.toLowerCase().includes(filter)) ||
    publishedLanguages(item).some(value => value.toLowerCase() === filter);
}

function ItemIcon({ folder }: { folder: boolean }) {
  return <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.4" aria-hidden="true">
    {folder ? <path d="M2.5 5a1 1 0 0 1 1-1H8l2 2h6.5a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1h-13a1 1 0 0 1-1-1Z" />
      : <><path d="M5 2.5h6l4 4v11H5Z M11 2.5v4h4"/><path d="M7.5 10h5m-5 3h4"/></>}
  </svg>;
}

const headings = new Map([
  ["component", "Components"], ["part", "Parts"], ["directory", "Directories"],
  ["file_group", "Inventory ranges"], ["module", "Modules"], ["class", "Classes"],
  ["struct", "Structs"], ["interface", "Interfaces"], ["protocol", "Protocols"], ["trait", "Traits"],
  ["type alias", "Type aliases"], ["enum", "Enums"], ["function", "Functions"],
  ["static constant", "Static constants"], ["binding", "Bindings"], ["constant", "Constants"], ["method", "Methods"], ["variable", "Variables"],
]);

export function StructureInventory({ response, selectedId, onOpen, onSelect, cards, observed, onSelectBundle }:
  Props & { cards: boolean; observed: boolean }) {
  const owner = response.scope_chain.at(-1);
  const [query, setQuery] = useState("");
  const filter = query.trim().toLowerCase();
  const groups = new Map(response.groups.map(group => [group.id, group]));
  const children = new Map<string, StudioItem[]>();
  const [selectedKind, setKind] = useState<string | null>(null);
  const kinds = new Map<string, number>();
  const matches = response.items.filter(item => {
    const kind = classifierLabel(item);
    if (cards && item.module) kinds.set(kind, (kinds.get(kind) ?? 0) + 1);
    return (!selectedKind || kind === selectedKind) && (matchesItem(item, filter) || kind.toLowerCase().includes(filter));
  });
  for (const item of [...response.groups, ...matches]) {
    const parent = item.layer_group ?? item.parent;
    const key = parent && groups.has(parent) ? parent : response.parent;
    const list = children.get(key) ?? [];
    list.push(item);
    children.set(key, list);
  }
  function openCard(item: StudioItem) {
    if (item.module) onSelect(item);
    else onOpen(item);
  }
  function row(item: StudioItem, index: number) {
    const name = fileLabel(item);
    const folder = item.kind === "directory" || item.kind === "file_group";
    const opens = canOpenScope(item) && (!item.module || !!item.has_children);
    const site = item.declaration_evidence?.[0];
    const base = (item.parent && groups.get(item.parent)?.path) || owner?.path;
    const path = item.path && base && item.path.startsWith(base + "/")
      ? item.path.slice(base.length + 1) : item.path;
    if (item.kind === "file_group") return <li key={item.id} data-id={item.id}>
      <button className="ak-inventory-item ak-range-row" type="button" title={name}
        onKeyDown={event => { if (event.key === " ") { event.preventDefault(); onSelect(item); } }}
        aria-pressed={selectedId === item.id} onClick={event => event.shiftKey ? onSelect(item) : onOpen(item)}>
        <strong>Page {index + 1}</strong><span>{name}</span>
        {item.module_count != null && <small>{item.module_count} modules</small>}
      </button></li>;
    return <li key={item.id} data-id={item.id} className={selectedId === item.id ? "is-selected" : undefined}>
      <button type="button" className="ak-inventory-item" aria-pressed={selectedId === item.id}
        title={itemName(item)} onClick={() => onSelect(item)}>
        <ItemIcon folder={folder} /><span className="ak-inventory-name">{name}</span><LanguageMarks item={item} />
        {site ? <small>{site.path}:{site.line}</small>
          : item.responsibilities?.length ? <small>{item.responsibilities[0]}</small>
          : path && path !== name && <small>{path}</small>}
      </button>
      {opens && <button type="button" className="ak-inventory-open"
        aria-label={item.kind === "directory" ? `Open directory ${name}` : `Open ${name}`}
        onClick={() => onOpen(item)}>{item.module ? "Members" : "Open"} <span aria-hidden="true">›</span></button>}
    </li>;
  }
  function branch(id: string): React.ReactNode {
    const items = children.get(id) ?? [];
    const nested = items.filter(item => groups.has(item.id)).sort((a,b) =>
      (b.layer_rank ?? -1) - (a.layer_rank ?? -1) || itemName(a).localeCompare(itemName(b)));
    const sections = new Map<string, StudioItem[]>();
    for (const item of items) {
      if (groups.has(item.id)) continue;
      const kind = classifierLabel(item);
      const section = sections.get(kind) ?? [];
      section.push(item);
      sections.set(kind, section);
    }
    const subgroups = nested.map(group => {
      const contents = branch(group.id);
      if (!contents) return null;
      const name = itemName(group);
      const marker = children.get(group.id)?.find(item => item.kind === "module" && item.language === "python" &&
        item.path === group.path + "/__init__.py");
      const kind = marker ? "Python package" : group.kind === "layer" ? "Layer" : "Directory";
      return <section className="ak-package-boundary" data-id={group.id} key={group.id}
        aria-label={`${kind} ${marker?.name ?? name}`}>
        <button className="ak-group-heading" type="button" aria-label={`Open ${group.kind} ${name}`} onClick={() => onOpen(group)}>
          {group.kind === "layer" ? <span>Layer</span> : <ItemIcon folder />}
          <strong>{name}</strong>{group.kind !== "layer" && <span>{kind}</span>}<span aria-hidden="true">›</span>
        </button>
        {contents}
      </section>;
    });
    if (!sections.size && !subgroups.some(Boolean)) return null;
    return <>
      {subgroups}
      {Array.from(sections, ([kind, entries]) => {
        const title = headings.get(kind) ?? kind;
        if (entries[0]?.module) entries.sort((a, b) =>
          (a.declaration_evidence?.[0]?.line ?? Infinity) - (b.declaration_evidence?.[0]?.line ?? Infinity) ||
          itemName(a).localeCompare(itemName(b)));
        const initializer = kind === "module" && entries.find(item => item.language === "python" && item.path?.endsWith("/__init__.py"));
        return <section key={kind} aria-label={title} className="ak-inventory-section">
          <h3>{title} <span>{entries.length.toLocaleString()}</span>
            {initializer && id === response.parent && <span>Python package · {initializer.name}</span>}</h3>
          {cards && kind !== "file_group" ? <ul className="ak-card-stack">{entries.map(item =>
            <li key={item.id} data-id={item.id}>
              <ItemCard item={item} selected={selectedId === item.id} observed={observed} outside={false} vertical={false}
                label={fileLabel(item)}
                onClick={event => event.shiftKey ? onSelect(item) : openCard(item)} />
              {item.module ? item.has_children && <button type="button" className="ak-member-source"
                onClick={() => onOpen(item)}>Members ›</button> :
                <button type="button" className="ak-inventory-item" aria-pressed={selectedId === item.id}
                  aria-label={`Inspect ${itemName(item)}`} onClick={() => onSelect(item)}>Inspect</button>}
            </li>)}</ul> : <ul>{entries.map(row)}</ul>}
        </section>;
      })}
    </>;
  }
  return <NodeActions.Provider value={{ onOpen: openCard, onSelect, onSelectBundle }}>
    <section className="ak-inventory" aria-label="Scope contents">
      {response.items.length > 10 && <header>
        {kinds.size > 1 && <nav aria-label="Symbol kinds">
          <button type="button" aria-pressed={!selectedKind} onClick={() => setKind(null)}>All</button>
          {Array.from(kinds, ([kind, count]) => <button key={kind} type="button"
            aria-pressed={kind === selectedKind} onClick={() => setKind(kind)}>
            {headings.get(kind) ?? kind} ({count})</button>)}
        </nav>}
        <input type="search" aria-label="Filter this scope" placeholder="Name, kind, path or language"
          value={query} onChange={event => setQuery(event.currentTarget.value)} />
        <span aria-live="polite">{matches.length} of {response.items.length}</span>
      </header>}
      {filter && !matches.length ? <p>No matches in this scope. <button onClick={() => { setKind(null); setQuery(""); }}>Clear filter</button></p>
        : branch(response.parent)}
    </section>
  </NodeActions.Provider>;
}

function fileGroups(items: readonly StudioItem[], filter: string, byPart = false) {
  const folders = new Map<string, StudioItem[]>();
  for (const item of items) {
    if (!matchesItem(item, filter)) continue;
    const folder = folderPath(item) ?? "Path unpublished";
    const key = !byPart ? folder : item.part ? `Part · ${item.part}` : `Folder · ${folder}`;
    const files = folders.get(key) ?? [];
    files.push(item);
    folders.set(key, files);
  }
  const groups = [...folders].sort(([a], [b]) => a.localeCompare(b));
  for (const [, files] of groups) files.sort((a, b) => fileLabel(a).localeCompare(fileLabel(b)));
  return groups;
}

export function DiscoveryOverview({ response, onFocus }: Pick<Props, "response"> & { onFocus(id: string): void }) {
  const [query, setQuery] = useState("");
  const filter = query.trim().toLowerCase();
  const groups = fileGroups(response.items, filter, true);
  const coverage = response.coverage;
  const incomplete = !response.scope_complete || response.scope_truncated || coverage?.truncated || !!coverage?.gaps?.length ||
    coverage?.complete === false || (response.total != null && response.items.length < response.total);
  return <section className="ak-inventory ak-discovery" aria-label="System overview">
    <header>
      <h2>Observed parts and languages</h2>
      {incomplete ? <strong>Incomplete scope</strong> :
        (coverage?.complete !== true || coverage.truncated !== false) && <strong>Coverage unknown</strong>}
      <input type="search" aria-label="Find file" placeholder="File, folder or language" value={query}
        onChange={event => setQuery(event.currentTarget.value)} />
    </header>
    {!!coverage?.gaps?.length && <section aria-label="Coverage gaps">
      <details className="ak-package-boundary">
        <summary className="ak-group-heading">Coverage gaps ({coverage.gaps.length})</summary>
        <ul>{coverage.gaps.map((gap, index) => <li key={index}>{gap}</li>)}</ul>
      </details>
    </section>}
    {!!coverage?.parts?.length && <section aria-label="Scan coverage" className="ak-scan-parts">
      {coverage.parts.map(({ part, language, files_indexed }, index) => <div key={index}>
        <strong>{part ?? "Part unpublished"}</strong>
        <span>{language ? languageName(language) : "Language unknown"}</span>
        <small>Indexed module paths: {files_indexed?.toLocaleString() ?? "unknown"}</small>
      </div>)}
    </section>}
    <section aria-label="Observed modules">
      <h3>Choose a file to see its diagram</h3>
      {!groups.length && <p role="status">No matching files in the loaded modules.</p>}
      {groups.map(([name, files]) => {
        const languages = new Set(files.flatMap(publishedLanguages).map(languageName));
        if (files.some(item => item.language_unknown || (!item.language && !item.languages?.length))) languages.add("Language unknown");
        return <details className="ak-package-boundary" key={name} open={!!filter || groups.length === 1}>
          <summary className="ak-group-heading"><strong>{name}</strong>
            {Array.from(languages).join(", ")}</summary>
          <ul>{files.map(item => <li key={item.id}>
            <button type="button" className="ak-inventory-item" onClick={() => onFocus(item.id)}>
              <ItemIcon folder={false} /><span className="ak-inventory-name">{item.path ?? itemName(item)}</span>
              <LanguageMarks item={item} />
            </button>
          </li>)}</ul>
        </details>;
      })}
    </section>
  </section>;
}

export function ModuleNavigator({ items, anchor, onFocus }: {
  items: readonly StudioItem[]; anchor: string; onFocus(id: string): void;
}) {
  const [query, setQuery] = useState("");
  const filter = query.trim().toLowerCase();
  const activeFile = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    activeFile.current?.scrollIntoView({ block: "nearest" });
  }, [anchor, filter]);
  const groups = fileGroups(items, filter);
  return <nav className="ak-file-nav" aria-label="Diagram files">
    <input type="search" aria-label="Find file" placeholder="File, folder or language" value={query}
      onChange={event => setQuery(event.currentTarget.value)} />
    {!groups.length && <span>No matching files</span>}
    <div>{groups.map(([folder, files]) => {
      const current = files.some(item => item.id === anchor);
      return <details key={folder} open={current || !!filter}>
        <summary title={folder}><strong>{folder}</strong> <span>{files.length}</span></summary>
        <div>{files.map(item => <button key={item.id} type="button" aria-pressed={item.id === anchor}
          ref={item.id === anchor ? activeFile : undefined} title={item.path ?? item.name} onClick={() => onFocus(item.id)}>
          <ItemIcon folder={item.kind === "directory"} />{fileLabel(item)}
        </button>)}</div>
      </details>;
    })}</div>
    {!!groups.length && <select aria-label="Focus file" value={anchor} onChange={event => onFocus(event.currentTarget.value)}>
      {!groups.some(([, files]) => files.some(item => item.id === anchor)) && <option value={anchor} disabled>Choose file</option>}
      {groups.map(([folder, files]) => <optgroup key={folder} label={folder}>
        {files.map(item => <option key={item.id} value={item.id}>{fileLabel(item)}</option>)}
      </optgroup>)}
    </select>}
  </nav>;
}
