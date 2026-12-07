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

// The reply key of the body, by marker (`explorer_queries.py` `_DECLARED_BODY`).
const bodyKey: Readonly<Record<string, string | undefined>> = {
  "archkeel-contract-5": "contract_node",
  "archkeel-contract-6": "contract_document",
};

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
  // The marker decides which key holds the body; a body under the other key is refused, never read.
  const body = bodyKey[value.contract_marker];
  const others = Object.values(bodyKey).flatMap(key => key === undefined || key === body ? [] : [key]);
  if (others.some(key => value[key] !== undefined)) {
    throw new Error("The Target publishes a contract body that its marker does not name.");
  }
  // A marker that this client does not know has no body here. The path stays; the content stays unknown.
  if (body === undefined) return { path: value.contract_path, marker: value.contract_marker, node: null };
  const node = value[body];
  if (!isRecord(node) || !isJson(node)) throw new Error("The Target publishes an invalid contract node.");
  return { path: value.contract_path, marker: value.contract_marker, node };
}
