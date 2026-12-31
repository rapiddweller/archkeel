import type { JsonValue } from "./studio-model.js";
import type { WriterEdit } from "./writer-edit.js";
import { memberLabels, type MemberUse } from "./review-model.js";

// The typed edits that Studio sends to the one Contract Writer, and the answer of the Writer.
// Nothing here validates the Contract or writes it: the Writer refuses what is wrong, and Studio shows the refusal.

export type EditOutcome = "applied" | "refused" | "could_not_run" | "failed_after_write" | "unknown_outcome";
export type EditCause = "stale" | "invalid" | "unsafe" | "store" | "exists";

export const OUTCOMES: readonly EditOutcome[] = [
  "applied", "refused", "could_not_run", "failed_after_write", "unknown_outcome",
];
export const CAUSES: readonly EditCause[] = ["stale", "invalid", "unsafe", "store", "exists"];

// The form supplies explicit nulls to clear optional fields. It edits an existing
// draft and does not author rules, propose window classes or replace a type.
type Position = { id: string; x: number; y: number };
export type ContractEdit = Exclude<
  WriterEdit<OperationInput, DataTypeInput, GrantInput, never, Position, never, MemberUse>,
  { op: "init_contract" | "set_type" | "add_rule" | "set_rule" | "remove_rule" | "add_window_class" }
>;

// An operation as the Contract writes it. Every key is kept, also the ones that Studio does not edit
// (`async`, `lifecycle`, an `omittable` flag of a parameter, a type that is not a plain name).
export type { JsonValue };
export type WrittenOperation = { name: string } & { [key: string]: JsonValue };
export type OperationInput = WrittenOperation;
type DataTypeInput =
  | { kind: "alias"; name: string; binding: string }
  | { kind: "external"; name: string; reference: string }
  | { kind: "opaque"; name: string }
  | { kind: "record"; name: string; fields: readonly { name: string; type: string }[] };
type GrantPermissions = {
  through?: readonly string[];
  constants?: readonly string[];
  lifecycle?: "planned";
  types?: readonly string[];
  uses?: readonly MemberUse[];
};
export interface GrantInput extends GrantPermissions { component: string; rationale: string; through: readonly string[] }

// The answer of the Writer, as the command line and MCP show it.
export interface EditAnswer {
  outcome: EditOutcome;
  cause: EditCause | null;
  revision: string | null;
  files: readonly string[];
  message: string | null;
  authorized: false;
  read_revision_before_retry: boolean;
}

// The Contract as it is written: node documents by file, and the revision that the next edit must carry.
export interface ContractTree {
  revision: string;
  documents: Readonly<Record<string, NodeDocument>>;
  // What the Core reports about the Contract that is on disk (an unresolved reference, a schema problem).
  issues: readonly unknown[];
  // The revision of the tree without its layout part, as the Core publishes it: what a frame names as evaluated.
  architecture_revision: string | null;
}
export type NodeDocument = {
  id: string;
  responsibilities?: readonly string[];
  forbidden_responsibilities?: readonly string[];
  layer?: string;
  lifecycle?: string;
  provides?: readonly { id: string; operations: readonly WrittenOperation[]; uses?: readonly MemberUse[] }[];
  requires?: readonly (GrantPermissions & { component: string; rationale?: string })[];
  types?: readonly { name: string; kind: string; binding?: string; reference?: string; open_fields?: true; projection?: readonly string[] }[];
};

export function offeredSelectors(document: NodeDocument | undefined): readonly string[] {
  return document?.provides?.flatMap(face => [
    ...(face.operations.length || face.uses?.length ? [face.id] : []),
    ...face.operations.map(operation => `${face.id}.${operation.name}`),
  ]) ?? [];
}

// "name: Type" per line. A line without a colon is kept whole as a name with no type, which the Writer refuses.
export function parseNamedTypes(text: string): { name: string; type: string }[] {
  return text.split("\n").map(line => line.trim()).filter(line => line !== "").map(line => {
    const at = line.indexOf(":");
    return at < 0 ? { name: line, type: "" } : { name: line.slice(0, at).trim(), type: line.slice(at + 1).trim() };
  });
}

export function dataTypeInput(kind: DataTypeInput["kind"], name: string, value: string): DataTypeInput {
  switch (kind) {
    case "alias": return { kind, name: name.trim(), binding: value.trim() };
    case "external": return { kind, name: name.trim(), reference: value.trim() };
    case "record": return { kind, name: name.trim(), fields: parseNamedTypes(value) };
    case "opaque": return { kind, name: name.trim() };
  }
}

// Edit only the alias entries. A grant can also contain members of other types.
export function setAliasBindings(grant: GrantInput, offered: readonly string[], selected: readonly string[]): GrantInput {
  const { uses = [], ...rest } = grant;
  const kept = uses.filter(entry => !offered.includes(entry.type));
  const next = [...kept, ...selected.map(type => ({ type, members: [] }))];
  return next.length ? { ...rest, uses: next } : rest;
}

export function describeGrantPermissions(grant: GrantPermissions): string {
  const operations = grant.through?.join(", ");
  const constants = grant.constants?.join(", ");
  const types = grant.types?.join(", ");
  const uses = grant.uses?.map(entry => {
    const labels = memberLabels(entry);
    return labels.length ? `${entry.type} (${labels.join(", ")})` : entry.type;
  }).join(", ");
  return [operations, constants && `constants ${constants}`, types && `transport only (no field rights): ${types}`,
    uses && `explicit uses: ${uses}`].filter(Boolean).join(" · ") || "no operations listed";
}

// One line for the Changes view. It restates the edit, it does not predict the Contract.
export function describeEdit(edit: ContractEdit): string {
  switch (edit.op) {
    case "add_component": return `Add component ${edit.id} in ${edit.directory}`;
    case "add_responsibility": return `${edit.component}: add responsibility “${edit.text}”`;
    case "remove_responsibility": return `${edit.component}: remove responsibility “${edit.text}”`;
    case "add_interface": return `${edit.component}: add interface ${edit.id} with operation ${edit.operation.name}`;
    case "set_interface_members": return `${edit.component}: set member groups of ${edit.interface} (${edit.uses.length})`;
    case "add_operation": return `${edit.component}: add operation ${edit.operation.name} to ${edit.interface}`;
    case "add_type": {
      const type = edit.data_type;
      const identity = type.kind === "alias" ? type.binding : type.kind === "external" ? type.reference : null;
      return `${edit.component}: add ${type.kind} type ${type.name}${identity ? ` · ${identity}` : ""}`;
    }
    case "add_grant": return `${edit.component}: require ${edit.grant.component} through ${describeGrantPermissions(edit.grant)}`;
    case "set_grant": return `${edit.component}: change the dependency on ${edit.grant.component} to ${describeGrantPermissions(edit.grant)}`;
    case "remove_grant": return `${edit.component}: remove the dependency on ${edit.provider}`;
    case "add_forbidden_responsibility": return `${edit.component}: forbid “${edit.text}”`;
    case "remove_forbidden_responsibility": return `${edit.component}: allow again “${edit.text}”`;
    case "set_layer": return `${edit.component}: ${edit.layer === null ? "clear the layer" : `set the layer to ${edit.layer}`}`;
    case "set_lifecycle": return `${edit.component}: ${edit.lifecycle === null ? "mark as built" : "mark as planned"}`;
    case "set_operation": return `${edit.component}: change operation ${edit.operation.name} of ${edit.interface}`;
    case "remove_interface": return `${edit.component}: remove interface ${edit.id}`;
    case "remove_operation": return `${edit.component}: remove operation ${edit.name} of ${edit.interface}`;
    case "remove_type": return `${edit.component}: remove type ${edit.name}`;
    case "set_layout": return `Save diagram layout (${edit.positions.length} positions)`;
  }
}

export type Refusal = {
  kind: "conflict" | "invalid" | "unsafe" | "failed" | "lost"; text: string; revision: string | null;
};

// What the person sees for an answer that did not apply. The words are the cause of the Writer; none is invented.
// A refusal and a failure before the write say "Not saved": the Writer states that no Contract content changed.
export function refusalOf(answer: EditAnswer): Refusal | null {
  if (answer.outcome === "applied") return null;
  const message = answer.message ?? "No reason was given.";
  if (answer.outcome === "refused") {
    switch (answer.cause) {
      case "stale": return { kind: "conflict", revision: answer.revision,
        text: "Not saved. Another edit changed the Contract first. Nothing was written. Your pending edits are kept." };
      case "invalid": return { kind: "invalid", text: `Not saved. The Contract would be invalid. ${message}`, revision: null };
      case "unsafe": return { kind: "unsafe", text: `Not saved. The edit is not safe. ${message}`, revision: null };
      default: return { kind: "failed", text: `Not saved. Refused (${answer.cause ?? "no cause"}). ${message}`, revision: null };
    }
  }
  if (answer.outcome === "could_not_run") {
    return { kind: "failed", text: `Not saved. The edit did not run, so nothing was written. ${message}`, revision: null };
  }
  return lostAnswer(message);
}

// The answer is lost or says that a write may have happened. Nothing is claimed until the revision is read again.
function lostAnswer(message: string): Refusal {
  return { kind: "lost", revision: null,
    text: `Unknown whether the edit was saved. The answer was lost. Reading the Contract again… ${message}` };
}

// The text after the revision on disk was read again, compared with the revision that the edit carried.
export function afterLostAnswer(sent: string, now: string | null): Refusal {
  if (now === null) {
    return { kind: "lost", revision: null,
      text: "Unknown whether the edit was saved, and the Contract cannot be read now. The edit stays pending. Retry the read." };
  }
  return now === sent
    ? { kind: "failed", revision: now,
      text: `Not saved. The answer was lost, and the Contract on disk is unchanged (revision ${now.slice(0, 12)}). The edit stays pending.` }
    : { kind: "lost", revision: now,
      text: `Unknown whether this edit was saved. The answer was lost, and the Contract on disk changed (revision ${sent.slice(0, 12)} to ${now.slice(0, 12)}). Check the files and the Changes tab. The edit stays pending until you discard it.` };
}

// The state of the editor, in words. Each is read from what the Writer answered or from the draft: none is guessed.
export type EditState = "loaded" | "unsaved" | "saving" | "saved" | "conflict" | "invalid" | "failed" | "unknown";

export function editState(input: {
  busy: boolean; pending: number; refusal: Refusal | null; savedSinceLoad: boolean;
}): EditState {
  if (input.busy) return "saving";
  if (input.refusal) {
    return input.refusal.kind === "conflict" ? "conflict" : input.refusal.kind === "lost" ? "unknown"
      : input.refusal.kind === "invalid" || input.refusal.kind === "unsafe" ? "invalid" : "failed";
  }
  if (input.pending > 0) return "unsaved";
  return input.savedSinceLoad ? "saved" : "loaded";
}

// The fields of the operation form for a written operation.
function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function parametersOf(operation: WrittenOperation): Record<string, unknown>[] {
  const signature = operation.signature;
  return isRecord(signature) && Array.isArray(signature.parameters) ? signature.parameters.filter(isRecord) : [];
}

const shown = (value: unknown) => typeof value === "string" ? value : JSON.stringify(value);

// One line for an operation as the Contract writes it: the typed inputs, the output and the errors.
export function describeOperation(operation: WrittenOperation): string {
  const signature = isRecord(operation.signature) ? operation.signature : null;
  const inputs = parametersOf(operation)
    .map(item => `${String(item.name)}${item.omittable === true ? "?" : ""}: ${shown(item.type)}`).join(", ");
  const typed = signature ? `(${inputs}) → ${shown(signature.returns)}` : "(no signature written)";
  const errors = Array.isArray(operation.errors) && operation.errors.length
    ? ` errors ${operation.errors.map(shown).join(", ")}` : "";
  return `${operation.name}${operation.async === true ? " async" : ""}${typed}${errors}`;
}

export interface OperationForm {
  binding: string; parameters: string; returns: string; errors: string;
  // A part that is not a plain list of names and types is shown and not editable: it is kept as written.
  editable: { parameters: boolean; returns: boolean; errors: boolean };
  // What the editor keeps and does not edit: a key of the operation or a flag of a parameter.
  kept: string[];
}

// The editor starts from the full record.
export function operationFields(operation: WrittenOperation): OperationForm {
  const signature = isRecord(operation.signature) ? operation.signature : null;
  const parameters = parametersOf(operation);
  const errors = Array.isArray(operation.errors) ? operation.errors : [];
  const editable = {
    parameters: parameters.every(item => typeof item.name === "string" && typeof item.type === "string"),
    returns: signature === null || typeof signature.returns === "string",
    errors: errors.every(item => typeof item === "string"),
  };
  const known = new Set(["name", "binding", "signature", "errors"]);
  const kept = Object.keys(operation).filter(key => !known.has(key))
    .concat(parameters.flatMap(item => Object.keys(item).filter(key => key !== "name" && key !== "type")
      .map(key => `${key} of ${String(item.name)}`)))
    .concat(signature ? Object.keys(signature).filter(key => key !== "parameters" && key !== "returns") : []);
  return {
    binding: typeof operation.binding === "string" ? operation.binding : "",
    parameters: editable.parameters ? parameters.map(item => `${String(item.name)}: ${String(item.type)}`).join("\n") : "",
    returns: editable.returns && signature ? String(signature.returns ?? "") : "",
    errors: editable.errors ? errors.map(String).join("\n") : "",
    editable, kept,
  };
}

// Read-modify-write of the complete record: the written operation with only the edited parts replaced. A key that
// the form does not own stays as it was; a parameter that keeps its name keeps its other flags.
export function mergeOperation(
  base: WrittenOperation,
  form: { binding: string; parameters: string; returns: string; errors: string },
): WrittenOperation {
  const next = { ...base };
  if (form.binding.trim()) next.binding = form.binding.trim(); else delete next.binding;
  const fields = operationFields(base);
  const signature = isRecord(base.signature) ? { ...base.signature } : null;
  if (fields.editable.parameters || fields.editable.returns) {
    const written = parametersOf(base);
    const parameters = fields.editable.parameters
      ? parseNamedTypes(form.parameters).map(item => {
        const old = written.find(entry => entry.name === item.name);
        return old ? { ...old, type: item.type } : item;
      })
      : signature?.parameters;
    const returns = fields.editable.returns ? form.returns.trim() : signature?.returns;
    if (signature !== null || form.parameters.trim() || form.returns.trim()) {
      next.signature = { ...signature, ...(parameters === undefined ? {} : { parameters }),
        ...(returns === undefined ? {} : { returns }) };
    }
  }
  if (fields.editable.errors) {
    const kinds = form.errors.split("\n").map(line => line.trim()).filter(Boolean);
    if (kinds.length) next.errors = kinds; else delete next.errors;
  }
  return next;
}

export interface WriterReceipt {
  client: string;
  before: string;
  after: string;
  operation: string;
  component: string | null;
}

export interface DesignActivity {
  connected: readonly string[];
  receipts: readonly WriterReceipt[];
}
