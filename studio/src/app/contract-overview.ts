import type { ContractNodeView, JsonValue } from "../design/contracts.js";
import { fetchScopedOverview } from "../studio-api.js";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isJson(value: unknown): value is JsonValue {
  return value === null || typeof value === "string" || typeof value === "boolean" ||
    (typeof value === "number" && Number.isFinite(value)) ||
    (Array.isArray(value) && value.every(isJson)) ||
    (isRecord(value) && Object.values(value).every(isJson));
}

// Studio reads marker 6 only (S1). The document is the whole file, under `contract_document`.
const MARKER = "archkeel-contract-6";

export async function fetchContractNode(
  id: string, snapshot: string, revision: string | undefined,
): Promise<ContractNodeView> {
  const value = await fetchScopedOverview(id);
  if (!isRecord(value) || value.snapshot !== snapshot || !isRecord(value.artifact) ||
      value.artifact.kind !== "target" || value.artifact.contract_revision !== revision) {
    throw new Error("The contract node does not belong to the active Target revision.");
  }
  if (value.contract_path === undefined && value.contract_marker === undefined) {
    return { path: null, marker: null, node: null };
  }
  if (typeof value.contract_path !== "string" || !value.contract_path ||
      typeof value.contract_marker !== "string" || !value.contract_marker) {
    throw new Error("The Target publishes an invalid contract node.");
  }
  // A marker-5 node is gone from the reply: its key is refused, never read.
  if (value.contract_node !== undefined) {
    throw new Error("The Target publishes a marker-5 node; Studio reads marker 6 only.");
  }
  // Another marker has no body here. The path stays; the content stays unknown.
  if (value.contract_marker !== MARKER) return { path: value.contract_path, marker: value.contract_marker, node: null };
  const node = value.contract_document;
  if (!isRecord(node) || !isJson(node)) throw new Error("The Target publishes an invalid contract node.");
  return { path: value.contract_path, marker: value.contract_marker, node };
}
