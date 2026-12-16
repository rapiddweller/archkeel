import { interfaceItems, interfaceNotice, signatureLine } from "../../design-model/contracts.js";
import type {
  ContractNodeView, DesignConsumer, DesignDataType, DesignDependency, DesignInterface, DesignOperation, DesignScope,
  JsonValue,
} from "../../design-model/contracts.js";
import type { StudioItem } from "../../model/studio-model.js";

// A Target publishes operation names only. No signature or data type exists here, so none is drawn.
export interface Operation {
  identity: string;
  name: string;
}

// One published dependency seen from one end: the component on the other end, what it uses, and why.
export interface DependencyLink {
  item: StudioItem;
  /** Empty means the contract publishes no operation list. It never means all operations. */
  through: readonly string[];
  rationale: string | null;
  dependency: DesignDependency;
}

export interface ComponentModel {
  item: StudioItem;
  name: string;
  /** The `id` of the published node, else the published item id. */
  componentId: string;
  responsibilities: readonly string[] | null;
  forbiddenResponsibilities: readonly string[] | null;
  contractPath: string | null;
  operations: readonly Operation[];
  providers: readonly DependencyLink[];
  consumers: readonly DependencyLink[];
  providedInterfaces: readonly InterfaceRef[];
  providedInterfaceDetails: readonly InterfaceModel[];
  hasTypedInterfaces: boolean;
  hasPublishedSignaturesOrTypes: boolean;
  requiredInterfaces: readonly InterfaceRef[];
  /** Why the interface list is not a full answer, or null. An empty list never hides it. */
  interfaceNotice: string | null;
  interfaceState: DesignScope["interfaces"]["state"];
  /** Declared `requires` entries of the published node that this view does not list. */
  providersOutsideView: number;
}

// A component named by a published record. `item` is null when the scope holds no such item: the id is
// still shown, but it cannot be opened.
export interface ComponentRef {
  id: string;
  name: string;
  item: StudioItem | null;
}

interface OperationLine {
  operation: DesignOperation;
  /** `+ name(param: type, ...): returns`, from published text only. */
  line: string;
  /** False when the contract states no parameter and no return type. */
  signed: boolean;
}

interface TypeRow {
  type: DesignDataType;
  /** Names of the published operations that reference the type. Empty means none published. */
  referencedBy: readonly string[];
}

interface ConsumerRow {
  ref: ComponentRef;
  basis: DesignConsumer["basis"];
  basisLabel: string;
  /** Operation names, or the published text when an id names no operation. Empty means no list published. */
  used: readonly string[];
  members: readonly string[];
}

// One interface as the Inspector shows it. It holds what `scope.interfaces` holds and nothing else.
export interface InterfaceModel {
  declared: DesignInterface;
  name: string;
  badges: readonly string[];
  provider: ComponentRef | null;
  operations: readonly OperationLine[];
  dataTypes: readonly TypeRow[];
  consumers: readonly ConsumerRow[];
  incompleteNotice: string | null;
  requiredProviders: readonly DependencyLink[];
  footnote: string | null;
}

// A row of PROVIDED INTERFACES or REQUIRED INTERFACES on a component.
export interface InterfaceRef {
  id: string;
  name: string;
  operationCount: number;
  /** The operations that this component uses. Empty for a provided interface or when no list is published. */
  used: readonly string[];
}

export type Selection =
  | { kind: "dependency"; dependency: DesignDependency }
  | { kind: "interface"; model: InterfaceModel }
  | { kind: "component"; model: ComponentModel }
  | { kind: "scope"; model: ComponentModel }
  | { kind: "missing"; id: string };

interface PanelHead {
  label: string;
  title: string;
  note: string;
  badges: readonly string[];
}

interface ContractText {
  path: string | null;
  text: string;
}

export const itemName = (item: StudioItem): string => item.display_name ?? item.name;

export function operationsOf(item: StudioItem): readonly Operation[] {
  if (item.public_names) {
    return item.public_names.map(entry => ({ identity: entry.identity, name: entry.display_name }));
  }
  return (item.public ?? []).map(name => ({ identity: name, name }));
}

function scopeItems(scope: DesignScope): readonly StudioItem[] {
  return [scope.owner, ...scope.members, ...scope.context, ...(scope.provider ? [scope.provider] : [])];
}

export function findItem(scope: DesignScope, id: string): StudioItem | null {
  return scopeItems(scope).find(item => item.id === id) ?? null;
}

// A dependency whose far end is not a published item of the scope is dropped, not guessed.
function linkFrom(scope: DesignScope, dependency: DesignDependency, endId: string): DependencyLink | null {
  const item = findItem(scope, endId);
  return item ? { item, through: dependency.through, rationale: dependency.rationale, dependency } : null;
}

export function requiredProviders(scope: DesignScope, id: string): readonly DependencyLink[] {
  return scope.dependencies
    .filter(dependency => dependency.source.id === id)
    .flatMap(dependency => linkFrom(scope, dependency, dependency.target.id) ?? []);
}

function consumersOf(scope: DesignScope, id: string): readonly DependencyLink[] {
  return scope.dependencies
    .filter(dependency => dependency.target.id === id)
    .flatMap(dependency => linkFrom(scope, dependency, dependency.source.id) ?? []);
}

const BASIS_LABEL: Record<DesignConsumer["basis"], string> = {
  calls: "declared call",
  "requires-through": "requires, through (text)",
  declared: "declared grant",
};

const interfacesOf = (scope: DesignScope): readonly DesignInterface[] => interfaceItems(scope.interfaces);

function operationNames(declared: DesignInterface, ids: readonly string[]): readonly string[] {
  return ids.map(id => declared.operations.find(operation => operation.id === id)?.name ?? id);
}

function componentRef(scope: DesignScope, id: string): ComponentRef {
  const item = findItem(scope, id);
  return { id, name: item ? itemName(item) : id, item };
}

// `calls` rows come first: a declared call is stronger evidence than the text of a `requires` entry.
function consumerRows(scope: DesignScope, declared: DesignInterface): readonly ConsumerRow[] {
  const ordered = [
    ...declared.consumers.filter(consumer => consumer.basis === "calls"),
    ...declared.consumers.filter(consumer => consumer.basis === "declared"),
    ...declared.consumers.filter(consumer => consumer.basis === "requires-through"),
  ];
  return ordered.map(consumer => ({
    ref: componentRef(scope, consumer.componentId),
    basis: consumer.basis,
    basisLabel: consumer.planned ? "planned grant (not active)" : BASIS_LABEL[consumer.basis],
    used: operationNames(declared, consumer.operationIds),
    members: consumer.members ?? [],
  }));
}

function badgesOf(declared: DesignInterface): readonly string[] {
  return [
    ...(declared.proposal ? ["Planned"] : []),
  ];
}

function footnoteOf(declared: DesignInterface): string | null {
  if (declared.proposal) {
    return "Planned interface. Signature text as declared in the contract; not verified against the code.";
  }
  return null;
}

export function interfaceModel(scope: DesignScope, declared: DesignInterface): InterfaceModel {
  return {
    declared,
    name: declared.name,
    badges: badgesOf(declared),
    provider: declared.providerId === null ? null : componentRef(scope, declared.providerId),
    operations: declared.operations.map(operation => ({
      operation, line: signatureLine(operation), signed: operation.signatureStated ?? (operation.parameters.length > 0 || operation.returns !== null),
    })),
    dataTypes: declared.dataTypes.map(type => ({ type, referencedBy: operationNames(declared, type.referencedBy) })),
    consumers: consumerRows(scope, declared),
    incompleteNotice: scope.interfaces.state === "partial" || scope.interfaces.state === "unknown"
      ? interfaceNotice(scope.interfaces) : null,
    requiredProviders: declared.providerId === null ? [] : requiredProviders(scope, declared.providerId),
    footnote: footnoteOf(declared),
  };
}

export function providedInterfaces(scope: DesignScope, id: string): readonly InterfaceRef[] {
  return interfacesOf(scope)
    .filter(declared => declared.providerId === id)
    .map(declared => ({ id: declared.id, name: declared.name, operationCount: declared.operations.length, used: [] }));
}

function requiredInterfaces(scope: DesignScope, id: string): readonly InterfaceRef[] {
  return interfacesOf(scope).flatMap(declared => {
    const mine = declared.consumers.filter(consumer => consumer.componentId === id);
    if (mine.length === 0) return [];
    const used = [...new Set(operationNames(declared, mine.flatMap(consumer => consumer.operationIds)))];
    return [{ id: declared.id, name: declared.name, operationCount: declared.operations.length, used }];
  });
}

type JsonObject = { readonly [key: string]: JsonValue };

// `Array.isArray` does not narrow a readonly array, so the object case has its own guard.
function isJsonObject(value: JsonValue | undefined): value is JsonObject {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function nodeFields(contract: ContractNodeView | undefined): JsonObject | null {
  const body = contract?.node;
  return isJsonObject(body) ? body : null;
}

export function componentModel(scope: DesignScope, item: StudioItem): ComponentModel {
  const providers = requiredProviders(scope, item.id);
  const contract = scope.contracts.get(item.id);
  const fields = nodeFields(contract);
  const nodeId = fields?.id;
  const requires = fields?.requires;
  const providedModels = interfacesOf(scope)
    .filter(declared => declared.providerId === item.id)
    .map(declared => interfaceModel(scope, declared));
  const hasPublishedSignaturesOrTypes = providedModels.some(
    model => model.operations.some(op => op.signed) || model.dataTypes.length > 0,
  );
  return {
    item,
    name: itemName(item),
    componentId: typeof nodeId === "string" ? nodeId : item.id,
    responsibilities: item.responsibilities ?? null,
    forbiddenResponsibilities: item.forbidden_responsibilities ?? null,
    contractPath: contract?.path ?? null,
    operations: operationsOf(item),
    providers,
    consumers: consumersOf(scope, item.id),
    providedInterfaces: providedInterfaces(scope, item.id),
    providedInterfaceDetails: providedModels,
    hasTypedInterfaces: providedModels.length > 0,
    hasPublishedSignaturesOrTypes,
    requiredInterfaces: requiredInterfaces(scope, item.id),
    interfaceNotice: interfaceNotice(scope.interfaces),
    interfaceState: scope.interfaces.state,
    providersOutsideView: Math.max(0, (Array.isArray(requires) ? requires.length : 0) - providers.length),
  };
}

export function resolveSelection(
  scope: DesignScope,
  selectedId: string | null,
  selectedDependency: DesignDependency | null,
  selectedInterfaceId: string | null = null,
): Selection {
  if (selectedDependency) return { kind: "dependency", dependency: selectedDependency };
  if (selectedInterfaceId !== null) {
    const declared = interfacesOf(scope).find(entry => entry.id === selectedInterfaceId);
    return declared ? { kind: "interface", model: interfaceModel(scope, declared) } : { kind: "missing", id: selectedInterfaceId };
  }
  if (selectedId === null) return { kind: "scope", model: componentModel(scope, scope.owner) };
  const item = findItem(scope, selectedId);
  return item === null ? { kind: "missing", id: selectedId } : { kind: "component", model: componentModel(scope, item) };
}

export function panelHead(selection: Selection, declared = false): PanelHead {
  const note = declared ? "Declared · read-only" : "Target · read-only";
  switch (selection.kind) {
    case "dependency": {
      const { source, target } = selection.dependency;
      return {
        label: "UML RELATIONSHIP", title: `${itemName(source)} → ${itemName(target)}`, note: "declared requires", badges: [],
      };
    }
    case "interface":
      return { label: "UML INTERFACE", title: selection.model.name, note, badges: selection.model.badges };
    case "component":
      return { label: "UML COMPONENT", title: selection.model.name, note, badges: [] };
    case "scope":
      return { label: "Scope", title: selection.model.name, note, badges: [] };
    case "missing":
      return {
        label: "Not in this view", title: selection.id, note: "No published item has this id in the current view.", badges: [],
      };
  }
}

// With nothing selected the Contract JSON tab shows the scope owner, like the Inspector does.
export function contractText(scope: DesignScope, selectedId: string | null): ContractText | null {
  const entry = scope.contracts.get(selectedId ?? scope.owner.id);
  if (!entry || entry.node === null) return null;
  return { path: entry.path, text: JSON.stringify(entry.node, null, 2) };
}
