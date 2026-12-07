import { useContext } from "react";
import { Handle, Position } from "@xyflow/react";
import type { DeclaredEntity } from "../model/studio-model.js";
import { CardActions } from "./board-actions.js";

function signature(member: DeclaredEntity) {
  if (member.signature === null) return " · signature: null";
  if (member.signature === undefined) return " · signature not declared";
  const parameters = member.signature.parameters?.map((parameter) =>
    `${parameter.name}: ${parameter.annotation === null ? "null" : parameter.annotation ?? "type not declared"}`
  ).join(", ") ?? "parameters not declared";
  const returns = member.signature.returns === null ? "null" : member.signature.returns ?? "return not declared";
  return `(${parameters}): ${returns}`;
}

const visibility = new Map([
  ["public", "+ "], ["private", "- "], ["protected", "# "], ["package", "~ "],
]);
function memberVisibility(member: DeclaredEntity) {
  if (member.visibility === null) return "visibility: null ";
  const kind = member.visibility?.kind;
  if (kind === undefined) return "visibility not declared ";
  if (kind === null) return "visibility kind: null ";
  return visibility.get(kind) ?? `visibility: ${kind} `;
}

function annotation(member: DeclaredEntity) {
  return member.annotation === null ? "null" : member.annotation ?? "type not declared";
}

// A declared classifier with its attributes, operations and literals, as the contract states them.
export function EntityCard({ entity, members }: { entity: DeclaredEntity; members: readonly DeclaredEntity[] }) {
  const inspect = useContext(CardActions)?.onInspectEntity;
  const sections = [
    { title: "Attributes", entries: members.filter((member) => member.kind === "attribute") },
    { title: "Operations", entries: members.filter((member) => member.kind === "method") },
    { title: "Literals", entries: members.filter((member) => member.kind === "enum_literal") },
  ];
  return <div className="ak-wb-uml-card" data-uml-kind={entity.kind}>
    <Handle type="target" position={Position.Left} isConnectable={false} />
    <Handle type="source" position={Position.Right} isConnectable={false} />
    <button className="ak-wb-uml-head nodrag" type="button" onClick={() => inspect?.(entity)}>
      <span className="ak-wb-stereotype">«{entity.kind}»</span>
      <strong>{entity.qualified_name.split(".").at(-1)}</strong>
    </button>
    {entity.kind === "type_alias" && <div className="ak-wb-uml-compartment">Type: {annotation(entity)}</div>}
    {sections.filter(({ entries }) => entries.length > 0).map(({ title, entries }) =>
      <section key={title} className="ak-wb-uml-compartment">
        <h3>{title}</h3>
        {entries.map((member) => <button key={member.id} className="ak-wb-uml-member nodrag" type="button"
          onClick={() => inspect?.(member)}>
          {memberVisibility(member)}{member.qualified_name.split(".").at(-1)}
          {member.kind === "attribute" && `: ${annotation(member)}`}
          {member.kind === "method" && signature(member)}
        </button>)}
      </section>)}
  </div>;
}
