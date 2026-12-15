import { LanguageMarks } from "./LanguageMarks.js";
import { createContext, useContext, useId, type KeyboardEvent } from "react";
import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import type { EdgeBundle, WhiteboardProps } from "../workspace/contracts.js";
import { inventoryStatus, memberInventory, type StudioItem } from "../model/studio-model.js";
import { cardDetails, cardKind, classifierLabel, folderPath, isOperation, itemName, metricColors, metricLabel } from "./card-details.js";
import { relationStyle } from "./edges.js";
import { bundleId } from "./relations.js";

type CardNode = Node<{ item: StudioItem; observed: boolean; vertical: boolean; outside: boolean; label?: string; internal?: readonly EdgeBundle[] }, "card">;
type GroupNode = Node<{ item?: never; title: string; counts: string } | {
  item: StudioItem; observed: boolean; vertical: boolean; count: number; countLabel: string;
  layer?: { publicCount: number };
  internal?: readonly EdgeBundle[];
}, "scopeGroup">;
export type MapNode = CardNode | GroupNode;

type Actions = Pick<WhiteboardProps, "onOpen" | "onSelect" | "onSelectBundle">;
export const NodeActions = createContext<Actions | null>(null);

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
  const open = item.kind === "component" && <button type="button" className="ak-card-open nodrag nopan"
    aria-label={`Open ${itemName(item)}`} onClick={event => { event.stopPropagation(); actions?.onOpen(item); }}>Open</button>;
  return { onKeyDown, title, open };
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

function Measure({ value, unit }: { value?: StudioItem["physical_lines"]; unit: string }) {
  if (!value) return null;
  const label = metricLabel(value, unit);
  const detail = `${label} · ${value.level}${value.lower_bound ? " · incomplete evidence" : ""} · review hint only`;
  return <span data-level={value.level} style={{ color: metricColors[value.level] }} title={detail}>
    {label}
  </span>;
}

function MapCard({ parentId, data: { item, observed, vertical, outside, internal, label }, selected }: NodeProps<CardNode>) {
  return <ItemCard item={item} observed={observed} outside={outside} selected={selected}
    grouped={!!parentId} vertical={vertical} internal={internal} label={label} />;
}

export function ItemCard({ item, observed, outside, selected, vertical, internal, label, grouped, onClick }:
  CardNode["data"] & { selected?: boolean; grouped?: boolean; onClick?: React.MouseEventHandler<HTMLButtonElement> }) {
  const { onKeyDown, title, open } = useItemActions(item);
  const memberId = useId();
  const fileCard = onClick && !item.module;
  const folder = !grouped && !onClick && item.kind === "module" ? folderPath(item) : undefined;
  const classCard = !!item.module && item.kind === "class" && !outside;
  const details = classCard ? [] : cardDetails(item, observed);
  const name = itemName(item);
  const component = !outside && item.kind === "component";
  const metrics = !outside && (item.physical_lines || item.import_targets || item.declared_interfaces?.count);
  const names = component && !observed ? item.public_names?.slice(0, 2) : undefined;
  const compartmentTitle = item.kind === "component"
    ? (observed
      ? "Observed public symbols read from source (not a declared contract API)"
      : "Declared public bindings (operations and types in the contract); open Inspector for observed pub")
    : undefined;
  return <div data-component-card={component || undefined} data-kind={item.kind} data-symbol={item.module ? classifierLabel(item) : undefined} className={`ak-wb-card${item.is_planned ? " ak-wb-planned" : ""}${outside ? " ak-wb-stub" : ""}`}>
    {!onClick && <CardHandles vertical={vertical} />}
    <button onClick={onClick} className={fileCard ? "ak-wb-card-button ak-inventory-open" : "ak-wb-card-button"} type="button" aria-label={`${name}, ${classifierLabel(item)}`} aria-describedby={classCard || metrics ? memberId : undefined}
      aria-pressed={selected} title={title} onKeyDown={onKeyDown}>
      <span className="ak-wb-stereotype">{cardKind(item, observed)}{item.is_planned ? " · planned" : ""}{outside ? " · outside" : ""}</span>
      <strong className={fileCard ? "ak-wb-name ak-inventory-name" : "ak-wb-name"}>{label ?? name}</strong>
      {folder && <span className="ak-file-location" title={folder}>{folder}</span>}
      {item.module && item.declaration_evidence?.[0] && <small className="ak-symbol-line">L{item.declaration_evidence[0].line}</small>}
      {(item.kind === "component" || item.kind === "part" || item.kind === "module") && <LanguageMarks item={item} />}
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
          {names.map(name => <code key={name.identity} title={name.display_name}><bdi>{name.display_name}</bdi></code>)}
        </span>}
      </span>}
    </button>
    {component && open}
    {internal && <InternalRelations bundles={internal} />}
  </div>;
}

function GroupCard({ data, selected }: NodeProps<GroupNode>) {
  if (!data.item) return <div className="ak-wb-group ak-discovery-part">
    <div className="ak-wb-group-head"><strong title={data.title}>{data.title}</strong><span>{data.counts}</span></div>
  </div>;
  return <ScopeGroup {...data} selected={selected} />;
}

function ScopeGroup({ item, observed, vertical, count, countLabel, layer, internal, selected }:
  Extract<GroupNode["data"], { item: StudioItem }> & { selected: boolean }) {
  const { onKeyDown, title, open } = useItemActions(item);
  const name = itemName(item);
  return <div className={`ak-wb-group${layer ? " ak-wb-layer" : ""}`}>
    <CardHandles vertical={vertical} />
    <div className="ak-wb-group-head">
      <button className="ak-wb-group-name" type="button" aria-label={`${name}, ${item.kind}`}
        aria-pressed={selected} title={title} onKeyDown={onKeyDown}>
        <span className="ak-wb-stereotype">{cardKind(item, observed)}</span>
        <strong className="ak-wb-name">{item.kind === "directory" ? item.path ?? name : name}</strong>
      </button>
      {open}
      <div className="ak-wb-group-tools">
        <span>{countLabel} › {count.toLocaleString()}</span>
        {layer && <span>{layer.publicCount.toLocaleString()} {observed ? "observed pub" : "declared public"} in total</span>}
      </div>
    </div>
    {internal && <InternalRelations bundles={internal} />}
  </div>;
}

export const mapNodeTypes = { card: MapCard, scopeGroup: GroupCard };
