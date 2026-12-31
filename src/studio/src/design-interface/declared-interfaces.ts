import type { DataType, Grant, Interface, Operation, TypeExpr, Use } from "./contract-6.js";
import { validateDataType, validateGrant, validateInterface } from "./contract-validate.js";
import { memberLabels } from "../model/review-model.js";
import type {
  ContractNodeView, DesignConsumer, DesignDataType, DesignInterface, DesignOperation,
} from "../design-model/contracts.js";
import type { JsonValue } from "../model/studio-model.js";

// Pure projection of the marker-6 documents that the Core publishes into the interface model of the UML views.
// It reads `provides` and `types` after the generated validator of the frozen schema has accepted each entry.
// It adds no operation, error, field or type that the document lacks.

type InterfaceWithUses = Interface & { uses?: readonly Use[] };

function isInterface(value: unknown): value is InterfaceWithUses {
  return validateInterface(value) === true;
}

function isGrant(value: unknown): value is Grant {
  return validateGrant(value) === true;
}

function isDataType(value: unknown): value is DataType {
  return validateDataType(value) === true;
}

// Display only. Eval compares the declared and measured types.
export function typeText(type: TypeExpr): string {
  if (typeof type === "string") return type;
  if ("optional" in type) return `optional<${typeText(type.optional)}>`;
  if ("list" in type) return `list<${typeText(type.list)}>`;
  if ("set" in type) return `set<${typeText(type.set)}>`;
  if ("map" in type) return `map<${type.map.map(typeText).join(", ")}>`;
  if ("result" in type) return `result<${type.result.map(typeText).join(", ")}>`;
  return `(${type.tuple.map(typeText).join(", ")})`;
}

// The names of the data types that a type expression refers to. A builtin has no declared type, so it matches none.
function typeNames(type: TypeExpr): string[] {
  if (typeof type === "string") return [type];
  if ("optional" in type) return typeNames(type.optional);
  if ("list" in type) return typeNames(type.list);
  if ("set" in type) return typeNames(type.set);
  if ("map" in type) return type.map.flatMap(typeNames);
  if ("result" in type) return type.result.flatMap(typeNames);
  return type.tuple.flatMap(typeNames);
}

function operationOf(interfaceId: string, operation: Operation): DesignOperation {
  return {
    id: `${interfaceId}.${operation.name}`,
    name: operation.name,
    visibility: null,
    parameters: operation.signature?.parameters.map(parameter => ({
      name: parameter.name, type: typeText(parameter.type), omittable: parameter.omittable === true })) ?? [],
    signatureStated: operation.signature !== undefined,
    planned: operation.lifecycle === "planned",
    returns: operation.signature ? typeText(operation.signature.returns) : null,
    errors: (operation.errors ?? []).map(typeText),
    async: operation.async === true,
  };
}

function fieldsOf(fields: readonly { name: string; type: TypeExpr; omittable?: boolean }[]) {
  return fields.map(field => ({ name: field.name, type: typeText(field.type), omittable: field.omittable === true }));
}

function dataTypeOf(type: DataType, interfaceId: string, referencedBy: readonly string[], owner?: string): DesignDataType {
  const id = `${interfaceId}:${owner === undefined ? "" : `${owner}:`}${type.name}`;
  const identity = {
    id, name: type.name, qualifiedName: owner === undefined ? type.name : `${owner}.${type.name}`,
    referencedBy, ...(owner === undefined ? {} : { owner }),
  };
  if (type.kind === "alias" || type.kind === "external") return { ...identity, ...type };
  const base = {
    ...identity, planned: type.lifecycle === "planned",
    methods: type.methods?.map(method => operationOf(id, method)),
  };
  if (type.kind === "record") return { ...base, kind: "record",
    ...(type.fields
      ? { fields: fieldsOf(type.fields), ...(type.open_fields ? { openFields: true } : {}) }
      : { projection: type.projection }) };
  if (type.kind === "enumeration") {
    return { ...base, kind: "enumeration", values: type.values.map(value =>
      typeof value === "string" ? { name: value, fields: [] } : { name: value.name, fields: fieldsOf(value.fields) }) };
  }
  return { ...base, kind: type.kind };
}

export interface SkippedEntries {
  /** Entries of `provides` or `types` that the generated validator refused. Each is named once. */
  refused: readonly string[];
}

export interface DeclaredInterfaces {
  interfaces: readonly DesignInterface[];
  skipped: SkippedEntries;
}

// `null`: the key is absent (no entries). `"refused"`: the key is present and holds no list, so the projection is
// incomplete and says so.
function entriesOf(document: JsonValue | null, key: "provides" | "types" | "requires"): readonly JsonValue[] | null | "refused" {
  if (typeof document !== "object" || document === null || Array.isArray(document)) return "refused";
  const found = Object.entries(document).find(([name]) => name === key);
  if (found === undefined) return null;
  return Array.isArray(found[1]) ? found[1] : "refused";
}

interface ParsedDocument {
  componentId: string;
  /** The `id` of the document: the name that a grant of another document uses. */
  contractId: string | null;
  entries: InterfaceWithUses[];
  types: DataType[];
  grants: Grant[];
}

function parse(componentId: string, view: ContractNodeView, refused: string[]): ParsedDocument {
  const listOf = (key: "provides" | "types" | "requires"): readonly JsonValue[] => {
    const found = entriesOf(view.node, key);
    if (found === "refused") refused.push(`${componentId}: ${key} is not a list`);
    return found === null || found === "refused" ? [] : found;
  };
  const entries: InterfaceWithUses[] = [];
  for (const entry of listOf("provides")) {
    if (isInterface(entry)) entries.push(entry); else refused.push(`${componentId}: an interface`);
  }
  const types: DataType[] = [];
  for (const entry of listOf("types")) {
    if (isDataType(entry)) types.push(entry); else refused.push(`${componentId}: a type`);
  }
  const grants: Grant[] = [];
  for (const entry of listOf("requires")) {
    if (isGrant(entry)) grants.push(entry); else refused.push(`${componentId}: a grant`);
  }
  const id = typeof view.node === "object" && view.node !== null && !Array.isArray(view.node)
    ? Object.entries(view.node).find(([name]) => name === "id")?.[1] : undefined;
  return { componentId, contractId: typeof id === "string" ? id : null, entries, types, grants };
}

/** Every document by its contract id. A provider exists only when the id names exactly one document. */
function indexById(parsed: readonly ParsedDocument[]): Map<string, ParsedDocument[]> {
  const index = new Map<string, ParsedDocument[]>();
  for (const document of parsed) {
    if (document.contractId !== null) index.set(document.contractId, [...(index.get(document.contractId) ?? []), document]);
  }
  return index;
}

function uniqueProvider(index: ReadonlyMap<string, readonly ParsedDocument[]>, id: string): ParsedDocument | undefined {
  const found = index.get(id) ?? [];
  return found.length === 1 ? found[0] : undefined;
}

/**
 * A declared consumer is a grant of a consumer document whose reference `interface.operation` names an interface and
 * an operation that exist in the provider document, once each. It needs no source code and no binding. A reference
 * that resolves to none or to more than one is named in `refused` and gives no socket.
 */
function declaredConsumers(
  parsed: readonly ParsedDocument[], providers: ReadonlyMap<string, readonly ParsedDocument[]>, refused: string[],
): Map<string, DesignConsumer[]> {
  const consumers = new Map<string, Map<string, DesignConsumer>>();
  for (const consumer of parsed) {
    for (const grant of consumer.grants) {
      const provider = uniqueProvider(providers, grant.component);
      for (const reference of grant.through) {
        const [interfaceId, operationName, ...rest] = reference.split(".");
        const found = provider?.entries.filter(entry => entry.id === interfaceId) ?? [];
        const operations = found.flatMap(entry => entry.operations.filter(operation =>
          operationName === undefined ? operation.lifecycle !== "planned" : operation.name === operationName));
        if (provider === undefined || rest.length || found.length !== 1 || (operationName !== undefined && operations.length !== 1)) {
          refused.push(`${consumer.componentId}: grant ${grant.component}.${reference} does not resolve to one interface or operation`);
          continue;
        }
        const key = `${provider.componentId}:${interfaceId}`;
        const byConsumer = consumers.get(key) ?? new Map<string, DesignConsumer>();
        const previous = byConsumer.get(consumer.componentId);
        const members = operationName === undefined
          ? found[0].uses?.flatMap(use => memberLabels(use).map(member => `${use.type}.${member}`)) ?? [] : [];
        byConsumer.set(consumer.componentId, {
          componentId: consumer.componentId, basis: "declared",
          ...(grant.lifecycle === "planned" ? { planned: true } : {}),
          operationIds: [...new Set([...(previous?.operationIds ?? []),
            ...operations.map(operation => `${provider.componentId}:${interfaceId}.${operation.name}`)])],
          ...(previous?.members?.length || members.length
            ? { members: [...new Set([...(previous?.members ?? []), ...members])] } : {}),
        });
        consumers.set(key, byConsumer);
      }
    }
  }
  return new Map([...consumers].map(([key, byConsumer]) => [key, [...byConsumer.values()]]));
}

export function interfacesFromDocuments(documents: ReadonlyMap<string, ContractNodeView>): DeclaredInterfaces {
  const refused: string[] = [];
  const parsed = [...documents].filter(([, view]) => view.node !== null)
    .map(([componentId, view]) => parse(componentId, view, refused));
  const providers = indexById(parsed);
  // A duplicate id is no provider: a reference to it gives no socket and no card, and the set says so.
  for (const [id, documents] of providers) {
    if (documents.length > 1) refused.push(`contract id ${id} is declared by ${documents.map(entry => entry.componentId).join(", ")}`);
  }
  const consumersOf = declaredConsumers(parsed, providers, refused);
  const interfaces: DesignInterface[] = [];
  for (const document of parsed) {
    for (const entry of document.entries) {
      const id = `${document.componentId}:${entry.id}`;
      const operations = entry.operations.map(operation => operationOf(id, operation));
      const referenced = new Map<string, string[]>();
      for (const operation of entry.operations) {
        const names = [
          ...(operation.signature?.parameters.flatMap(parameter => typeNames(parameter.type)) ?? []),
          ...(operation.signature ? typeNames(operation.signature.returns) : []),
          ...(operation.errors ?? []).flatMap(typeNames),
        ];
        for (const name of names) referenced.set(name, [...(referenced.get(name) ?? []), `${id}.${operation.name}`]);
      }
      const dataTypes: DesignDataType[] = [];
      for (const [name, users] of referenced) {
        const operationIds = [...new Set(users)];
        // A name with a dot is `component.Type`: it resolves to the document of that component, by published id.
        const [ownerId, ...rest] = name.split(".");
        if (rest.length === 1) {
          const owner = uniqueProvider(providers, ownerId);
          const type = owner?.types.find(candidate => candidate.name === rest[0]);
          if (owner && type) dataTypes.push(dataTypeOf(type, id, operationIds, owner.componentId));
          else refused.push(`${document.componentId}: type ${name} does not resolve to a declared type`);
          continue;
        }
        // A bare name is a type of this document or a builtin. The grammar publishes no list of builtins, so a bare
        // name that no type of this document declares is shown as no card, not as a missing type.
        const type = document.types.find(candidate => candidate.name === name);
        if (type) dataTypes.push(dataTypeOf(type, id, operationIds));
      }
      interfaces.push({
        id, name: entry.id, providerId: document.componentId, operations, dataTypes, uses: entry.uses,
        consumers: consumersOf.get(id) ?? [],
        proposal: entry.operations.length > 0 && !entry.uses?.length && entry.operations.every(operation => operation.lifecycle === "planned"),
        origin: "declared",
      });
    }
  }
  return { interfaces, skipped: { refused } };
}
