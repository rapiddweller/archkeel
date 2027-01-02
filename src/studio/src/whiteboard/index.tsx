import { useEffect, useMemo, useRef, useState } from "react";
import "./whiteboard.css";
import type { FacetId, NeighborFocus, WhiteboardProps } from "../workspace/contracts.js";
import { classifierLabel, componentCountDetails, itemName, scopeModuleSummary } from "./card-details.js";
import { MapDiagram } from "./MapDiagram.js";
import { FolderOverview, type FolderViewState } from "./FolderOverview.js";
import { EmptyStateNotice, FilterControls } from "./filter-controls.js";
import { StructureInventory } from "./StructureInventory.js";
import { RelationLegend } from "./edges.js";
import { drawableEndpointIds, relationSummary, selectRelations } from "./relations.js";
import {
  applyRelationshipFilters, availableEvidenceKinds, canLoadMoreDiscovery, diagnoseEmptyState, hasMultiHopEvidence,
  relationKindsForToggles,
  type BoundaryFilter, type DistanceFilter, type EmptyStateAction, type EvidenceKindToggle,
} from "./scope-filters.js";
import { DeclaredUmlDiagram } from "./DeclaredUml.js";
import { useWhiteboardFocusMemory } from "./focus-memory.js";
import { hasDeclaredCards, type DeclaredView } from "../uml/declared-drawing.js";

type Presentation = NonNullable<WhiteboardProps["presentation"]>["mode"];
type View = "map" | DeclaredView;
const views: { id: View; text: string }[] = [
  { id: "map", text: "Scope map" },
  { id: "interfaces", text: "UML interfaces" },
  { id: "classes", text: "UML classes" },
];

function isEvidenceKind(facet: FacetId): facet is EvidenceKindToggle {
  return facet === "imports" || facet === "calls" || facet === "declared" || facet === "interfaces";
}

export function Whiteboard(props: WhiteboardProps) {
  const { response, artifact } = props;
  const levels = props.levels?.kind === "component" ? props.levels : null;
  const discovery = props.levels?.kind === "discovery" ? props.levels : null;
  const structure = props.facet === "structure";
  const owner = response.scope_chain.find(item => item.id === response.parent);
  const inventory = response.items.length > 0 && response.items.every(item =>
    item.kind === "module" || item.kind === "directory" || item.kind === "file_group");
  // Module-only scopes omit level tabs (levels === null); keep their inventory visible in descendants depth.
  // Keep relationship facets (declared, imports, calls, interfaces) on the map/evidence stage.
  const supportsDepth = !levels?.files && !inventory &&
    (owner?.kind === "system" || owner?.kind === "part" || owner?.kind === "component");
  const showDescendants = structure && props.depth === "descendants" && supportsDepth;
  const descendants = showDescendants ? props.descendants : undefined;
  const [view, setView] = useState<View>("map");
  const rootRef = useRef<HTMLElement>(null);
  useWhiteboardFocusMemory(rootRef, props.exploreView);
  const folderStatesRef = useRef(new Map<string, FolderViewState>());
  const folderKey = `${response.snapshot}:${response.parent}`;
  const [choice, setChoice] = useState<{ facet: WhiteboardProps["facet"]; mode: Presentation } | null>(null);
  const [boundary, setBoundary] = useState<BoundaryFilter>("all");
  const [kindOverride, setKindOverride] = useState<ReadonlySet<EvidenceKindToggle> | null>(null);
  const [localDirection, setLocalDirection] = useState<NeighborFocus | null>(null);
  const [distance, setDistance] = useState<DistanceFilter>("direct");

  useEffect(() => {
    setBoundary("all");
    setKindOverride(null);
    setLocalDirection(null);
    setDistance("direct");
  }, [response.snapshot, response.parent]);

  useEffect(() => {
    setKindOverride(null);
  }, [props.facet]);

  useEffect(() => {
    setLocalDirection(null);
  }, [props.neighborFocus]);

  const { scope_counts: counts, declared_uml: uml } = response;
  const { outside, publisherNotDrawn } = relationSummary(counts);
  const available = useMemo(() => uml ? views.filter(({ id }) =>
    id === "map" || hasDeclaredCards(uml, id)) : [], [uml]);
  const active = structure && available.some(entry => entry.id === view) ? view : "map";
  const symbols = structure && response.items.length > 0 && response.items.every(item => !!item.module);
  const switchable = response.items.length > 0 && (!!discovery || !response.items.every(item => item.kind === "file_group"));
  const folders = artifact === "discovery" && inventory;
  const mode = switchable && props.presentation ? props.presentation.mode :
    choice?.facet === props.facet ? choice.mode : inventory && !switchable ? "list" : "diagram";
  const contentsList = mode === "list" || (folders && mode === "folders");
  function change(nextMode: Presentation) {
    if (props.presentation) props.presentation.change(nextMode);
    else {
      if (nextMode !== "diagram") discovery?.load();
      setChoice({ facet: props.facet, mode: nextMode });
    }
  }
  const listPage = discovery ? discovery.inventory : response;
  const activePage = contentsList && listPage ? listPage : response;
  const diagram = !contentsList && !symbols;
  const empty = structure && !response.items.length && !response.groups.length;
  const back = response.scope_chain.at(-2);
  function showFiles(value: boolean) {
    props.onSelect(null);
    levels?.showFiles(value);
    setChoice(null);
  }
  const truncated = !response.scope_complete || response.scope_truncated === true || response.coverage?.truncated === true;
  const observed = artifact === "discovery" || response.coverage?.observed_only === true;
  const hasScan = artifact !== "target";
  const availableKinds = useMemo(
    () => availableEvidenceKinds(activePage.edges, hasScan, observed),
    [activePage.edges, hasScan, observed],
  );
  const defaultKinds = useMemo<ReadonlySet<EvidenceKindToggle>>(() => {
    if (isEvidenceKind(props.facet)) return new Set([props.facet]);
    return new Set(availableKinds);
  }, [availableKinds, props.facet]);
  const selectedKinds = kindOverride ?? defaultKinds;
  const anchorItem = useMemo(() => {
    if (props.neighborAnchor) return props.neighborAnchor;
    if (!props.selectedId) return null;
    return [...activePage.items, ...activePage.groups, ...activePage.stubs]
      .find(item => item.id === props.selectedId) ?? null;
  }, [activePage.groups, activePage.items, activePage.stubs, props.neighborAnchor, props.selectedId]);
  const effectiveDirection: NeighborFocus = anchorItem ? (localDirection ?? props.neighborFocus ?? "all") : "all";
  const multiHopAvailable = useMemo(() => hasMultiHopEvidence(activePage), [activePage]);
  const filterResult = useMemo(() => applyRelationshipFilters(
    activePage.edges,
    { direction: effectiveDirection, kinds: selectedKinds, baselineKinds: defaultKinds, distance, boundary },
    anchorItem?.id ?? null,
    activePage,
  ), [activePage, anchorItem?.id, boundary, defaultKinds, distance, effectiveDirection, selectedKinds]);
  const diagramResponse = useMemo(() => {
    if (boundary === "all" && kindOverride === null) return activePage;
    // MapDiagram owns neighborFocus filtering via focusMap (with group-aware isWithin and omitted counts).
    const diagramFiltered = applyRelationshipFilters(
      activePage.edges,
      { direction: "all", kinds: selectedKinds, baselineKinds: defaultKinds, distance, boundary },
      null,
    );
    return { ...activePage, edges: [...diagramFiltered.visible] };
  }, [activePage, boundary, defaultKinds, distance, kindOverride, selectedKinds]);
  const hasActiveOverrides = boundary !== "all" || kindOverride !== null || effectiveDirection !== "all";
  const effectiveResponse = useMemo(() => (
    hasActiveOverrides ? { ...activePage, edges: [...filterResult.visible] } : activePage
  ), [activePage, filterResult.visible, hasActiveOverrides]);
  const effectiveFacet: FacetId = useMemo(() => {
    if (kindOverride === null) return props.facet;
    if (kindOverride.size === 1) return [...kindOverride][0];
    if (kindOverride.size === 0) return props.facet;
    return isEvidenceKind(props.facet) && kindOverride.has(props.facet) ? props.facet : [...kindOverride][0];
  }, [kindOverride, props.facet]);
  const activeRelationKinds = useMemo(() => {
    // When structure has zero projected edges and no explicit kind override, keep all scope kinds
    // active (undefined) so empty projected edges do not mimic "all kinds disabled".
    if (kindOverride === null && !isEvidenceKind(props.facet) && selectedKinds.size === 0) {
      return hasScan ? undefined : relationKindsForToggles(new Set(["declared", "interfaces"]));
    }
    return relationKindsForToggles(selectedKinds);
  }, [hasScan, kindOverride, props.facet, selectedKinds]);

  function toggleKind(kind: EvidenceKindToggle) {
    const next = new Set(selectedKinds);
    if (next.has(kind)) next.delete(kind);
    else next.add(kind);
    const matchesDefault = next.size === defaultKinds.size && [...next].every(entry => defaultKinds.has(entry));
    setKindOverride(matchesDefault ? null : next);
  }
  function changeDirection(next: NeighborFocus) {
    setLocalDirection(next === "all" ? null : next);
    props.onNeighborFocusChange?.(next);
  }
  function resetFilters() {
    setBoundary("all");
    setKindOverride(null);
    setLocalDirection(null);
    setDistance("direct");
    props.onNeighborFocusChange?.("all");
  }
  const canLoadMore = canLoadMoreDiscovery(discovery);
  function handleEmptyAction(action: EmptyStateAction) {
    switch (action.kind) {
      case "reset_filters":
        resetFilters();
        break;
      case "include_tests":
        props.onIncludeTests?.();
        break;
      case "show_external":
        setBoundary("all");
        break;
      case "open_parent":
        if (action.target) props.onOpen(action.target);
        break;
      case "load_remaining":
        if (canLoadMore) discovery?.load();
        break;
      case "inspect_evidence":
        if (action.edge) props.onSelectEdge(action.edge);
        else if (action.target) props.onSelect(action.target);
        else if (owner) props.onSelect(owner);
        break;
      default:
        break;
    }
  }

  const showFilterBar = !empty && !showDescendants && (activePage.edges.length > 0 || !structure || contentsList);
  const pageNodeIds = useMemo(
    () => drawableEndpointIds(activePage, effectiveResponse.edges, effectiveFacet),
    [activePage, effectiveFacet, effectiveResponse.edges],
  );
  const visibleSelection = useMemo(
    () => selectRelations(effectiveResponse.edges, effectiveFacet, pageNodeIds),
    [effectiveFacet, effectiveResponse.edges, pageNodeIds],
  );
  const relationEmptyDiagnosis = useMemo(() => {
    if (!diagram || showDescendants || empty || effectiveFacet === "structure") return null;
    if (visibleSelection.drawn.length > 0) return null;
    return diagnoseEmptyState({
      facet: effectiveFacet,
      response: activePage,
      hasScan,
      hideTests: props.hideTests,
      hiddenByFilters: filterResult.hiddenTotal,
      activeFilterLabels: filterResult.activeFilters,
      boundaryFilter: boundary,
      missingEndpointCount: visibleSelection.notDrawn.missingEndpoint,
      canLoadMore,
      mode: "relations",
    });
  }, [activePage, boundary, canLoadMore, diagram, effectiveFacet, empty, filterResult, hasScan, props.hideTests, showDescendants, visibleSelection]);
  const emptyScopeDiagnosis = useMemo(() => empty ? diagnoseEmptyState({
    facet: "structure",
    response,
    hasScan,
    hideTests: props.hideTests,
    canLoadMore,
    mode: "items",
  }) : null, [canLoadMore, empty, hasScan, props.hideTests, response]);
  const format = (count: number) => count.toLocaleString();
  return <section ref={rootRef} className="ak-wb" aria-label="Architecture whiteboard" data-artifact={artifact}>
    {available.length > 1 && structure && <nav className="ak-wb-views" aria-label="Declared UML views">
      {available.map(({ id, text }) =>
        <button key={id} type="button" aria-pressed={active === id} onClick={() => setView(id)}>{text}</button>)}
      <span>Declared UML · whole contract</span>
    </nav>}
    {active === "map" || !uml ? <>
      {levels && (() => {
        const partial = truncated || (owner?.direct_module_count != null && owner.direct_module_count !== levels.modules);
        const summary = scopeModuleSummary(owner, levels.modules, { complete: !truncated, filtered: partial });
        return <nav className="ak-levels" aria-label="Component contents">
          <button type="button" aria-pressed={!levels.files} onClick={() => showFiles(false)}>
            Subcomponents ({levels.components}{truncated ? " shown" : ""})</button>
          <button type="button" aria-pressed={levels.files} onClick={() => showFiles(true)}>
            Modules ({levels.modules}{partial ? " shown" : ""})</button>
          {summary && <span className="ak-wb-depth-note">{summary}</span>}
        </nav>;
      })()}
      {descendants?.status === "ready" && (
        <section className="ak-inventory" aria-label="All descendant components">
          <header>
            <strong>All descendants ({descendants.items.length.toLocaleString()})</strong>
            {owner && <span>under {itemName(owner)}</span>}
          </header>
          {descendants.items.length === 0 ? <p>No descendant components in this scope.</p> : (
            <ul>{descendants.items.map(item => (
              <li key={item.id} data-id={item.id}>
                <button type="button" className="ak-inventory-item" aria-pressed={props.selectedId === item.id}
                  onClick={() => props.onSelect(item)}>
                  <span className="ak-inventory-name">{itemName(item)}</span>
                  {componentCountDetails(item).length > 0 && <small>{componentCountDetails(item).join(" · ")}</small>}
                </button>
                <button type="button" className="ak-inventory-open" aria-label={`Open ${itemName(item)}`}
                  onClick={() => props.onOpen(item)}>Open <span aria-hidden="true">›</span></button>
              </li>
            ))}</ul>
          )}
        </section>
      )}
      <div className="ak-scope-toolbar">
      {switchable && <div className="ak-scope-views" role="group" aria-label="Architecture presentation">
        <button type="button" aria-pressed={!contentsList} onClick={() => change("diagram")}>{symbols ? "UML" : "Diagram"}</button>
        <button type="button" aria-pressed={mode === "list"} onClick={() => change("list")}>{inventory ? "Cards" : `List (${response.items.length})`}</button>
        {folders && <button type="button" aria-pressed={mode === "folders"} onClick={() => change("folders")}>Folders</button>}
      </div>}
      {owner && <div className="ak-owner">
        <span>{classifierLabel(owner)}</span>
        {owner.responsibilities?.length ? <strong title={owner.responsibilities.join(" · ")}>{owner.responsibilities[0]}</strong>
          : owner.path && <code title={owner.path}>{owner.path}</code>}
        {owner.public_names?.length && !observed ? <button type="button" onClick={() => props.onSelect(owner)}>
          Public API ({owner.public_names.length})</button>
          : (owner.source || owner.declaration_evidence?.length || owner.responsibilities?.length) ?
            <button type="button" onClick={() => props.onSelect(owner)}>{owner.module || owner.kind === "module" ? "View source" : "Responsibilities"}</button> : null}
      </div>}
      {structure ? <details className="ak-structure-details">
        <summary>Scope details{truncated && <span>Incomplete scope</span>}</summary>
        <dl>
          {artifact === "target" && !uml && <><dt>Declared UML</dt><dd>Not published</dd></>}
          {uml && available.length === 1 && <>
            <dt>Declared UML</dt><dd>{uml.entities ? "No declared interfaces or classes" : "UML entities not declared"}</dd>
            <dt>Relationships</dt><dd>{uml.relationships ? `${uml.relationships.length} declared relationships` : "UML relationships not declared"}</dd>
          </>}
          {response.items.some(item => item.kind === "component") && <>
            <dt>Public counts on cards</dt><dd>{observed ? "Observed symbols" : "Declared bindings"}</dd>
          </>}
          <dt>Boundary sites</dt><dd>{format(counts.boundary.underlying)}</dd>
          <dt>External sites</dt><dd>{format(counts.external.underlying)}</dd>
          <dt>Untargeted sites</dt><dd>{format(counts.untargeted.underlying)}</dd>
          <dt>Relations not drawn across all facets</dt><dd>{format(publisherNotDrawn)}</dd>
        </dl>
      </details> : <details className="ak-structure-details"><summary>Map details</summary><div className="ak-wb-summary">
        {artifact === "target" && !uml && <span>UML not declared</span>}
        <RelationLegend />
        <details className="ak-wb-outside">
          <summary>Outside scope · {format(outside)}</summary>
          <dl>
            <dt>Boundary (underlying sites)</dt><dd>{format(counts.boundary.underlying)}</dd>
            <dt>External (underlying sites)</dt><dd>{format(counts.external.underlying)}</dd>
            <dt>Untargeted sites</dt><dd>{format(counts.untargeted.underlying)}</dd>
          </dl>
        </details>
        <span title="Scope total across all facets of relations not drawn on the canvas (overlaps outside-scope relations)">
          {format(publisherNotDrawn)} {publisherNotDrawn === 1 ? "relation" : "relations"} not drawn on canvas (all facets)
        </span>
        <span className="ak-wb-count-note"
          title="Component cards show declared public contract bindings (or observed pub on discovery scans); open Inspector to compare observed pub vs declared API">
          {observed
            ? "Card counts: observed pub symbols" : "Card counts: declared public bindings (Inspector: observed pub)"}
        </span>
        {(truncated) &&
          <strong className="ak-wb-incomplete">Incomplete / truncated scope{!response.scope_complete && response.next_cursor ? " · more pages" : ""}</strong>}
      </div></details>}
      </div>
      {showFilterBar && <FilterControls
        artifact={artifact}
        availableKinds={availableKinds}
        selectedKinds={selectedKinds}
        onToggleKind={toggleKind}
        direction={effectiveDirection}
        onDirectionChange={changeDirection}
        anchorItem={anchorItem}
        boundary={boundary}
        onBoundaryChange={setBoundary}
        distance={distance}
        multiHopAvailable={multiHopAvailable}
        onDistanceChange={setDistance}
        supportsDepth={structure && supportsDepth}
        depth={props.depth}
        hideTests={props.hideTests}
        edges={activePage.edges}
        result={filterResult}
        hasActiveOverrides={hasActiveOverrides}
        onReset={resetFilters}
        multiKindDiagramNote={diagram && kindOverride !== null && kindOverride.size > 1}
      />}
      {relationEmptyDiagnosis && <EmptyStateNotice diagnosis={relationEmptyDiagnosis} onAction={handleEmptyAction} />}
      {showDescendants ? (
        descendants?.status === "ready" ? null
          : descendants?.status === "error"
            ? <p role="alert">{descendants.error} <button type="button" onClick={descendants.retry}>Retry</button></p>
            : <p role="status">Loading descendant components…</p>
      ) : empty ? <div className="ak-wb-stage"><article className="ak-scope-empty ak-wb-state">
        <h2>{owner ? itemName(owner) : "System"}</h2>
        {owner?.responsibilities?.map((text, i) => <p key={i}>{text}</p>)}
        {owner?.layer && <p>Layer · {owner.layer}</p>}
        <p>{owner?.is_planned ? "This component is planned." : "This snapshot publishes no children here."}</p>
        {emptyScopeDiagnosis && <EmptyStateNotice diagnosis={emptyScopeDiagnosis} onAction={handleEmptyAction} />}
        {owner && <button onClick={() => props.onSelect(owner)}>Inspect {itemName(owner)}</button>}
        {back && <button onClick={() => props.onOpen(back)}>Back to {itemName(back)}</button>}
      </article></div> : <>
        {diagram && <MapDiagram {...props} response={diagramResponse} facet={effectiveFacet}
          neighborFocus={effectiveDirection}
          onNeighborFocusChange={next => { setLocalDirection(null); props.onNeighborFocusChange?.(next); }}
          inventory={inventory} onOpen={item => item.module ? props.onSelect(item) :
          item.id === response.parent && levels ? showFiles(true) : props.onOpen(item)} observed={observed}
          hasScan={hasScan} />}
        {(contentsList || symbols) && (listPage
          ? folders && mode === "folders"
            ? <FolderOverview key={folderKey} {...props} response={listPage}
                savedState={folderStatesRef.current.get(folderKey)}
                onStateChange={state => folderStatesRef.current.set(folderKey, state)} />
            : <StructureInventory key={contentsList ? "list" : "symbols"} {...props}
                response={effectiveResponse} observed={observed} artifact={artifact}
                activeKinds={activeRelationKinds}
                boundaryFilter={boundary}
                directionFilter={effectiveDirection}
                hideTests={props.hideTests}
                onSelectEdge={props.onSelectEdge}
                onResetFilters={hasActiveOverrides ? resetFilters : undefined}
                onIncludeTests={props.onIncludeTests}
                onShowExternal={boundary === "internal" ? () => setBoundary("all") : undefined}
                onLoadRemaining={canLoadMore && discovery ? discovery.load : undefined}
                cards={inventory || (symbols && !contentsList)} />
          : discovery?.error ? <p role="alert">{discovery.error} <button type="button" onClick={discovery.load}>Retry</button></p>
          : <p role="status">Loading modules…</p>)}
      </>}
    </> : <DeclaredUmlDiagram key={`${response.snapshot}:${active}`} uml={uml} view={active}
      page={`declared:${response.snapshot}:${active}`} positions={props.positions} onMove={props.onMove}
      entity={props.entity} onSelectEntity={props.onSelectEntity} />}
  </section>;
}
