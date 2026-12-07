import type { DataType, Interface, Operation, TypeExpr } from "../generated/contract-6.js";
import { validateDataType, validateInterface } from "../contract-validate.js";
import type {
  ConsumerGrant, ContractNodeView, DesignConsumer, DesignDataType, DesignDependency, DesignInterface, DesignOperation, JsonValue,
} from "./contracts.js";

// Pure projection of the marker-6 documents that the Core publishes into the interface model of the UML views.
// It reads `provides` and `types` after the generated validator of the frozen schema has accepted each entry.
// It adds no operation, error, field or type that the document lacks.

function isInterface(value: unknown): value is Interface {
  return validateInterface(value) === true;
}

function isDataType(value: unknown): value is DataType {
  return validateDataType(value) === true;
}

// The text of a type expression. This is display only: `list<T>`, `map<K, V>`, `result<T, E>`, `optional<T>`, `(A, B)`.
export function typeText(type: TypeExpr): string {
  if (typeof type === "string") return type;
  if ("optional" in type) return `optional<${typeText(type.optional)}>`;
  if ("list" in type) return `list<${typeText(type.list)}>`;
  if ("map" in type) return `map<${type.map.map(typeText).join(", ")}>`;
  if ("result" in type) return `result<${type.result.map(typeText).join(", ")}>`;
  return `(${type.tuple.map(typeText).join(", ")})`;
}

// The names of the data types that a type expression refers to. A builtin has no declared type, so it matches none.
function typeNames(type: TypeExpr): string[] {
  if (typeof type === "string") return [type];
  if ("optional" in type) return typeNames(type.optional);
  if ("list" in type) return typeNames(type.list);
  if ("map" in type) return type.map.flatMap(typeNames);
  if ("result" in type) return type.result.flatMap(typeNames);
  return type.tuple.flatMap(typeNames);
}

function operationOf(interfaceId: string, operation: Operation): DesignOperation {
  return {
    id: `${interfaceId}.${operation.name}`,
    name: operation.name,
    visibility: null,
    parameters: operation.signature?.parameters.map(parameter => ({ name: parameter.name, type: typeText(parameter.type) })) ?? [],
    returns: operation.signature ? typeText(operation.signature.returns) : null,
    errors: (operation.errors ?? []).map(typeText),
    async: operation.async === true,
  };
}

function dataTypeOf(type: DataType, interfaceId: string, referencedBy: readonly string[]): DesignDataType {
  const base = {
    id: `${interfaceId}:${type.name}`, name: type.name, qualifiedName: type.name, referencedBy,
  };
  if (type.kind === "record") {
    return { ...base, kind: "record", fields: type.fields.map(field => ({
      name: field.name, type: typeText(field.type), omittable: field.omittable === true })) };
  }
  if (type.kind === "enumeration") {
    return { ...base, kind: "enumeration", values: type.values.map(value =>
      typeof value === "string" ? value : `${value.name}(${value.fields.map(field => field.name).join(", ")})`) };
  }
  return { ...base, kind: "opaque" };
}

export interface V6Skipped {
  /** Entries of `provides` or `types` that the generated validator refused. Each is named once. */
  refused: readonly string[];
}

export interface V6Projection {
  interfaces: readonly DesignInterface[];
  skipped: V6Skipped;
}

// `null`: the key is absent (no entries). `"refused"`: the key is present and holds no list, so the projection is
// incomplete and says so.
function entriesOf(document: JsonValue | null, key: "provides" | "types"): readonly JsonValue[] | null | "refused" {
  if (typeof document !== "object" || document === null || Array.isArray(document)) return "refused";
  const found = Object.entries(document).find(([name]) => name === key);
  if (found === undefined) return null;
  return Array.isArray(found[1]) ? found[1] : "refused";
}

/**
 * The consumers of an interface. The Core publishes the `through` of a grant as the binding of each operation
 * (`pkg.api:fetch`). A grant is `bound` (a socket) only when an operation of this interface declares a `binding` that
 * equals an entry. An entry that matches by name is `granted`: a declared dependency, never a bound socket. A bare
 * operation name that operations of two interfaces of the provider share is `ambiguous`: it connects to none of them.
 */
function consumersOf(
  providerId: string, entry: Interface, siblings: readonly Interface[], dependencies: readonly DesignDependency[],
): DesignConsumer[] {
  const operationId = (operation: Operation) => `${providerId}:${entry.id}.${operation.name}`;
  const sharesName = (name: string) => siblings.filter(other => other.operations.some(operation => operation.name === name)).length > 1;
  return dependencies.filter(dependency => dependency.target.id === providerId).flatMap(dependency => {
    const bound = entry.operations.filter(operation =>
      operation.binding !== undefined && dependency.through.includes(operation.binding));
    const unbound = entry.operations.filter(operation => !bound.includes(operation));
    const named = unbound.filter(operation => dependency.through.includes(`${entry.id}.${operation.name}`) ||
      (dependency.through.includes(operation.name) && !sharesName(operation.name)));
    const bare = unbound.filter(operation => !named.includes(operation) &&
      dependency.through.includes(operation.name) && sharesName(operation.name));
    const consumer = (basis: ConsumerGrant, operations: readonly Operation[]): DesignConsumer[] =>
      operations.length ? [{ componentId: dependency.source.id, basis, operationIds: operations.map(operationId) }] : [];
    return [...consumer("bound", bound), ...consumer("granted", named), ...consumer("ambiguous", bare)];
  });
}

export function interfacesFromDocuments(
  documents: ReadonlyMap<string, ContractNodeView>, dependencies: readonly DesignDependency[],
): V6Projection {
  const interfaces: DesignInterface[] = [];
  const refused: string[] = [];
  for (const [componentId, view] of documents) {
    if (view.marker !== "archkeel-contract-6") continue;
    const declaredTypes: DataType[] = [];
    const types = entriesOf(view.node, "types");
    if (types === "refused") refused.push(`${componentId}: types is not a list`);
    for (const entry of types === null || types === "refused" ? [] : types) {
      if (isDataType(entry)) declaredTypes.push(entry); else refused.push(`${componentId}: a type`);
    }
    const provided = entriesOf(view.node, "provides");
    if (provided === "refused") refused.push(`${componentId}: provides is not a list`);
    const entries: Interface[] = [];
    for (const entry of provided === null || provided === "refused" ? [] : provided) {
      if (isInterface(entry)) entries.push(entry); else refused.push(`${componentId}: an interface`);
    }
    for (const entry of entries) {
      const id = `${componentId}:${entry.id}`;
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
      const dataTypes = declaredTypes.filter(type => referenced.has(type.name))
        .map(type => dataTypeOf(type, id, [...new Set(referenced.get(type.name))]));
      interfaces.push({
        id, name: entry.id, providerId: componentId, operations, dataTypes,
        consumers: consumersOf(componentId, entry, entries, dependencies),
        proposal: entry.operations.every(operation => operation.lifecycle === "planned"),
        origin: "declared",
      });
    }
  }
  return { interfaces, skipped: { refused } };
}
