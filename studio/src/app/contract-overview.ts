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

export async function fetchContractNode(
  id: string, snapshot: string, revision: string | undefined,
): Promise<ContractNodeView> {
  const value = await fetchScopedOverview(id);
  if (!isRecord(value) || value.snapshot !== snapshot || !isRecord(value.artifact) ||
      value.artifact.kind !== "target" || value.artifact.contract_revision !== revision) {
    throw new Error("The contract node does not belong to the active Target revision.");
  }
  if (value.contract_path === undefined && value.contract_node === undefined) {
    return { path: null, node: null };
  }
  if (typeof value.contract_path !== "string" || !value.contract_path ||
      !isRecord(value.contract_node) || !isJson(value.contract_node)) {
    throw new Error("The Target publishes an invalid contract node.");
  }
  return { path: value.contract_path, node: value.contract_node };
}
