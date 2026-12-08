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
  | { op: "add_operation"; component: string; interface: string; operation: OperationInput }
  | { op: "add_type"; component: string; data_type: DataTypeInput }
  | { op: "add_grant"; component: string; grant: GrantInput };

export interface OperationInput {
  name: string;
  binding?: string;
  signature?: { parameters: readonly { name: string; type: string }[]; returns: string };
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
}
export interface NodeDocument {
  id: string;
  responsibilities?: readonly string[];
  forbidden_responsibilities?: readonly string[];
  layer?: string;
  lifecycle?: string;
  provides?: readonly { id: string; operations: readonly { name: string }[] }[];
  requires?: readonly { component: string; through?: readonly string[] }[];
  types?: readonly { name: string; kind: string }[];
}

// "name: Type" per line. A line without a colon is kept whole as a name with no type, which the Writer refuses.
export function parseNamedTypes(text: string): { name: string; type: string }[] {
  return text.split("\n").map(line => line.trim()).filter(line => line !== "").map(line => {
    const at = line.indexOf(":");
    return at < 0 ? { name: line, type: "" } : { name: line.slice(0, at).trim(), type: line.slice(at + 1).trim() };
  });
}

export function operationInput(name: string, binding: string, parameters: string, returns: string): OperationInput {
  const base: OperationInput = binding.trim() ? { name: name.trim(), binding: binding.trim() } : { name: name.trim() };
  // A half signature cannot be written: both keys or none.
  return returns.trim() || parameters.trim()
    ? { ...base, signature: { parameters: parseNamedTypes(parameters), returns: returns.trim() } }
    : base;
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
  }
}

export type Refusal = { kind: "conflict" | "invalid" | "unsafe" | "failed" | "lost"; text: string; revision: string | null };

// What the person sees for an answer that did not apply. The words are the cause of the Writer; none is invented.
export function refusalOf(answer: EditAnswer): Refusal | null {
  if (answer.outcome === "applied") return null;
  const message = answer.message ?? "No reason was given.";
  if (answer.outcome === "refused") {
    switch (answer.cause) {
      case "stale": return { kind: "conflict", revision: answer.revision,
        text: "Another edit changed the Contract first. Nothing was written. Your pending edits are kept." };
      case "invalid": return { kind: "invalid", text: `The Contract would be invalid. ${message}`, revision: null };
      case "unsafe": return { kind: "unsafe", text: `The edit is not safe. ${message}`, revision: null };
      default: return { kind: "failed", text: `Refused (${answer.cause ?? "no cause"}). ${message}`, revision: null };
    }
  }
  if (answer.outcome === "could_not_run") return { kind: "failed", text: `The edit did not run. ${message}`, revision: null };
  return { kind: "lost", revision: null,
    text: `A write may have happened. Read the current revision before you retry. ${message}` };
}
