import type { MapResponse } from "../model/studio-model.js";
import { validAttributes, validMemberInventories } from "./studio-api-records.js";
import generatedValidator from "./map-page-validate.js";
import { isRelationKind, isResolution } from "./studio-api-source.js";
import { errorType, isTypeShape } from "../model/type-shape.js";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// The generated validator is standard ajv output: it leaves the errors of its last call on `errors`.
interface SchemaError { instancePath: string; message?: string; params?: { additionalProperty?: string } }
type MapValidator = ((value: unknown) => boolean) & { errors?: SchemaError[] | null };
const validateMapPage: MapValidator = generatedValidator;

// What the schema leaves open in a map node and in a map edge (AD-3419). Field types are the schema's; these checks
// stay with the client: the `TypeShape` grammar, the relation vocabulary and one rule that joins two fields.
function narrowsMapNode(value: unknown): boolean {
  if (!isRecord(value) || !validAttributes(value.attributes) || !validMemberInventories(value.member_inventories)) return false;
  const { parameters, returns_shape: shape, returns_error_index: errorIndex, context } = value;
  if (Array.isArray(parameters) && !parameters.every(item => isRecord(item) && (item.shape === undefined || isTypeShape(item.shape)))) {
    return false;
  }
  if (shape !== undefined && !isTypeShape(shape)) return false;
  if (errorIndex !== undefined && !errorType(shape, errorIndex)) return false;
  return !Array.isArray(context) || context.every(narrowsMapNode);
}

function narrowsMapEdge(value: unknown): boolean {
  return isRecord(value) && isRelationKind(value.kind) && isResolution(value.resolution) &&
    (value.provenance === undefined || value.provenance === "observed" ||
      (value.kind === "interface" && value.resolution === "declared"));
}

function clientChecks(value: unknown, parent: string, view: string, cursor: string | null, limit: number): boolean {
  // The schema states the shape (AD-3419). What follows depends on the request or narrows an open part of the schema.
  if (!isRecord(value)) return false;
  if (value.parent !== parent || value.view !== view ||
      !Array.isArray(value.items) || !value.items.every(narrowsMapNode) ||
      !Array.isArray(value.groups) || !value.groups.every(narrowsMapNode) ||
      !Array.isArray(value.scope_chain) || !value.scope_chain.every(narrowsMapNode) ||
      !Array.isArray(value.stubs) || !value.stubs.every(narrowsMapNode) ||
      !Array.isArray(value.edges) || !value.edges.every(narrowsMapEdge) ||
      value.items.length > limit || value.groups.length > limit || value.stubs.length > limit ||
      value.edges.length > limit ||
      value.scope_complete !== (value.next_cursor === null)) {
    return false;
  }
  const next = value.next_cursor;
  const previous = cursor === null ? null : /^([0-9a-f]{64}):([0-9]+)$/.exec(cursor);
  if (cursor !== null && previous === null) return false;
  if (next === null) return true;
  if (typeof next !== "string") return false;
  const match = /^([0-9a-f]{64}):([0-9]+)$/.exec(next);
  if (match === null) return false;
  const previousOffset = previous === null ? 0 : Number(previous[2]);
  const nextOffset = Number(match[2]);
  return Number.isSafeInteger(previousOffset) && Number.isSafeInteger(nextOffset) &&
    nextOffset === previousOffset + limit &&
    (previous === null || match[1] === previous[1]);
}


function schemaError(): string {
  const first = validateMapPage.errors?.[0];
  return first
    ? `Invalid map reply: ${first.instancePath || "/"} ${first.message}${first.params?.additionalProperty ? ` (${first.params.additionalProperty})` : ""}`
    : "Invalid map reply: the schema refused it.";
}

/**
 * The map reply is valid when the schema accepts it and the client checks hold. `why` receives the reason of a failure
 * at once, so no later call can read the error of an earlier one (the validator keeps the errors of its last call on one property).
 */
export function isMapPage(
  value: unknown, parent: string, view: string, cursor: string | null, limit: number, why: (reason: string) => void,
): value is MapResponse {
  if (!validateMapPage(value)) {
    why(schemaError());
    return false;
  }
  if (!clientChecks(value, parent, view, cursor, limit)) {
    why("Invalid map reply: a request, vocabulary, shape or cursor check failed.");
    return false;
  }
  return true;
}
