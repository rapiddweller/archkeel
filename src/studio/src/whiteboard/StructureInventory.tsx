import { useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { ArtifactKind, RelationKind, StudioItem } from "../model/studio-model.js";
import type { NeighborFocus, WhiteboardProps } from "../workspace/contracts.js";
import { ViolationContext } from "../workspace/violation-context.js";
import { canOpenScope } from "../workspace/workspace-state.js";
import { classifierLabel, componentCountDetails, fileLabel, folderPath, itemName, languageName, scopeModuleSummary } from "./card-details.js";
import { EmptyStateNotice } from "./filter-controls.js";
import {
  defaultSortDirection, extractItemMetrics, formatMetricBadge, LIST_SORT_OPTIONS, sortInventoryItems,
  type ItemMetric, type ListSortField, type SortDirection,
} from "./list-sort.js";
import { ItemCard, NodeActions } from "./nodes.js";
import { diagnoseEmptyState, type BoundaryFilter, type EmptyStateAction } from "./scope-filters.js";
import "./structure.css";
import { LanguageMarks, publishedLanguages } from "./LanguageMarks.js";

type Props = Pick<WhiteboardProps, "response" | "selectedId" | "onOpen" | "onSelect" | "onSelectBundle">;

export interface StructureInventoryOptions {
  readonly cards: boolean;
  readonly observed: boolean;
  readonly artifact?: ArtifactKind;
  readonly activeKinds?: ReadonlySet<RelationKind>;
  readonly boundaryFilter?: BoundaryFilter;
  readonly directionFilter?: NeighborFocus;
  readonly hideTests?: boolean;
  readonly onSelectEdge?: WhiteboardProps["onSelectEdge"];
  readonly onResetFilters?: () => void;
  readonly onIncludeTests?: () => void;
  readonly onShowExternal?: () => void;
  readonly onLoadRemaining?: () => void;
}

export function matchesItem(item: StudioItem, filter: string) {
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

function MetricBadge({ metric }: { readonly metric: ItemMetric }) {
  const badge = formatMetricBadge(metric);
  return <span
    className="ak-metric-badge"
    data-metric-kind={badge.classification}
    data-availability={metric.availability}
    data-level={badge.level}
    title={badge.title}>
    {badge.text}
  </span>;
}

export function StructureInventory({
  response,
  selectedId,
  onOpen,
  onSelect,
  cards,
  observed,
  onSelectBundle,
  artifact,
  activeKinds,
  boundaryFilter,
  directionFilter,
  hideTests,
  onSelectEdge,
  onResetFilters,
  onIncludeTests,
  onShowExternal,
  onLoadRemaining,
}: Props & StructureInventoryOptions) {
  const owner = response.scope_chain.at(-1);
  const violations = useContext(ViolationContext);
  const [query, setQuery] = useState("");
  const [sortField, setSortField] = useState<ListSortField>("name");
  const [sortDir, setSortDir] = useState<SortDirection>("asc");
  const [sortTouched, setSortTouched] = useState(false);
  const filter = query.trim().toLowerCase();
  const effectiveArtifact = artifact ?? (observed ? "discovery" : "verification");
  const groups = new Map(response.groups.map(group => [group.id, group]));
  const children = new Map<string, StudioItem[]>();
  const [selectedKind, setKind] = useState<string | null>(null);
  const kinds = new Map<string, number>();
  const matches = response.items.filter(item => {
    const kind = classifierLabel(item);
    if (cards && item.module) kinds.set(kind, (kinds.get(kind) ?? 0) + 1);
    return (!selectedKind || kind === selectedKind) && (matchesItem(item, filter) || kind.toLowerCase().includes(filter));
  });
  const metrics = useMemo(() => extractItemMetrics(response.items, {
    edges: response.edges,
    artifact: effectiveArtifact,
    observedOnly: observed || response.coverage?.observed_only === true,
    scopeComplete: response.scope_complete,
    scopeTruncated: response.scope_truncated,
    coverageComplete: response.coverage?.complete,
    coverageTruncated: response.coverage?.truncated,
    callCoveragePartial: response.coverage?.call_coverage_partial,
    violatingPairs: violations,
    activeKinds,
    boundaryFilter,
    directionFilter,
  }), [activeKinds, boundaryFilter, directionFilter, effectiveArtifact, observed, response, violations]);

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
  function changeSortField(next: ListSortField) {
    setSortField(next);
    setSortDir(defaultSortDirection(next));
    setSortTouched(true);
  }
  function toggleSortDir() {
    setSortDir(current => current === "asc" ? "desc" : "asc");
    setSortTouched(true);
  }
  function handleEmptyAction(action: EmptyStateAction) {
    switch (action.kind) {
      case "reset_filters":
        setKind(null);
        setQuery("");
        onResetFilters?.();
        break;
      case "include_tests":
        onIncludeTests?.();
        break;
      case "show_external":
        onShowExternal?.();
        break;
      case "open_parent":
        if (action.target) onOpen(action.target);
        break;
      case "load_remaining":
        onLoadRemaining?.();
        break;
      case "inspect_evidence":
        if (action.edge && onSelectEdge) onSelectEdge(action.edge);
        else if (action.target) onSelect(action.target);
        else if (owner) onSelect(owner);
        break;
      default:
        break;
    }
  }
  function activeMetricFor(item: StudioItem): ItemMetric | null {
    if (sortField === "name") return null;
    return metrics.get(item.id)?.[sortField] ?? null;
  }
  function row(item: StudioItem, index: number) {
    const name = fileLabel(item);
    const folder = item.kind === "directory" || item.kind === "file_group";
    const opens = canOpenScope(item) && (!item.module || !!item.has_children);
    const site = item.declaration_evidence?.[0];
    const base = (item.parent && groups.get(item.parent)?.path) || owner?.path;
    const path = item.path && base && item.path.startsWith(base + "/")
      ? item.path.slice(base.length + 1) : item.path;
    const activeMetric = activeMetricFor(item);
    if (item.kind === "file_group") return <li key={item.id} data-id={item.id}>
      <button className="ak-inventory-item ak-range-row" type="button" title={name}
        onKeyDown={event => { if (event.key === " ") { event.preventDefault(); onSelect(item); } }}
        aria-pressed={selectedId === item.id} onClick={event => event.shiftKey ? onSelect(item) : onOpen(item)}>
        <strong>Page {index + 1}</strong><span>{name}</span>
        {activeMetric ? <MetricBadge metric={activeMetric} />
          : item.module_count != null && <small>{item.module_count} modules</small>}
      </button></li>;
    return <li key={item.id} data-id={item.id} className={selectedId === item.id ? "is-selected" : undefined}>
      <button type="button" className="ak-inventory-item" aria-pressed={selectedId === item.id}
        title={itemName(item)} onClick={() => onSelect(item)}>
        <ItemIcon folder={folder} /><span className="ak-inventory-name">{name}</span><LanguageMarks item={item} />
        {activeMetric && <MetricBadge metric={activeMetric} />}
        {site ? <small>{site.path}:{site.line}</small>
          : item.kind === "component" && componentCountDetails(item).length > 0 ? <small>{componentCountDetails(item).join(" · ")}</small>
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
      {Array.from(sections, ([kind, rawEntries]) => {
        const title = headings.get(kind) ?? kind;
        const entries = !sortTouched && rawEntries[0]?.module
          ? [...rawEntries].sort((a, b) =>
            (a.declaration_evidence?.[0]?.line ?? Infinity) - (b.declaration_evidence?.[0]?.line ?? Infinity) ||
            itemName(a).localeCompare(itemName(b)))
          : sortInventoryItems(rawEntries, sortField, sortDir, metrics);
        const initializer = kind === "module" && entries.find(item => item.language === "python" && item.path?.endsWith("/__init__.py"));
        const moduleSummary = kind === "module" && id === response.parent
          ? scopeModuleSummary(owner, entries.length, {
            complete: response.scope_complete && !response.scope_truncated && response.coverage?.truncated !== true,
            filtered: Boolean(filter || selectedKind) || (owner?.direct_module_count != null && owner.direct_module_count !== entries.length),
          }) : null;
        return <section key={kind} aria-label={title} className="ak-inventory-section">
          <h3>{title} <span>{entries.length.toLocaleString()}</span>
            {moduleSummary && <span>{moduleSummary}</span>}
            {initializer && id === response.parent && <span>Python package · {initializer.name}</span>}</h3>
          {cards && kind !== "file_group" ? <ul className="ak-card-stack">{entries.map(item => {
            const activeMetric = activeMetricFor(item);
            return <li key={item.id} data-id={item.id}>
              <ItemCard item={item} selected={selectedId === item.id} observed={observed} outside={false} vertical={false}
                label={fileLabel(item)}
                onClick={event => event.shiftKey ? onSelect(item) : openCard(item)} />
              {activeMetric && <MetricBadge metric={activeMetric} />}
              {item.module ? item.has_children && <button type="button" className="ak-member-source"
                onClick={() => onOpen(item)}>Members ›</button> :
                <button type="button" className="ak-inventory-item" aria-pressed={selectedId === item.id}
                  aria-label={`Inspect ${itemName(item)}`} onClick={() => onSelect(item)}>Inspect</button>}
            </li>;
          })}</ul> : <ul>{entries.map(row)}</ul>}
        </section>;
      })}
    </>;
  }
  const activeFilterLabels = [
    ...(filter ? [`Search: "${query.trim()}"`] : []),
    ...(selectedKind ? [`Kind: ${headings.get(selectedKind) ?? selectedKind}`] : []),
  ];
  const emptyDiagnosis = !matches.length ? diagnoseEmptyState({
    facet: "structure",
    response,
    hasScan: effectiveArtifact !== "target",
    hideTests,
    hiddenByFilters: activeFilterLabels.length > 0 ? response.items.length : 0,
    activeFilterLabels,
    canLoadMore: Boolean(onLoadRemaining),
    mode: "items",
  }) : null;

  return <NodeActions.Provider value={{ onOpen: openCard, onSelect, onSelectBundle }}>
    <section className="ak-inventory" aria-label="Scope contents">
      {response.items.length > 0 && <header>
        {kinds.size > 1 && <nav aria-label="Symbol kinds">
          <button type="button" aria-pressed={!selectedKind} onClick={() => setKind(null)}>All</button>
          {Array.from(kinds, ([kind, count]) => <button key={kind} type="button"
            aria-pressed={kind === selectedKind} onClick={() => setKind(kind)}>
            {headings.get(kind) ?? kind} ({count})</button>)}
        </nav>}
        <div className="ak-sort-controls" role="group" aria-label="Sort scope list">
          <label>Sort by <select aria-label="Sort list by" value={sortField}
            onChange={event => changeSortField(event.currentTarget.value as ListSortField)}>
            {LIST_SORT_OPTIONS.map(option => <option key={option.id} value={option.id}>{option.label}</option>)}
          </select></label>
          <button type="button" className="ak-sort-dir" aria-label="Sort direction"
            aria-pressed={sortDir === "desc"} onClick={toggleSortDir}>
            {sortDir === "desc" ? "Desc ↓" : "Asc ↑"}
          </button>
          {sortField !== "name" && <span className="ak-sort-note"
            data-metric-kind={sortField === "violations" ? "violation" : "indicator"}>
            {sortField === "violations"
              ? "Binding rule violations · Unknown sorted last"
              : "Architectural indicator (non-binding) · Unknown sorted last"}
          </span>}
        </div>
        <input type="search" aria-label="Filter this scope" placeholder="Name, kind, path or language"
          value={query} onChange={event => setQuery(event.currentTarget.value)} />
        <span aria-live="polite">{matches.length} of {response.items.length}</span>
      </header>}
      {emptyDiagnosis ? <EmptyStateNotice diagnosis={emptyDiagnosis} onAction={handleEmptyAction} />
        : branch(response.parent)}
    </section>
  </NodeActions.Provider>;
}

function fileGroups(items: readonly StudioItem[], filter: string) {
  const folders = new Map<string, StudioItem[]>();
  for (const item of items) {
    if (!matchesItem(item, filter)) continue;
    const folder = folderPath(item) ?? "Path unpublished";
    const files = folders.get(folder) ?? [];
    files.push(item);
    folders.set(folder, files);
  }
  const groups = [...folders].sort(([a], [b]) => a.localeCompare(b));
  for (const [, files] of groups) files.sort((a, b) => fileLabel(a).localeCompare(fileLabel(b)));
  return groups;
}

export function UndrawnEvidence({ empty, label, records, entries, onSelectEdge, children }: Pick<WhiteboardProps, "onSelectEdge"> & {
  entries: ReadonlyMap<string, StudioItem>;
  empty: boolean; label: string; records: Props["response"]["edges"]; children: ReactNode;
}) {
  const [count, setCount] = useState(25);
  return <details className="ak-evidence-list" open={empty}>
    <summary>{label} · {records.length} records without a drawable connection</summary>
    <section className="ak-inventory" aria-label="Relationship evidence">
      <section className="ak-inventory-section">
        <h3>{label} · {records.length} records</h3>
        <div className="ak-wb-page-count">{children}</div>
        <ul>{records.slice(0, count).map(record =>
          <li key={record.id}><button type="button" className="ak-inventory-item" data-relation-id={record.id}
            onClick={() => onSelectEdge(record)}>
            <span>{record.source === record.target && entries.get(record.source)?.collapsed
              ? `Within ${entries.get(record.source)?.path ?? entries.get(record.source)?.name}`
              : <>{record.source_display_name ?? record.source_name ?? record.source} → {record.target_display_name ?? record.target_name ?? record.target ?? "Unresolved"}</>}</span>
            <small>{record.scope_class} · {record.reason ?? record.resolution} · {record.count ?? 1} underlying</small>
          </button></li>)}</ul>
        {records.length > count && <button type="button" onClick={() => setCount(count + 25)}>
          Show more ({records.length - count} remaining)</button>}
      </section>
    </section>
  </details>;
}

export function incompleteInventory(response: Props["response"]) {
  const coverage = response.coverage;
  return !response.scope_complete || response.scope_truncated || coverage?.truncated || !!coverage?.gaps?.length ||
    coverage?.complete === false || (response.total != null && response.items.length < response.total);
}

export function DiscoveryOverview({ response, onFocus, children, levels }: Pick<Props, "response"> & {
  onFocus(id: string): void; children: ReactNode; levels: Extract<WhiteboardProps["levels"], { kind: "discovery" }>;
}) {
  const [query, setQuery] = useState("");
  const filter = query.trim().toLowerCase();
  const matches = filter ? levels.inventory?.items.filter(item => matchesItem(item, filter)) : [];
  const coverage = response.coverage;
  const incomplete = incompleteInventory(response);
  return <section className="ak-discovery" aria-label="System overview">
    <header>
      <b>{response.module_total == null ? "Module count unknown" : `${response.module_total.toLocaleString()} indexed modules`}</b>
      {levels.focus && <span role="status">Loading module connections…</span>}
      {levels.error && <span role="alert">{levels.error} <button type="button" onClick={levels.load}>Retry</button></span>}
      {coverage?.call_coverage_partial && <strong>Partial call coverage</strong>}
      {incomplete ? <strong>Incomplete scope</strong> :
        (coverage?.complete !== true || coverage.truncated !== false) && <strong>Coverage unknown</strong>}
      {!!coverage?.gaps?.length && <details name="discovery-coverage" aria-label="Coverage gaps" onToggle={event => {
        if (event.currentTarget.open) setQuery("");
      }}>
        <summary>Coverage gaps · summary</summary>
        <ul>{coverage.gaps.map((gap, index) => <li key={index}>{gap}</li>)}</ul>
      </details>}
      {!!coverage?.parts?.length && <details name="discovery-coverage" aria-label="Scan coverage" onToggle={event => {
        if (event.currentTarget.open) setQuery("");
      }}>
        <summary>Scan coverage</summary>
        <ul>{coverage.parts.map(({ part, language, files_indexed }, index) => <li key={index}>
          {part && `${part} · `}{language ? languageName(language) : "Language unknown"} ·
          {" "}Indexed module paths: {files_indexed?.toLocaleString() ?? "unknown"}
        </li>)}</ul>
      </details>}
      <input type="search" aria-label="Find file" placeholder="File, folder or language" value={query}
        onChange={event => {
          setQuery(event.currentTarget.value);
          if (event.currentTarget.value.trim()) levels.load();
        }} />
      {filter && !levels.error && <ul aria-label="Matching files">
        {!matches?.length && <li role="status">{matches ? "No matching files in the indexed modules." : "Loading modules…"}</li>}
        {matches?.map(item => <li key={item.id}>
          <button type="button" className="ak-inventory-item" onClick={() => onFocus(item.id)}>
            <span>{item.part && `${item.part} · `}{item.path ?? itemName(item)}</span>
            <LanguageMarks item={item} />
          </button>
        </li>)}
      </ul>}
    </header>
    {children}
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
