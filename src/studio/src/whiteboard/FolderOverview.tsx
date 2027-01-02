import { useEffect, useMemo, useRef, useState } from "react";
import type { StudioItem } from "../model/studio-model.js";
import type { WhiteboardProps } from "../workspace/contracts.js";
import { canOpenScope } from "../workspace/workspace-state.js";
import { fileLabel, folderPath, itemName, languageName } from "./card-details.js";
import { Measure } from "./nodes.js";
import { incompleteInventory, matchesItem } from "./StructureInventory.js";
import "./folders.css";

interface Folder {
  key: string;
  name: string;
  path: string;
  children: Map<string, Folder>;
  items: StudioItem[];
  count: number;
}

type SortKey = "count" | "name" | "measure";
type MeasureKey = "lines" | "imports";

const ZOOM_STEPS = [0.75, 0.9, 1, 1.15, 1.3];

function folder(key: string, name: string, path: string): Folder {
  return { key, name, path, children: new Map(), items: [], count: 0 };
}

// These are display groups. Selection and navigation always use the published item.
function groupPaths(items: StudioItem[], owner?: string | null) {
  const parts = new Map<string, Folder>();
  for (const item of items) {
    const key = JSON.stringify([item.part, item.language]);
    let group = parts.get(key);
    if (!group) {
      const language = item.language ? languageName(item.language) : "Language unknown";
      group = folder(key, item.part ? `${language} · ${item.part}` : language, "");
      parts.set(key, group);
    }
    const partKey = key;
    group.count++;
    const path = folderPath(item);
    if (path && path !== "." && path !== owner) {
      const relative = owner && path.startsWith(`${owner}/`) ? path.slice(owner.length + 1) : path;
      for (const name of relative.split("/")) {
        let next: Folder | undefined = group.children.get(name);
        if (!next) {
          const childPath = group.path ? `${group.path}/${name}` : name;
          next = folder(`${partKey}:${childPath}`, name, childPath);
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

function metricValue(item: StudioItem, measure: MeasureKey) {
  return measure === "lines" ? item.physical_lines : item.import_targets;
}

export interface FolderViewState {
  query: string;
  measure: MeasureKey;
  sortBy: SortKey;
  languageFilter: string;
  zoomIndex: number;
  overrides: Map<string, boolean>;
}

export function FolderOverview({ response, selectedId, onOpen, onSelect, savedState, onStateChange }:
  Pick<WhiteboardProps, "response" | "selectedId" | "onOpen" | "onSelect"> & {
    savedState?: FolderViewState;
    onStateChange?(state: FolderViewState): void;
  }) {
  const [query, setQuery] = useState(savedState?.query ?? "");
  const [measure, setMeasure] = useState<MeasureKey>(savedState?.measure ?? "lines");
  const [sortBy, setSortBy] = useState<SortKey>(savedState?.sortBy ?? "count");
  const [languageFilter, setLanguageFilter] = useState(savedState?.languageFilter ?? "all");
  const [zoomIndex, setZoomIndex] = useState(savedState?.zoomIndex ?? 2);
  // Keep explicit user toggles so selecting a file or sorting never resets collapsed/expanded state.
  const [overrides, setOverrides] = useState<Map<string, boolean>>(() => new Map(savedState?.overrides));
  const onStateChangeRef = useRef(onStateChange);
  onStateChangeRef.current = onStateChange;
  useEffect(() => {
    onStateChangeRef.current?.({ query, measure, sortBy, languageFilter, zoomIndex, overrides });
  }, [query, measure, sortBy, languageFilter, zoomIndex, overrides]);
  const filter = query.trim().toLowerCase();
  const languages = useMemo(() => {
    const seen = new Set<string>();
    for (const item of response.items) {
      if (item.language) seen.add(item.language);
    }
    return [...seen].sort((a, b) => a.localeCompare(b));
  }, [response.items]);
  const matches = useMemo(() => response.items.filter(item =>
    (languageFilter === "all" || item.language === languageFilter) && matchesItem(item, filter),
  ), [response.items, languageFilter, filter]);
  const owner = response.scope_chain.find(item => item.id === response.parent);
  const parts = useMemo(() => groupPaths(matches, owner?.path), [matches, owner?.path]);
  const zoom = ZOOM_STEPS[zoomIndex];

  function isOpen(key: string, depth: number) {
    if (filter) return true;
    const explicit = overrides.get(key);
    return explicit !== undefined ? explicit : depth < 2;
  }

  function toggleFolder(key: string, open: boolean) {
    if (filter) return;
    setOverrides(prev => {
      if (prev.get(key) === open) return prev;
      const next = new Map(prev);
      next.set(key, open);
      return next;
    });
  }

  function setAllFolders(open: boolean) {
    if (filter) return;
    const next = new Map<string, boolean>();
    const visit = (group: Folder) => {
      for (const child of group.children.values()) {
        next.set(child.key, open);
        visit(child);
      }
    };
    for (const part of parts.values()) visit(part);
    setOverrides(next);
  }

  const hasFolders = useMemo(() => [...parts.values()].some(part => part.children.size > 0), [parts]);

  function sortFolders(list: Folder[]) {
    return list.sort((a, b) => sortBy === "name"
      ? a.name.localeCompare(b.name)
      : (b.count - a.count) || a.name.localeCompare(b.name));
  }

  function sortItems(list: StudioItem[]) {
    if (sortBy === "name") {
      return [...list].sort((a, b) => fileLabel(a).localeCompare(fileLabel(b)));
    }
    if (sortBy === "measure") {
      return [...list].sort((a, b) =>
        ((metricValue(b, measure)?.count ?? -1) - (metricValue(a, measure)?.count ?? -1)) ||
        fileLabel(a).localeCompare(fileLabel(b)));
    }
    return list;
  }

  function tile(item: StudioItem) {
    const file = item.kind === "module";
    const opens = canOpenScope(item) && (!file || item.has_children);
    const metric = metricValue(item, measure);
    const label = fileLabel(item);
    const selected = selectedId === item.id;
    return <div key={item.id} className="ak-folder-entry" data-selected={selected || undefined}>
      <button type="button" className="ak-folder-tile" data-id={item.id} title={item.path ?? itemName(item)}
        aria-pressed={selected} onClick={() => file ? onSelect(item) : onOpen(item)}>
        <strong>{label}</strong>
        <span className="ak-folder-tile-meta">
          {selected && <b className="ak-folder-selected">Selected</b>}
          {file ? metric ? <Measure value={metric} unit={measure === "lines" ? "line" : "import target"} />
            : <span>Unknown</span> : <span>{item.module_count == null ? "Open" : `${item.module_count} modules`} ↗</span>}
        </span>
      </button>
      {file && opens && <button type="button" className="ak-folder-open" aria-label={`Open members of ${label}`}
        title="Open members" onClick={() => onOpen(item)}>↗</button>}
    </div>;
  }

  function contents(group: Folder, depth: number) {
    const children = sortFolders(Array.from(group.children.values()));
    const items = sortItems(group.items);
    return <>
      {!!children.length && <div className="ak-folder-grid">
        {children.map(child =>
          <details className="ak-folder" data-path={child.path} key={child.key}
            open={isOpen(child.key, depth)}
            onToggle={event => toggleFolder(child.key, event.currentTarget.open)}>
            <summary title={child.path}><strong>{child.name}</strong> <span>{child.children.size > 0 ? `${child.items.length} direct · ${child.count} including children` : child.count}</span></summary>
            {contents(child, depth + 1)}
          </details>)}
      </div>}
      {!!items.length && <div className="ak-folder-files">{items.map(tile)}</div>}
    </>;
  }

  return <section className="ak-folders" aria-label="Folder overview">
    <header>
      <input type="search" aria-label="Filter folders and files" placeholder="Filter folders and files"
        value={query} onChange={event => setQuery(event.currentTarget.value)} />
      <span role="status">{matches.length} of {response.items.length} entries</span>
      {incompleteInventory(response) ? <strong>Incomplete scope</strong> :
        (response.coverage?.complete !== true || response.coverage.truncated !== false) && <strong>Coverage unknown</strong>}
      <div className="ak-folder-controls">
        {languages.length > 1 && <label>Language <select aria-label="Filter by language" value={languageFilter}
          onChange={event => setLanguageFilter(event.currentTarget.value)}>
          <option value="all">All</option>
          {languages.map(lang => <option key={lang} value={lang}>{languageName(lang)}</option>)}
        </select></label>}
        <label>Sort <select aria-label="Sort folders and files" value={sortBy}
          onChange={event => setSortBy(event.currentTarget.value as SortKey)}>
          <option value="count">Count</option>
          <option value="name">Name</option>
          <option value="measure">Measure</option>
        </select></label>
        <label>Measure <select aria-label="File measure" value={measure}
          onChange={event => setMeasure(event.currentTarget.value as MeasureKey)}>
          <option value="lines">Lines</option>
          <option value="imports">Import targets</option>
        </select></label>
        {hasFolders && !filter && <div className="ak-folder-expand" role="group" aria-label="Folder expansion">
          <button type="button" aria-label="Expand all folders" onClick={() => setAllFolders(true)}>Expand all</button>
          <button type="button" aria-label="Collapse all folders" onClick={() => setAllFolders(false)}>Collapse all</button>
        </div>}
        <div className="ak-folder-zoom" role="group" aria-label="Folder zoom">
          <button type="button" aria-label="Zoom out folders" disabled={zoomIndex === 0}
            onClick={() => setZoomIndex(index => Math.max(0, index - 1))}>−</button>
          <button type="button" aria-label="Reset folder zoom" onClick={() => setZoomIndex(2)}>
            {Math.round(zoom * 100)}%
          </button>
          <button type="button" aria-label="Zoom in folders" disabled={zoomIndex === ZOOM_STEPS.length - 1}
            onClick={() => setZoomIndex(index => Math.min(ZOOM_STEPS.length - 1, index + 1))}>+</button>
        </div>
      </div>
    </header>
    <div className="ak-folder-canvas" style={{ fontSize: `${Math.round(zoom * 100)}%` }}>
      {!matches.length && <p role="status">No folders or files match the current filter.</p>}
      {Array.from(parts.entries()).sort((a, b) => b[1].count - a[1].count || a[1].name.localeCompare(b[1].name)).map(([key, part]) =>
        <section className="ak-folder-part" key={key}>
          <h3>{part.name} · {part.count}</h3>
          {contents(part, 0)}
        </section>)}
    </div>
  </section>;
}
