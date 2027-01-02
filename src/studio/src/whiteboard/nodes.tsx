import { LanguageMarks } from "./LanguageMarks.js";
import { createContext, useContext, useId, type KeyboardEvent } from "react";
import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import type { EdgeBundle, WhiteboardProps } from "../workspace/contracts.js";
import { inventoryStatus, memberInventory, type StudioItem } from "../model/studio-model.js";
import { canExpandInPlace, cardDetails, cardKind, classifierLabel, fileLabel, folderPath, isOperation, itemName, metricColors, metricLabel, moduleLabels, parentFileCounts } from "./card-details.js";
export { canExpandInPlace, parentFileCounts };
import type { Placement } from "../uml/placement.js";
import type { CardPositions, MapResponse } from "../model/studio-model.js";
import { groupDepthMap } from "./layout.js";
import { relationStyle } from "./edges.js";
import { bundleId } from "./relations.js";

type CardNode = Node<{
  item: StudioItem;
  observed: boolean;
  vertical: boolean;
  outside: boolean;
  label?: string;
  internal?: readonly EdgeBundle[];
  expandable?: boolean;
  expanding?: boolean;
  expandError?: string;
  searchMatch?: boolean;
  searchDimmed?: boolean;
}, "card">;

type GroupNode = Node<{
  item: StudioItem;
  observed: boolean;
  vertical: boolean;
  count: number;
  countLabel: string;
  layer?: { publicCount: number };
  internal?: readonly EdgeBundle[];
  depth?: number;
  collapsed?: boolean;
  collapsible?: boolean;
  scopeComplete?: boolean;
  expanding?: boolean;
  expandError?: string;
  searchMatch?: boolean;
  searchDimmed?: boolean;
}, "scopeGroup">;

export type MapNode = CardNode | GroupNode;

type Actions = Pick<WhiteboardProps, "onOpen" | "onSelect" | "onSelectBundle"> & {
  onToggleExpand?: (item: StudioItem, expand: boolean) => void;
};
export const NodeActions = createContext<Actions | null>(null);

function itemLanguageAttr(item: StudioItem): string | undefined {
  if (item.language) return item.language;
  if (item.languages?.length) return item.languages.join(",");
  return undefined;
}

function useItemActions(item: StudioItem) {
  const actions = useContext(NodeActions);
  function onKeyDown(event: KeyboardEvent<HTMLButtonElement>) {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Enter") actions?.onOpen(item);
    else actions?.onSelect(item);
  }
  const title = item.kind === "component" ? `${itemName(item)} · Click to inspect. Double-click or press Enter to open.`
    : `Open ${item.path ?? itemName(item)} · Shift-click or Space to select`;
  const navigable = item.kind === "component" || item.kind === "part" || item.kind === "directory";
  const open = navigable && <button type="button" className="ak-card-open nodrag nopan"
    aria-label={`Open ${itemName(item)}`}
    onClick={event => { event.stopPropagation(); actions?.onOpen(item); }}
    onDoubleClick={event => event.stopPropagation()}>Open</button>;
  return { actions, onKeyDown, title, open };
}

function CardHandles({ vertical = false }: { vertical?: boolean }) {
  return <>
    <Handle type="target" position={vertical ? Position.Top : Position.Left} isConnectable={false} />
    <Handle type="source" position={vertical ? Position.Bottom : Position.Right} isConnectable={false} />
  </>;
}

function InternalRelations({ bundles }: { bundles: readonly EdgeBundle[] }) {
  const actions = useContext(NodeActions);
  return <div className="ak-wb-internal">{bundles.map(bundle => {
    const { color, label } = relationStyle(bundle);
    const count = bundle.relations.length;
    return <button key={bundleId(bundle)} type="button" className="nodrag nopan"
      title={`${label} · ${bundle.kind} · ${bundle.origin}`} style={{ color }}
      onClick={event => {
        event.stopPropagation();
        actions?.onSelectBundle(bundle);
      }} onDoubleClick={event => event.stopPropagation()}>
      {count.toLocaleString()} internal {count === 1 ? "relation" : "relations"}
    </button>;
  })}</div>;
}

function ClassMembers({ item, id }: { item: StudioItem; id: string }) {
  const variants = item.class_kind === "enum" ? item.enum_members : undefined;
  const fields = item.attributes;
  const names = variants ?? fields?.map(field => {
    const name = field.name ?? "Name unpublished";
    return field.annotation ? `${name}: ${field.annotation}` : name;
  });
  const fieldsStatus = inventoryStatus(memberInventory(item, "attribute"));
  const methods = memberInventory(item, "method");
  const methodStatus = inventoryStatus(methods);
  const methodCount = methods?.definition_ids && new Set(methods.definition_ids).size;
  return <span id={id} className="ak-type-members">
    <span className="ak-type-inventory">{variants ? "Variants" : "Fields"}
      {names ? ` · ${names.length} published` : " · unpublished"}{!variants && fieldsStatus !== "complete" && ` · ${fieldsStatus}`}
      {variants && " · coverage UNKNOWN"}</span>
    {names?.slice(0, 2).map((text, index) => <code key={index} title={text}>{text}</code>)}
    <span className="ak-type-inventory">Methods{methodCount === undefined ? " · count unpublished" : ` · ${methodCount} indexed`}
      {methodStatus !== "complete" && ` · ${methodStatus}`}</span>
  </span>;
}

export function Measure({ value, unit }: { value?: StudioItem["physical_lines"]; unit: string }) {
  if (!value) return null;
  const label = metricLabel(value, unit);
  const detail = `${label} · ${value.level}${value.lower_bound ? " · incomplete evidence" : ""} · review hint only`;
  return <span data-level={value.level} style={{ color: metricColors[value.level] }} title={detail}>
    {label}
  </span>;
}

function MapCard({
  parentId,
  data: { item, observed, vertical, outside, internal, label, expandable, expanding, expandError, searchMatch, searchDimmed },
  selected,
}: NodeProps<CardNode>) {
  return <ItemCard item={item} observed={observed} outside={outside} selected={selected}
    grouped={!!parentId} vertical={vertical} internal={internal} label={label}
    expandable={expandable} expanding={expanding} expandError={expandError}
    searchMatch={searchMatch} searchDimmed={searchDimmed} />;
}

export function ItemCard({
  item, observed, outside, selected, vertical, internal, label, grouped, onClick,
  expandable, expanding, expandError, searchMatch, searchDimmed,
}: CardNode["data"] & { selected?: boolean; grouped?: boolean; onClick?: React.MouseEventHandler<HTMLButtonElement> }) {
  const { actions, onKeyDown, title, open } = useItemActions(item);
  const memberId = useId();
  const fileCard = onClick && !item.module;
  const folder = !grouped && !onClick && item.kind === "module" ? folderPath(item) : undefined;
  const classCard = !!item.module && item.kind === "class" && !outside;
  const details = classCard ? [] : cardDetails(item, observed);
  const name = itemName(item);
  const part = observed && item.kind === "directory" && item.part;
  const component = !outside && item.kind === "component";
  const metrics = !outside && (item.physical_lines || item.import_targets || item.declared_interfaces?.count);
  const names = component && !observed ? item.public_names?.slice(0, 2) : undefined;
  const compartmentTitle = item.kind === "component"
    ? (observed
      ? "Observed public symbols read from source (not a declared contract API)"
      : "Declared public bindings (operations and types in the contract); open Inspector for observed pub")
    : undefined;
  const showExpand = !onClick && Boolean(expandable && actions?.onToggleExpand);
  const classes = [
    "ak-wb-card",
    item.is_planned ? "ak-wb-planned" : "",
    outside ? "ak-wb-stub" : "",
    searchMatch ? "ak-wb-search-match" : "",
    searchDimmed ? "ak-wb-search-dimmed" : "",
  ].filter(Boolean).join(" ");
  return <div
    data-component-card={component || undefined}
    data-kind={item.kind}
    data-outside={outside || undefined}
    data-language={itemLanguageAttr(item)}
    data-search-match={searchMatch || undefined}
    data-symbol={item.module ? classifierLabel(item) : undefined}
    className={classes}
  >
    {!onClick && <CardHandles vertical={vertical} />}
    <button onClick={onClick} className={fileCard ? "ak-wb-card-button ak-inventory-open" : "ak-wb-card-button"} type="button"
      aria-label={`${name}, ${classifierLabel(item)}${part ? `, ${part}` : ""}`}
      aria-describedby={classCard || metrics ? memberId : undefined}
      aria-pressed={selected} title={title} onKeyDown={onKeyDown}>
      <span className="ak-wb-stereotype">{cardKind(item, observed)}{item.is_planned ? " · planned" : ""}{outside ? " · outside" : ""}</span>
      <strong className={fileCard ? "ak-wb-name ak-inventory-name" : "ak-wb-name"}>{label ?? name}</strong>
      {folder && <span className="ak-file-location" title={folder}>{folder}</span>}
      {item.module && item.declaration_evidence?.[0] && <small className="ak-symbol-line">L{item.declaration_evidence[0].line}</small>}
      {(item.kind === "component" || item.kind === "part" || item.kind === "module" || item.kind === "directory") && <LanguageMarks item={item} />}
      {component && item.responsibilities?.[0] && <span className="ak-wb-purpose"
        title={item.responsibilities[0]}>{item.responsibilities[0]}</span>}
      {!!metrics && <span className="ak-measures" id={memberId}>
        <Measure value={item.declared_interfaces} unit="interface" />
        <Measure value={item.physical_lines} unit="line" />
        <Measure value={item.import_targets} unit="import target" />
      </span>}
      {classCard && <ClassMembers item={item} id={memberId} />}
      {details.length > 0 && <span title={compartmentTitle}
        className={`ak-wb-compartment${isOperation(item) || item.annotation !== undefined ? " ak-wb-signature" : ""}`}>
        {details.join(" · ")}
        {!!names?.length && <span className="ak-public-preview">
          {names.map(entry => <code key={entry.identity} title={entry.display_name}><bdi>{entry.display_name}</bdi></code>)}
        </span>}
      </span>}
    </button>
    {showExpand ? <div className="ak-card-actions nodrag nopan">
      <button type="button" className="ak-card-expand nodrag nopan"
        aria-expanded={false} disabled={expanding}
        aria-label={expanding ? `Loading ${name}` : `Expand ${name} in place`}
        onClick={event => { event.stopPropagation(); actions?.onToggleExpand?.(item, true); }}
        onDoubleClick={event => event.stopPropagation()}>
        {expanding ? "Loading…" : "Expand"}
      </button>
      {open}
    </div> : component && open}
    {expandError && <span className="ak-expand-error" role="alert">{expandError}</span>}
    {internal && <InternalRelations bundles={internal} />}
  </div>;
}

function GroupCard({
  data: { item, observed, vertical, count, countLabel, layer, internal, depth = 0, collapsed = false, collapsible = false, scopeComplete = true, expanding, expandError, searchMatch, searchDimmed },
  selected,
}: NodeProps<GroupNode>) {
  const { actions, onKeyDown, title, open } = useItemActions(item);
  const name = itemName(item);
  const fileCounts = !layer ? parentFileCounts(item) : null;
  const classes = [
    "ak-wb-group",
    layer ? "ak-wb-layer" : "",
    collapsed ? "ak-wb-group-collapsed" : "ak-wb-group-expanded",
    searchMatch ? "ak-wb-search-match" : "",
    searchDimmed ? "ak-wb-search-dimmed" : "",
  ].filter(Boolean).join(" ");
  return <div
    className={classes}
    data-depth={Math.min(depth, 2)}
    data-kind={item.kind}
    data-collapsed={collapsed || undefined}
    data-expanded={!collapsed || undefined}
    data-language={itemLanguageAttr(item)}
    data-search-match={searchMatch || undefined}
  >
    <CardHandles vertical={vertical} />
    <div className="ak-wb-group-head">
      <button className="ak-wb-group-name" type="button" aria-label={`${name}, ${item.kind}`}
        aria-pressed={selected} title={title} onKeyDown={onKeyDown}>
        <span className="ak-wb-stereotype">{cardKind(item, observed)}</span>
        <strong className="ak-wb-name">{item.kind === "directory" ? item.path ?? name : name}</strong>
      </button>
      <div className="ak-wb-group-tools">
        {fileCounts
          ? <span className="ak-group-counts">{fileCounts}</span>
          : <span>{countLabel} › {count.toLocaleString()}</span>}
        {layer && <span>{layer.publicCount.toLocaleString()} {observed ? "observed pub" : "declared public"} in total</span>}
        {collapsible && actions?.onToggleExpand && <button type="button" className="ak-group-toggle nodrag nopan"
          aria-expanded={!collapsed} disabled={expanding}
          aria-label={collapsed ? `Expand ${name} in place` : `Collapse ${name}`}
          onClick={event => { event.stopPropagation(); actions.onToggleExpand?.(item, collapsed); }}
          onDoubleClick={event => event.stopPropagation()}>
          {expanding ? "Loading…" : collapsed ? "Expand" : "Collapse"}
        </button>}
        {item.kind !== "layer" && open}
      </div>
    </div>
    {!collapsed && count === 0 && !layer && (
      <p className="ak-group-empty">
        {scopeComplete ? "No child items shown" : "No child items shown for this incomplete scope"}
      </p>
    )}
    {expandError && <p className="ak-expand-error" role="alert">{expandError}</p>}
    {internal && <InternalRelations bundles={internal} />}
  </div>;
}

/** Allocate manual React Flow z-index layers so groups < edges < cards at any nesting depth. */
export function groupZDepths(groups: readonly StudioItem[], parent: string) {
  const depths = groupDepthMap(groups, parent);
  const maxGroupDepth = depths.size ? Math.max(...depths.values()) : 0;
  return { depths, maxGroupDepth, edgeBaseZ: maxGroupDepth + 1, cardZIndex: maxGroupDepth + 3 };
}

export function buildMapNodes(args: {
  layout: Placement;
  response: Pick<MapResponse, "parent" | "groups" | "stubs" | "scope_complete" | "scope_truncated" | "coverage">;
  items: ReadonlyMap<string, StudioItem>;
  internal: ReadonlyMap<string, readonly EdgeBundle[]>;
  layers: ReadonlyMap<string, { count: number; publicCount: number }> | null;
  collapsedSet: ReadonlySet<string>;
  loadingIds: ReadonlySet<string>;
  expandErrors: Readonly<Record<string, string>>;
  positions: CardPositions;
  layoutKey: string;
  neighborFocus: string;
  observed: boolean;
  vertical: boolean;
  reading: boolean;
  matchingIds: ReadonlySet<string>;
  hasSearch: boolean;
}): MapNode[] {
  const {
    layout, response, items, internal, layers, collapsedSet, loadingIds, expandErrors,
    positions, layoutKey, neighborFocus, observed, vertical, reading, matchingIds, hasSearch,
  } = args;
  const groups = new Set(response.groups.map(group => group.id));
  const outside = new Set(response.stubs.map(item => item.id));
  const labels = moduleLabels([...items.values()].filter(item => !item.path), reading);
  const placed = new Map(layout.nodes.map(node => [node.id, node]));
  const { depths, cardZIndex } = groupZDepths(response.groups, response.parent);
  const scopeComplete = response.scope_complete
    && response.scope_truncated !== true
    && response.coverage?.complete === true
    && response.coverage?.truncated !== true;
  const childCounts = new Map<string, number>();
  for (const { parentId } of layout.nodes) {
    if (parentId) childCounts.set(parentId, (childCounts.get(parentId) ?? 0) + 1);
  }
  return layout.nodes.flatMap(({ id, parentId, position, width, height }): MapNode[] => {
    const item = items.get(id);
    if (!item) return [];
    const group = groups.has(id);
    const layer = layers?.get(id);
    const saved = neighborFocus === "all" ? positions.get(layoutKey)?.get(id) : undefined;
    const holder = parentId === undefined ? undefined : placed.get(parentId);
    const bounded = saved && holder ? {
      x: Math.max(0, Math.min(holder.width - width, saved.x)),
      y: Math.max(0, Math.min(holder.height - height, saved.y)),
    } : saved;
    const depth = depths.get(id) ?? 0;
    // ELK sizes cards and groups; keep React Flow nodes measured across updates so edges never flash off.
    const node = {
      id, parentId, position: bounded ?? position, style: { width, height },
      width, height, measured: { width, height }, zIndex: group ? depth : cardZIndex,
    };
    const searchMatch = hasSearch && matchingIds.has(id);
    const searchDimmed = hasSearch && !matchingIds.has(id);
    return group
      ? [{ ...node, type: "scopeGroup", dragHandle: ".ak-wb-group-head", data: {
        item, observed, vertical, count: layer?.count ?? childCounts.get(id) ?? 0,
        countLabel: item.kind === "layer" ? "Components" : "Items",
        layer, internal: internal.get(id), depth, collapsed: collapsedSet.has(id), collapsible: true,
        scopeComplete, expanding: loadingIds.has(id), expandError: expandErrors[id], searchMatch, searchDimmed,
      } }]
      : [{ ...node, type: "card", extent: parentId ? "parent" : undefined, data: {
        item, observed, vertical, outside: outside.has(id), internal: internal.get(id),
        label: item.kind === "module" && item.path ? fileLabel(item) : labels.get(id),
        expandable: canExpandInPlace(item, outside.has(id)),
        expanding: loadingIds.has(id), expandError: expandErrors[id], searchMatch, searchDimmed,
      } }];
  });
}

export const mapNodeTypes = { card: MapCard, scopeGroup: GroupCard };
