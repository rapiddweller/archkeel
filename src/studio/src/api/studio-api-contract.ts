import { CAUSES, OUTCOMES, type ContractEdit, type ContractTree, type EditAnswer, type DesignActivity, type WriterReceipt } from "../model/contract-edit-model.js";

import { isRecord, isStringList } from "./studio-api-records.js";

function nullableText(value: unknown): value is string | null {
  return value === null || typeof value === "string";
}

// The typed answer of the Writer. A wrong shape is refused, never repaired.
export function isEditAnswer(value: unknown): value is EditAnswer {
  return isRecord(value) && OUTCOMES.some(word => word === value.outcome) &&
    (value.cause === null || CAUSES.some(word => word === value.cause)) &&
    nullableText(value.revision) && nullableText(value.message) && value.authorized === false &&
    typeof value.read_revision_before_retry === "boolean" &&
    Array.isArray(value.files) && value.files.every(file => typeof file === "string");
}

function isTree(value: unknown): value is ContractTree {
  return isRecord(value) && typeof value.revision === "string" && isRecord(value.documents) &&
    Array.isArray(value.issues) && nullableText(value.architecture_revision) &&
    Object.values(value.documents).every(document => isRecord(document) && typeof document.id === "string");
}

// The node documents and the revision. A Contract that cannot be read comes back as the typed answer of the Writer.
export async function readContract(): Promise<ContractTree | EditAnswer> {
  const response = await fetch("/api/v1/contract", { cache: "no-store" });
  const value: unknown = await response.json();
  if (isTree(value)) return value;
  if (isEditAnswer(value)) return value;
  throw new Error("Invalid contract reply.");
}

// The server refused the request before the Writer ran: nothing was written.
export class EditRejected extends Error {}

// One typed edit with its base revision: one Writer call. Studio writes nothing itself.
export async function sendEdit(expectedRevision: string, edit: ContractEdit): Promise<EditAnswer> {
  const response = await fetch("/api/v1/contract/edit", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ expected_revision: expectedRevision, edit }),
    // A Writer that waits for a lock must not hold the page for ever: the caller then reads the disk.
    signal: AbortSignal.timeout(60_000),
  });
  const value: unknown = await response.json();
  if (response.ok && isEditAnswer(value)) return value;
  const reason = isRecord(value) && typeof value.error === "string" ? value.error : `HTTP ${response.status}`;
  if (!response.ok && !isEditAnswer(value)) throw new EditRejected(`Studio refused the edit before the Writer. ${reason}`);
  throw new Error("Invalid edit reply.");
}

/** A first contract: the measured folders as proposed components. Nothing in it is authorized. */
export interface DraftPlan {
  snapshot: string;
  components: { id: string; directory: string; modules: number | null }[];
  /** Folders with source files that the verdict of the draft does not read. */
  left_out: { directory: string; files: number; reason: string }[];
}

function isDraftPlan(value: unknown): value is DraftPlan {
  return isRecord(value) && typeof value.snapshot === "string" && Array.isArray(value.components) &&
    value.components.every(item => isRecord(item) && typeof item.id === "string" &&
      typeof item.directory === "string" && (item.modules === null || typeof item.modules === "number")) &&
    Array.isArray(value.left_out) && value.left_out.every(item => isRecord(item) && typeof item.directory === "string" &&
      typeof item.files === "number" && typeof item.reason === "string");
}

// Without `confirmed` the server only shows the plan. With the snapshot of a plan it writes that plan.
// `null` says that a contract exists, so there is nothing to draft.
export async function draftContract(confirmed = ""): Promise<DraftPlan | null> {
  const response = await fetch("/api/v1/contract/draft", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ confirm_snapshot: confirmed }),
  });
  const value: unknown = await response.json();
  if (response.ok && isDraftPlan(value)) return value;
  if (response.ok && isRecord(value) && value.cause === "exists") return null;
  const message = isRecord(value) ? value.message ?? value.error : null;
  throw new Error(typeof message === "string" ? message : "Invalid draft reply.");
}

// Scan the Contract on disk again, through the one scan path of the server. The old views stay historical until it ends.
export async function rescanViews(kind: "rescan" | "compiler-facts" = "rescan"): Promise<void> {
  const route = kind === "compiler-facts" ? "collect-compiler-facts" : "rescan";
  const response = await fetch(`/api/v1/contract/${route}`, { method: "POST" });
  const value: unknown = await response.json();
  if (response.ok) return;
  throw new Error(isRecord(value) && typeof value.error === "string" ? value.error : `HTTP ${response.status}`);
}

function isReceipt(value: unknown): value is WriterReceipt {
  return isRecord(value) && typeof value.client === "string" && typeof value.before === "string" &&
    typeof value.after === "string" && typeof value.operation === "string" && nullableText(value.component);
}

function isActivity(value: unknown): value is DesignActivity {
  return isRecord(value) && isStringList(value.connected) && Array.isArray(value.receipts) && value.receipts.every(isReceipt);
}

// A missing activity cache must never prevent revision checks.
export async function readContractRevision(): Promise<{ revision: string; architecture_revision: string | null; activity: DesignActivity | null }> {
  const response = await fetch("/api/v1/contract/revision", { cache: "no-store" });
  const value: unknown = await response.json();
  if (!response.ok || !isRecord(value) || typeof value.revision !== "string") throw new Error("Cannot check revision.");
  return { revision: value.revision, architecture_revision: typeof value.architecture_revision === "string" ? value.architecture_revision : null,
    activity: isActivity(value.activity) ? value.activity : null };
}
