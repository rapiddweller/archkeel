import { BaseEdge, Handle, Position, useStore, type Edge, type EdgeProps, type Node, type NodeProps } from "@xyflow/react";
import { useContext, type CSSProperties } from "react";
import type { Route } from "./placement.js";
import { CardActions } from "./board-actions.js";
import { EntityCard } from "./EntityCard.js";
import { UML_CARD_METRICS, conciseSummary, type Rectangle } from "./uml-geometry.js";
import { typePresentation, verificationLabel } from "../design-model/contracts.js";
import { memberLabels } from "../model/review-model.js";
import { typeKindExplanation } from "../model/studio-model.js";
import { cardName, type UmlCard, type UmlLine } from "./uml-layout.js";

// Bind CSS custom properties from UML_CARD_METRICS so rendered box sizes stay aligned with ELK geometry.
const classifierMetricsStyle = {
  "--uml-classifier-head-height": `${UML_CARD_METRICS.classifierHeadHeight}px`,
  "--uml-sig-pad-y": `${UML_CARD_METRICS.classifierSigPadY}px`,
  "--uml-sig-pad-x": `${UML_CARD_METRICS.classifierSigPadX}px`,
  "--uml-sig-row-height": `${UML_CARD_METRICS.classifierSigRowHeight}px`,
  "--uml-status-width": `${UML_CARD_METRICS.operationStatusWidth}px`,
  "--uml-sig-gap": `${UML_CARD_METRICS.classifierSigGap}px`,
} as CSSProperties;

const dataTypeMetricsStyle = {
  "--uml-type-pad-y": `${UML_CARD_METRICS.typePadY}px`,
  "--uml-type-pad-x": `${UML_CARD_METRICS.typePadX}px`,
  "--uml-type-row-height": `${UML_CARD_METRICS.typeRowHeight}px`,
  "--uml-type-gap": `${UML_CARD_METRICS.typeGap}px`,
} as CSSProperties;

export type BoardNode = Node<{ card: UmlCard }, "umlCard">;
export type BoardEdge = Edge<{
  line: UmlLine;
  route: Route;
  labelBox: Rectangle | undefined;
  marker: string;
}, "umlLine">;

const surfaceCaption = "Public names declared in the contract. This is not an interface: the contract declares none. No signature is published.";

function ComponentIcon() {
  return <svg className="ak-uml-component-icon" viewBox="0 0 25 22" fill="none" aria-hidden="true">
    <path d="M8 3H23V20H8V17M8 12V10M8 6V3" />
    <rect x="3" y="6" width="9" height="4" />
    <rect x="3" y="12" width="9" height="5" />
  </svg>;
}

function Card({ data, selected, width = 0, height = 0 }: NodeProps<BoardNode>) {
  const { card } = data;
  const { kind } = card;
  const actions = useContext(CardActions);
  const name = cardName(card);
  if (kind === "layer") return <div className="ak-uml-layer" role="group" title={name} aria-label={`Declared layer ${name}`}>
    <span>Layer</span><strong>{name}</strong>
  </div>;
  if (kind === "interface-row") return <Handle type="source" position={Position.Bottom} isConnectable={false} />;
  if (kind === "entity") return <EntityCard entity={card.entity} members={card.members} />;
  if (kind === "joint") {
    const cx = width / 2;
    const cy = height / 2;
    return <>
      <Handle type="target" position={Position.Left} isConnectable={false} />
      <Handle type="source" position={Position.Right} isConnectable={false} />
      <button className="ak-uml-joint nodrag nopan" type="button" aria-label={`${name}, interface joint`}
        data-selected={selected} onClick={event => {
          event.stopPropagation();
          actions?.onSelectInterface?.(card.definition.id);
        }}>
        <strong>{name}</strong>
        <svg viewBox={`0 0 ${width} ${height}`} aria-hidden="true">
          {card.sockets.map(({ id, radius, angle, x, y }) => <g key={id} className="ak-uml-socket">
            <path d={`M0 ${y}H${x}`} />
            <path d={`M${cx} ${cy - radius}a${radius} ${radius} 0 0 0 0 ${radius * 2}`}
              transform={`rotate(${angle} ${cx} ${cy})`} />
          </g>)}
          {card.ball && <g className="ak-uml-ball">
            <path d={`M${cx + 11} ${cy}H${width}`} />
            <circle cx={cx} cy={cy} r="11" />
          </g>}
        </svg>
      </button>
    </>;
  }
  if (kind === "classifier") {
    return <div className="ak-uml-classifier" data-selected={selected} style={classifierMetricsStyle}>
      <Handle type="target" position={Position.Top} isConnectable={false} />
      <Handle type="source" position={Position.Bottom} isConnectable={false} />
      <button className="nodrag nopan" type="button" aria-label={`${name}, interface`} onClick={event => {
        event.stopPropagation();
        actions?.onSelectInterface?.(card.definition.id);
      }}>
        <span className="ak-uml-classifier-head"><span>«interface»</span><strong>{name}</strong>
          <span className="ak-uml-meta">
            <small className="ak-uml-origin" data-origin={card.definition.origin ?? "declared"}>
              {card.definition.origin ?? "declared"}{card.definition.proposal ? " · planned" : ""}
            </small>
            <small className="ak-uml-verification">{verificationLabel(card.definition.origin ?? "declared")}</small>
          </span></span>
        <span className="ak-uml-signatures">
          {card.operations.map((signature, index) => {
            const operation = card.definition.operations[index];
            return <span className="ak-uml-operation" key={operation.id}>
              <code>{signature}</code>
              {actions?.operationStatus?.(name, operation.name)}
            </span>;
          })}
          {(card.definition.uses ?? []).map(use => <span className="ak-uml-operation" key={use.type}>
            <code>{use.type}: {memberLabels(use).join(", ")}</code>
          </span>)}
          {card.omittedTypeCount > 0 && (
            <small className="ak-uml-types-note">
              {card.omittedTypeCount} exchanged data types · select interface to inspect
            </small>
          )}
        </span>
      </button>
    </div>;
  }
  if (kind === "type") {
    const help = typeKindExplanation(card.dataType.kind);
    const { caption, members } = typePresentation(card.dataType);
    return <div className="ak-uml-data-type" role="group" aria-label={`${name}, ${card.dataType.kind}`} style={dataTypeMetricsStyle}>
      <Handle type="target" position={Position.Top} isConnectable={false} />
      <span title={help?.summary}>«{card.dataType.kind}»</span><strong>{name}</strong><small>{caption}</small>
      {members.map(line => <code key={line} className="ak-uml-member">{line}</code>)}
    </div>;
  }
  const { item } = card;
  if (kind === "package") {
    return <div className="ak-uml-package" role="group" aria-label={`${name}, package`}>
      <span>{name}</span>
    </div>;
  }
  const responsibility = kind === "component" ? item.responsibilities?.[0] : undefined;
  const summary = responsibility ? conciseSummary(responsibility) : undefined;
  const role = kind === "surface" ? "public surface" : card.interfaceRole ?? kind;
  const drill = kind === "component" && item.has_children === true;
  return <div className="ak-uml-card" data-kind={kind} data-has-drill={drill || undefined}
    data-context={kind === "component" && card.context} data-selected={selected}
    role="group" tabIndex={0} aria-label={`${name}, ${kind === "surface" ? "public names" : role}`}
    onKeyDown={event => {
      if (event.key !== "Enter" || event.target !== event.currentTarget) return;
      event.preventDefault();
      actions?.onSelect?.(item.id);
    }}>
    <Handle type="target" position={Position.Left} isConnectable={false} />
    <Handle type="source" position={Position.Right} isConnectable={false} />
    <div className="ak-uml-card-head">
      <span>«{role}»</span>
      <strong title={name}>{name}</strong>
      {kind === "component" && <ComponentIcon />}
    </div>
    {summary && <p title={responsibility}>{summary}</p>}
    {drill && <button className="ak-uml-drill nodrag nopan" type="button" aria-label={`Open ${name}`}
      onClick={event => { event.stopPropagation(); actions?.onOpenComponent?.(item); }}
      onDoubleClick={event => event.stopPropagation()}>
      <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
        <path d="M3 13 13 3M4 3h9v9" fill="none" stroke="currentColor" strokeWidth="1.5" />
      </svg>
    </button>}
    {kind === "surface" && <div className="ak-uml-operations">
      {/* The UML views read a Target. Its public names are declared in the contract, never measured. */}
      <span className="ak-uml-meta ak-uml-meta-left">
        <small className="ak-uml-origin" data-origin="declared">declared</small>
        <small className="ak-uml-verification">{verificationLabel("declared")}</small>
      </span>
      {card.operations.map(({ identity, name: operation }) => <button key={identity} className="nodrag nopan"
        type="button" onClick={event => { event.stopPropagation(); actions?.onSelect?.(item.id); }}>+ {operation}</button>)}
      <small>{surfaceCaption}</small>
    </div>}
  </div>;
}

const arrowHead = "M1 1L11 6L1 11";

export function Markers({ id }: { id: string }) {
  return <svg className="ak-uml-definitions" width="0" height="0" aria-hidden="true">
    <defs>
      <marker id={`${id}-arrow`} viewBox="0 0 12 12" refX="11" refY="6" markerWidth="12" markerHeight="12"
        orient="auto" markerUnits="userSpaceOnUse"><path d={arrowHead} fill="none" stroke="#a8bcd7" /></marker>
      <marker id={`${id}-selected`} viewBox="0 0 12 12" refX="11" refY="6" markerWidth="12" markerHeight="12"
        orient="auto" markerUnits="userSpaceOnUse"><path d={arrowHead} fill="none" stroke="#e4b47e" /></marker>
      <marker id={`${id}-dependency`} viewBox="0 0 12 12" refX="11" refY="6" markerWidth="12" markerHeight="12"
        orient="auto" markerUnits="strokeWidth"><path d="M1 1L11 6L1 11" fill="none" stroke="#a088d3" /></marker>
      <marker id={`${id}-realization`} viewBox="0 0 12 12" refX="12" refY="6" markerWidth="12" markerHeight="12"
        orient="auto" markerUnits="strokeWidth"><path d="M0 0L12 6L0 12Z" fill="#192735" stroke="#a088d3" /></marker>
    </defs>
  </svg>;
}

function Line({ id, data, selected }: EdgeProps<BoardEdge>) {
  // The selected line stays about 2.5 px wide on screen, also when a large diagram is zoomed out.
  const selectedWidth = useStore(state => selected ? Math.max(2.2, 2.5 / state.transform[2]) : undefined);
  if (!data) return null;
  const { line, route, labelBox, marker } = data;
  const solid = line.kind === "provided" || line.kind === "socket";
  const declared = line.kind === "declared-dependency" || line.kind === "declared-realization";
  const head = line.kind === "declared-realization" ? "realization" : declared ? "dependency"
    : selected ? "selected" : "arrow";
  const markerEnd = solid || line.kind === "classifier-link" || line.kind === "surface-link" ? undefined : `url(#${marker}-${head})`;
  const path = route.map(section => section.map(({ x, y }, index) =>
    `${index ? "L" : "M"}${x},${y}`).join(" ")).join(" ");
  return <>
    <BaseEdge id={id} path={path} markerEnd={markerEnd} interactionWidth={16}
      style={{ strokeWidth: selectedWidth, ...(declared && { stroke: "#a088d3", strokeDasharray: "6 4" }) }}
      className={solid ? "ak-uml-connector" : undefined} />
    {labelBox && <g className="ak-uml-edge-label" aria-hidden="true">
      <rect {...labelBox} rx="3" />
      <text x={labelBox.x + labelBox.width / 2} y={labelBox.y + labelBox.height / 2}
        textAnchor="middle" dominantBaseline="central">{line.label}</text>
    </g>}
  </>;
}

export const boardNodeTypes = { umlCard: Card };
export const boardEdgeTypes = { umlLine: Line };

export function Legend({ dense }: { dense: boolean }) {
  return <ul className="ak-uml-legend" aria-label="UML legend">
    <li><svg width="26" height="12" viewBox="0 0 26 12" aria-hidden="true">
      <path d="M1 6H25" strokeDasharray={dense ? undefined : "4 3"} /><path d="M19 2L25 6L19 10" />
    </svg>{dense ? "Dependency (drawn solid on a large diagram)" : "Dependency → supplier"}</li>
    <li><svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M6 2L11 11H1Z" /></svg>
      Realization</li>
    <li><svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><rect x="1" y="2" width="10" height="8" /></svg>
      Context = outside scope</li>
  </ul>;
}
