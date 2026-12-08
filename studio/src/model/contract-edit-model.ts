// The typed edits that Studio sends to the one Contract Writer, and the answer of the Writer.
// Nothing here validates the Contract or writes it: the Writer refuses what is wrong, and Studio shows the refusal.

export type EditOutcome = "applied" | "refused" | "could_not_run" | "failed_after_write" | "unknown_outcome";
export type EditCause = "stale" | "invalid" | "unsafe" | "store" | "exists";

export const OUTCOMES: readonly EditOutcome[] = [
  "applied", "refused", "could_not_run", "failed_after_write", "unknown_outcome",
];
export const CAUSES: readonly EditCause[] = ["stale", "invalid", "unsafe", "store", "exists"];

// One typed operation of the Writer (native/contract/src/writer.rs). The Writer has no other operation.
export type ContractEdit =
  | { op: "add_component"; directory: string; id: string; responsibilities: readonly string[] }
  | { op: "add_responsibility" | "remove_responsibility"; component: string; text: string }
  | { op: "add_interface"; component: string; id: string; operation: OperationInput }
  | { op: "add_operation" | "set_operation"; component: string; interface: string; operation: OperationInput }
  | { op: "add_type"; component: string; data_type: DataTypeInput }
  | { op: "add_grant" | "set_grant"; component: string; grant: GrantInput }
  | { op: "add_forbidden_responsibility" | "remove_forbidden_responsibility"; component: string; text: string }
  | { op: "set_layer"; component: string; layer: string | null }
  | { op: "set_lifecycle"; component: string; lifecycle: "planned" | null }
  | { op: "remove_grant"; component: string; provider: string }
  | { op: "remove_interface"; component: string; id: string }
  | { op: "remove_operation"; component: string; interface: string; name: string }
  | { op: "remove_type"; component: string; name: string };

export interface OperationInput {
  name: string;
  binding?: string;
  signature?: { parameters: readonly { name: string; type: string }[]; returns: string };
  errors?: readonly string[];
}
export type DataTypeInput =
  | { kind: "opaque"; name: string }
  | { kind: "record"; name: string; fields: readonly { name: string; type: string }[] };
export interface GrantInput { component: string; rationale: string; through: readonly string[] }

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
export type WrittenOperation = OperationInput;

export interface NodeDocument {
  id: string;
  responsibilities?: readonly string[];
  forbidden_responsibilities?: readonly string[];
  layer?: string;
  lifecycle?: string;
  provides?: readonly { id: string; operations: readonly WrittenOperation[] }[];
  requires?: readonly { component: string; rationale?: string; through?: readonly string[] }[];
  types?: readonly { name: string; kind: string }[];
}

// "name: Type" per line. A line without a colon is kept whole as a name with no type, which the Writer refuses.
export function parseNamedTypes(text: string): { name: string; type: string }[] {
  return text.split("\n").map(line => line.trim()).filter(line => line !== "").map(line => {
    const at = line.indexOf(":");
    return at < 0 ? { name: line, type: "" } : { name: line.slice(0, at).trim(), type: line.slice(at + 1).trim() };
  });
}

export function operationInput(
  name: string, binding: string, parameters: string, returns: string, errors = "",
): OperationInput {
  const base: OperationInput = binding.trim() ? { name: name.trim(), binding: binding.trim() } : { name: name.trim() };
  // A half signature cannot be written: both keys or none.
  const signed = returns.trim() || parameters.trim()
    ? { ...base, signature: { parameters: parseNamedTypes(parameters), returns: returns.trim() } }
    : base;
  const kinds = errors.split("\n").map(line => line.trim()).filter(Boolean);
  return kinds.length ? { ...signed, errors: kinds } : signed;
}

// One line for the Changes view. It restates the edit, it does not predict the Contract.
export function describeEdit(edit: ContractEdit): string {
  switch (edit.op) {
    case "add_component": return `Add component ${edit.id} in ${edit.directory}`;
    case "add_responsibility": return `${edit.component}: add responsibility “${edit.text}”`;
    case "remove_responsibility": return `${edit.component}: remove responsibility “${edit.text}”`;
    case "add_interface": return `${edit.component}: add interface ${edit.id} with operation ${edit.operation.name}`;
    case "add_operation": return `${edit.component}: add operation ${edit.operation.name} to ${edit.interface}`;
    case "add_type": return `${edit.component}: add ${edit.data_type.kind} type ${edit.data_type.name}`;
    case "add_grant": return `${edit.component}: require ${edit.grant.component} through ${edit.grant.through.join(", ") || "types only"}`;
    case "set_grant": return `${edit.component}: change the dependency on ${edit.grant.component} to ${edit.grant.through.join(", ") || "types only"}`;
    case "remove_grant": return `${edit.component}: remove the dependency on ${edit.provider}`;
    case "add_forbidden_responsibility": return `${edit.component}: forbid “${edit.text}”`;
    case "remove_forbidden_responsibility": return `${edit.component}: allow again “${edit.text}”`;
    case "set_layer": return `${edit.component}: ${edit.layer === null ? "clear the layer" : `set the layer to ${edit.layer}`}`;
    case "set_lifecycle": return `${edit.component}: ${edit.lifecycle === null ? "mark as built" : "mark as planned"}`;
    case "set_operation": return `${edit.component}: change operation ${edit.operation.name} of ${edit.interface}`;
    case "remove_interface": return `${edit.component}: remove interface ${edit.id}`;
    case "remove_operation": return `${edit.component}: remove operation ${edit.name} of ${edit.interface}`;
    case "remove_type": return `${edit.component}: remove type ${edit.name}`;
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
export function lostAnswer(message: string): Refusal {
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

// The fields of the operation form for a written operation: the inverse of operationInput.
// One line for an operation as the Contract writes it: the typed inputs, the output and the errors.
export function describeOperation(operation: WrittenOperation): string {
  const inputs = (operation.signature?.parameters ?? []).map(item => `${item.name}: ${item.type}`).join(", ");
  const typed = operation.signature ? `(${inputs}) → ${operation.signature.returns}` : "(no signature written)";
  const errors = operation.errors?.length ? ` errors ${operation.errors.join(", ")}` : "";
  return `${operation.name}${typed}${errors}`;
}

export function operationFields(operation: WrittenOperation): {
  binding: string; parameters: string; returns: string; errors: string;
} {
  return {
    binding: operation.binding ?? "",
    parameters: (operation.signature?.parameters ?? []).map(item => `${item.name}: ${item.type}`).join("\n"),
    returns: operation.signature?.returns ?? "",
    errors: (operation.errors ?? []).join("\n"),
  };
}
