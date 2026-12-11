import { LanguageMarks } from "./LanguageMarks.js";
import { createContext, useContext, type KeyboardEvent } from "react";
import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import type { EdgeBundle, WhiteboardProps } from "../workspace/contracts.js";
import type { StudioItem } from "../model/studio-model.js";
import { cardDetails, cardKind, isOperation, itemName } from "./card-details.js";
import { relationStyle } from "./edges.js";
import { bundleId } from "./relations.js";

type CardNode = Node<{ item: StudioItem; observed: boolean; vertical: boolean; outside: boolean; label?: string; internal?: readonly EdgeBundle[] }, "card">;
type GroupNode = Node<{
  item: StudioItem; observed: boolean; vertical: boolean; count: number; countLabel: string;
  layer?: { publicCount: number };
  internal?: readonly EdgeBundle[];
}, "scopeGroup">;
export type MapNode = CardNode | GroupNode;

type Actions = Pick<WhiteboardProps, "onOpen" | "onSelect" | "onSelectBundle">;
export const NodeActions = createContext<Actions | null>(null);

function useItemKeys(item: StudioItem) {
  const actions = useContext(NodeActions);
  return (event: KeyboardEvent<HTMLButtonElement>) => {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Enter") actions?.onOpen(item);
    else actions?.onSelect(item);
  };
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

function MapCard({ data: { item, observed, vertical, outside, internal, label }, selected }: NodeProps<CardNode>) {
  const actions = useContext(NodeActions);
  const onKeyDown = useItemKeys(item);
  const details = cardDetails(item, observed);
  const name = itemName(item);
  const component = !outside && item.kind === "component";
  const expandable = !outside && (component && item.has_children === true || item.collapsed === true || item.kind === "directory" || item.kind === "file_group");
  const compartmentTitle = item.kind === "component"
    ? (observed
      ? "Observed public symbols read from source (not a declared contract API)"
      : "Declared public bindings (operations and types in the contract); open Inspector for observed pub")
    : undefined;
  return <div data-component-card={component || undefined} className={`ak-wb-card${item.is_planned ? " ak-wb-planned" : ""}${outside ? " ak-wb-stub" : ""}`}>
    <CardHandles vertical={vertical} />
    <button className="ak-wb-card-button" type="button" aria-label={`${name}, ${item.kind}`}
      aria-pressed={selected} title={name} onKeyDown={onKeyDown}>
      <span className="ak-wb-stereotype">{cardKind(item, observed)}{item.is_planned ? " · planned" : ""}{outside ? " · outside" : ""}</span>
      <strong className="ak-wb-name">{label ?? name}</strong>
      {(component || item.kind === "module") && <LanguageMarks item={item} />}
      {component && item.responsibilities?.[0] && <span className="ak-wb-purpose"
        title={item.responsibilities[0]}>{item.responsibilities[0]}</span>}
      {details.length > 0 && <span title={compartmentTitle}
        className={`ak-wb-compartment${isOperation(item) || item.annotation !== undefined ? " ak-wb-signature" : ""}`}>
        {details.join(" · ")}
      </span>}
    </button>
    {expandable && <button type="button" className="ak-wb-expand nodrag nopan"
      aria-label={item.kind === "directory" ? `Open directory ${name}` : `Open ${name}`}
      onClick={event => {
        event.stopPropagation();
        actions?.onOpen(item);
      }}
      onDoubleClick={event => event.stopPropagation()}>
      {component ? <span aria-hidden="true">↗</span> : "Open"}
    </button>}
    {internal && <InternalRelations bundles={internal} />}
  </div>;
}

function GroupCard({ data: { item, observed, vertical, count, countLabel, layer, internal }, selected }: NodeProps<GroupNode>) {
  const actions = useContext(NodeActions);
  const onKeyDown = useItemKeys(item);
  const name = itemName(item);
  return <div className={`ak-wb-group${layer ? " ak-wb-layer" : ""}`}>
    <CardHandles vertical={vertical} />
    <div className="ak-wb-group-head">
      <button className="ak-wb-group-name" type="button" aria-label={`${name}, ${item.kind}`}
        aria-pressed={selected} title={name} onKeyDown={onKeyDown}>
        <span className="ak-wb-stereotype">{cardKind(item, observed)}</span>
        <strong className="ak-wb-name">{name}</strong>
      </button>
      <div className="ak-wb-group-tools">
        <span>{countLabel} › {count.toLocaleString()}</span>
        {layer && <span>{layer.publicCount.toLocaleString()} {observed ? "observed pub" : "declared public"} in total</span>}
        {!layer && item.kind !== "layer" && <button type="button" className="nodrag nopan" aria-label={`Open ${name}`} onClick={(event) => {
          event.stopPropagation();
          actions?.onOpen(item);
        }} onDoubleClick={(event) => event.stopPropagation()}>Open</button>}
      </div>
    </div>
    {internal && <InternalRelations bundles={internal} />}
  </div>;
}

export const mapNodeTypes = { card: MapCard, scopeGroup: GroupCard };
