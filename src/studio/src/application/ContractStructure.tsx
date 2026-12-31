import { useEffect, useState } from "react";
import {
  describeGrantPermissions, describeOperation, mergeOperation, operationFields, dataTypeInput, setAliasBindings, type ContractEdit, type NodeDocument,
  offeredSelectors, type WrittenOperation,
} from "../model/contract-edit-model.js";
import { typeKindExplanation } from "../model/studio-model.js";
import { Choose, Field } from "./ContractFields.js";
import { memberLabels } from "../model/review-model.js";

interface Props { component: string; document: NodeDocument; ids: readonly string[]; all: readonly NodeDocument[];
  stage(edit: ContractEdit): void }

// Interfaces, operations and data types of one component. Each button stages one typed edit; the Writer decides.
export function InterfaceEditor({ component, document, all, stage, enforcement }: Pick<Props, "component" | "document" | "all" | "stage"> & { enforcement: string }) {
  const [face, setFace] = useState("");
  const [newFace, setNewFace] = useState("");
  const [name, setName] = useState("");
  const [binding, setBinding] = useState("");
  const [parameters, setParameters] = useState("");
  const [returns, setReturns] = useState("");
  const [errors, setErrors] = useState("");
  const [memberFace, setMemberFace] = useState("");
  const [memberNewFace, setMemberNewFace] = useState("");
  const [memberDraft, setMemberDraft] = useState<{
    component: string; interface: string; baseline: string; text: string;
  } | null>(null);
  // The written operation that is being changed. The change starts from this complete record.
  const [base, setBase] = useState<WrittenOperation | null>(null);
  const form = base ? operationFields(base) : null;
  const [typeKind, setTypeKind] = useState<Parameters<typeof dataTypeInput>[0]>("opaque");
  const [typeName, setTypeName] = useState("");
  const [typeFields, setTypeFields] = useState("");
  const faces = document.provides ?? [];
  const affected = all.filter(candidate => candidate.requires?.some(grant =>
    grant.component === component && grant.lifecycle !== "planned" && grant.through?.includes(face)));
  const planned = all.filter(candidate => candidate.requires?.some(grant =>
    grant.component === component && grant.lifecycle === "planned" && grant.through?.includes(face)));
  const memberTarget = memberFace || memberNewFace.trim();
  const memberInterface = faces.find(entry => entry.id === memberTarget);
  const memberBaseline = JSON.stringify(memberInterface ?? null);
  const memberCurrent = memberDraft !== null && memberDraft.component === component &&
    memberDraft.interface === memberTarget && memberDraft.baseline === memberBaseline;
  const memberLines = (memberDraft?.text ?? "").split("\n").map(line => line.trim()).filter(Boolean);
  const memberRows = memberLines.map(line => {
    const parts = line.split(":");
    const members = (parts[1] ?? "").split(",").map(value => value.trim()).filter(Boolean);
    const projection = members[0] === "*";
    return { type: parts[0].trim(), members: projection ? members.slice(1) : members, projection,
      valid: parts.length === 2 && parts[0].trim().length > 0 &&
        (parts[1].trim() === "" || parts[1].split(",").every(value => value.trim().length > 0)) };
  });
  const memberAffected = all.filter(candidate => candidate.requires?.some(grant =>
    grant.component === component && grant.lifecycle !== "planned" && grant.through?.includes(memberTarget)));
  const operation = () => mergeOperation({ name: name.trim() }, { binding, parameters, returns, errors });
  // Switching component clears the edited operation so a prior component's base is never reused.
  useEffect(() => {
    setTypeName("");
    setTypeFields("");
    setFace("");
    setNewFace("");
    setName("");
    setBinding("");
    setParameters("");
    setReturns("");
    setErrors("");
    setBase(null);
    setMemberFace("");
    setMemberNewFace("");
    setMemberDraft(null);
  }, [component]);
  // Clear a stale base when the operation was removed or changed on disk by a save or reload.
  useEffect(() => {
    if (base === null) return;
    const current = (document.provides ?? []).find(entry => entry.id === face)?.operations.find(op => op.name === base.name);
    if (!current || JSON.stringify(current) !== JSON.stringify(base)) setBase(null);
  }, [document, face, base]);
  return <>
    <h3>Interfaces</h3>
    <ul id="ce-interfaces">{faces.map(entry => <li key={entry.id}>{entry.id}:{" "}
      {entry.operations.map(op => <span key={op.name} className="ce-operation">{describeOperation(op)}{" "}
        {op.signature ? <small className="ce-note"> Declared in the contract. Measured: not measured (the frame carries no measured
          signature). Enforced: {enforcement}{" "}</small> : null}
        <button type="button" onClick={() => { const next = operationFields(op); setFace(entry.id); setName(op.name);
          setBinding(next.binding); setParameters(next.parameters); setReturns(next.returns); setErrors(next.errors);
          setBase(op); }}>
          Edit {op.name}</button>{" "}
        <button type="button" onClick={() => stage({ op: "remove_operation", component, interface: entry.id, name: op.name })}>
          Remove {op.name}</button>{" "}</span>)}
      {(entry.uses ?? []).map(use => <span key={use.type}> {use.type}: {memberLabels(use).join(", ")} </span>)}
      <button type="button" onClick={() => stage({ op: "remove_interface", component, id: entry.id })}>
        Remove interface {entry.id}</button></li>)}</ul>
    {faces.length === 0 ? <p className="ce-note">No interface: this component publishes no operation to a consumer.</p> : null}
    <Choose id="ce-if-select" label="Interface" value={face} options={faces.map(entry => entry.id)}
      onChange={next => { setFace(next); setBase(null); }} />
    {face && affected.length > 0 ? <p className="ce-note" id="ce-op-affected">
      New active operations in {face} are granted to: {affected.map(entry => entry.id).join(", ")}.
    </p> : null}
    {face && planned.length > 0 ? <p className="ce-note" id="ce-op-planned">
      Planned grants for {face}: {planned.map(entry => entry.id).join(", ")}. These grants are not active.
    </p> : null}
    <Field id="ce-if-id" label="New interface id (to add an interface)" value={newFace} onChange={setNewFace} />
    {form ? <p id="ce-op-kept" className="ce-note">Changing {base?.name}: every property that is not edited here is kept as written
      {form.kept.length ? ` (kept, not editable: ${form.kept.join(", ")})` : ""}.{" "}
      <button type="button" id="ce-op-new" onClick={() => setBase(null)}>Write a new operation instead</button></p> : null}
    <Field id="ce-op-name" label="Operation name" value={name} onChange={setName} readOnly={base !== null} />
    <Field id="ce-op-binding" label="Binding (module:item, optional)" value={binding} onChange={setBinding} />
    <Field id="ce-op-params" label="Inputs (name: Type per line)" value={parameters} onChange={setParameters} multiline
      readOnly={form !== null && !form.editable.parameters} />
    <Field id="ce-op-returns" label="Output (a type)" value={returns} onChange={setReturns}
      readOnly={form !== null && !form.editable.returns} />
    <Field id="ce-op-errors" label="Errors (a type per line)" value={errors} onChange={setErrors} multiline
      readOnly={form !== null && !form.editable.errors} />
    <button type="button" id="ce-op-add" disabled={!faces.some(entry => entry.id === face)}
      onClick={() => { stage({ op: "add_operation", component, interface: face, operation: operation() }); setBase(null); }}>
      Add operation to the interface</button>{" "}
    <button type="button" id="ce-op-set" disabled={base === null || !faces.some(entry => entry.id === face)}
      onClick={() => base && stage({ op: "set_operation", component, interface: face,
        operation: mergeOperation(base, { binding, parameters, returns, errors }) })}>
      Change the operation of this name (inputs, output, errors, binding)</button>{" "}
    <button type="button" id="ce-if-add"
      onClick={() => { stage({ op: "add_interface", component, id: newFace.trim(), operation: operation() }); setBase(null); }}>
      Add new interface with this operation</button>

    <h3>Interface type members</h3>
    <Choose id="ce-members-interface" label="Existing interface" value={memberFace} options={faces.map(entry => entry.id)}
      onChange={setMemberFace} />
    {!memberFace ? <Field id="ce-members-new-interface" label="New interface id" value={memberNewFace}
      onChange={setMemberNewFace} /> : null}
    <button type="button" id="ce-members-load" disabled={!memberTarget}
      onClick={() => setMemberDraft({
        component, interface: memberTarget, baseline: memberBaseline,
        text: (memberInterface?.uses ?? []).map(use =>
          `${use.type}: ${[...(use.projection ? ["*"] : []), ...use.members ?? []].join(", ")}`).join("\n"),
      })}>Load members</button>
    {memberDraft && !memberCurrent ? <p role="status">The interface or component changed. Load members again.</p> : null}
    {memberCurrent && memberDraft ? <>
      <Field id="ce-members-uses" label="Members (type: member, member per line)" value={memberDraft.text}
        onChange={text => setMemberDraft({ ...memberDraft, text })} multiline />
      <p className="ce-note">Use * first for all current and future public fields of a projected record. List methods separately.
        An empty list removes all member groups. The Writer keeps existing operations.</p>
      {memberAffected.length ? <p className="ce-note" id="ce-members-affected">
        Changes affect active whole-interface grants to: {memberAffected.map(entry => entry.id).join(", ")}.
      </p> : null}
      <button type="button" id="ce-members-set"
        disabled={memberRows.some(row => !row.valid) || (!memberInterface && memberRows.length === 0)}
        onClick={() => stage({ op: "set_interface_members", component, interface: memberTarget,
          uses: memberRows.map(({ type, members, projection }) => projection
            ? { type, projection: true, ...(members.length ? { members } : {}) } : { type, members }) })}>
        Stage interface members</button>
    </> : null}

    <h3>Data types</h3>
    <ul id="ce-types">{(document.types ?? []).map(type => {
      const help = typeKindExplanation(type.kind);
      return <li key={type.name}>{type.name}{" "}
        <span title={help?.summary}>({help?.title ?? type.kind})</span>{" "}
        <code>{type.reference ?? type.binding}</code>{" "}
        {type.projection && <span>Public fields · transport: {type.projection.join(", ") || "none"}</span>}
        {type.open_fields && <span>Selected fields only</span>}
        <button type="button" onClick={() => stage({ op: "remove_type", component, name: type.name })}>
          Remove {type.name}</button></li>;
    })}</ul>
    <Choose id="ce-type-kind" label="Kind" value={typeKind} options={["opaque", "record", "alias", "external"]}
      onChange={next => {
        if (next === "opaque" || next === "record" || next === "alias" || next === "external") {
          setTypeKind(next);
          setTypeFields("");
        }
      }} />
    <p id="ce-type-kind-help" className="ce-note" title={typeKindExplanation(typeKind)?.summary}>
      <strong>{typeKindExplanation(typeKind)?.title ?? typeKind}:</strong> {typeKindExplanation(typeKind)?.summary}
    </p>
    <Field id="ce-type-name" label="Type name" value={typeName} onChange={setTypeName} />
    {typeKind === "record" ? <Field id="ce-type-fields" label="Fields (name: Type per line)" value={typeFields}
      onChange={setTypeFields} multiline /> : null}
    {typeKind === "alias" || typeKind === "external" ? <Field id="ce-type-identity"
      label={typeKind === "alias" ? "Alias binding (module:Name)" : "External reference (module:Name)"}
      value={typeFields} onChange={setTypeFields} /> : null}
    <button type="button" id="ce-type-add" onClick={() => stage({
      op: "add_type", component, data_type: dataTypeInput(typeKind, typeName, typeFields),
    })}>
      Add data type</button>
  </>;
}

// The declared dependencies of one component. An observed dependency is a fact, not an authorization.
export function DependencyEditor({ component, document, ids, all, stage }: Props) {
  const [provider, setProvider] = useState("");
  const [rationale, setRationale] = useState("");
  const [through, setThrough] = useState<readonly string[]>([]);
  const [selectedAliases, setSelectedAliases] = useState<readonly string[] | null>(null);
  const target = all.find(candidate => candidate.id === provider);
  const aliases = target?.types?.filter(type => type.kind === "alias").map(type => type.name) ?? [];
  const offered = offeredSelectors(target);
  const declared = (document.requires ?? []).find(need => need.component === provider);
  const original = { ...declared, component: provider, rationale, through };
  const grant = selectedAliases === null ? original : setAliasBindings(original, aliases, selectedAliases);
  return <>
    <h3>Dependencies</h3>
    <p className="ce-note">Declared dependencies only. An observed dependency is not authorized by this list.</p>
    <ul id="ce-requires">{(document.requires ?? []).map(need => <li key={need.component}>
      {need.component} through {describeGrantPermissions(need)}: {need.rationale ?? "no reason"}{" "}
      {need.lifecycle === "planned" ? "(planned, not active) " : null}
      <button type="button" onClick={() => { setProvider(need.component); setRationale(need.rationale ?? "");
        setThrough(need.through ?? []); setSelectedAliases(null); }}>Edit {need.component}</button>{" "}
      <button type="button" onClick={() => stage({ op: "remove_grant", component, provider: need.component })}>
        Remove {need.component}</button></li>)}</ul>
    <Choose id="ce-grant-provider" label="Provider" value={provider} options={ids.filter(id => id !== component)}
      onChange={next => {
        const existing = document.requires?.find(need => need.component === next);
        setProvider(next);
        setThrough(existing?.through ?? []);
        setRationale(existing?.rationale ?? "");
        setSelectedAliases(null);
      }} />
    <label className="ce-field">Interfaces and operations granted
      <span className="ce-note">Whole interfaces include future active operations.</span>
      <span className="ce-note">Select operations separately to keep them when you remove a whole interface.</span>
      <select id="ce-grant-through" multiple value={[...through]}
        onChange={event => setThrough([...event.currentTarget.selectedOptions].map(option => option.value))}>
        {[...offered, ...through.filter(entry => !offered.includes(entry))].map(operation =>
          <option key={operation} value={operation}>{operation}</option>)}</select></label>
    {target?.provides?.filter(face => through.includes(face.id)).flatMap(face =>
      (face.uses ?? []).map(use => <p className="ce-note" key={`${face.id}:${use.type}`}>
        {face.id} includes {use.type}: {memberLabels(use).join(", ")}.
      </p>))}
    {aliases.length > 0 && <label className="ce-field">Alias bindings
      <select id="ce-grant-aliases" multiple value={grant.uses?.map(entry => entry.type) ?? []}
        onChange={event => setSelectedAliases([...event.currentTarget.selectedOptions].map(option => option.value))}>
        {aliases.map(alias => <option key={alias} value={alias}>{alias}</option>)}</select></label>}
    <Field id="ce-grant-rationale" label="Reason" value={rationale} onChange={setRationale} />
    <button type="button" id="ce-grant-add" disabled={declared !== undefined} onClick={() => stage({ op: "add_grant", component, grant })}>
      Add dependency</button>{" "}
    <button type="button" id="ce-grant-set" disabled={!declared} onClick={() => stage({ op: "set_grant", component, grant })}>
      Change dependency</button>
  </>;
}
