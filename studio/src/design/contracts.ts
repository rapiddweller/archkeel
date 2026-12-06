import type { MapEdge, StudioItem } from "../studio-model.js";

// The four UML diagrams of the owner mock. Each reads one DesignScope.
export type UmlView = "system" | "components" | "internal" | "interface";

export type JsonValue = string | number | boolean | null | readonly JsonValue[] | { readonly [key: string]: JsonValue };

// A published `requires` edge, unchanged, with its two ends resolved to published items.
export interface DesignDependency {
  edge: MapEdge;
  source: StudioItem;
  target: StudioItem;
  /** The operations the consumer may use, as published (`through`). Empty means no restriction published. */
  through: readonly string[];
  rationale: string | null;
}

// The parsed node of one component and the path of its `.archkeel.json`, as the Shared Query publishes them.
export interface ContractNodeView {
  path: string | null;
  node: JsonValue | null;
}


// A parameter of a published operation. The type is the published annotation text, never parsed.
export interface DesignParameter {
  name: string;
  type: string | null;
}

// One operation of an interface, as declared. Signature fields stay absent when the contract states none.
export interface DesignOperation {
  id: string;
  name: string;
  visibility: string | null;
  parameters: readonly DesignParameter[];
  returns: string | null;
}

// A data type that a declared operation references.
export interface DesignDataType {
  id: string;
  name: string;
  kind: string;
  qualifiedName: string;
  /** The operations that reference this type, by operation id. */
  referencedBy: readonly string[];
}

// How a consumer reaches an interface. `calls` is a declared UML relationship to an operation.
// `requires-through` is the text of a component `requires` entry and names operations only as text.
export interface DesignConsumer {
  componentId: string;
  basis: "calls" | "requires-through";
  operationIds: readonly string[];
}

// An interface drawn in the Interface view. `declared` comes from a UML entity of kind interface.
// `derived` is only the provider's public operation names: it has no signature and no data type.
export interface DesignInterface {
  id: string;
  name: string;
  origin: "declared" | "derived";
  providerId: string | null;
  consumers: readonly DesignConsumer[];
  operations: readonly DesignOperation[];
  dataTypes: readonly DesignDataType[];
  /** True when the contract marks the interface as planned: a modelling proposal, not an observed fact. */
  proposal: boolean;
}

// A projection of published records. It holds no fact that the server did not publish.
export interface DesignScope {
  view: UmlView;
  /** The component whose children are drawn (the system root for the System view). */
  owner: StudioItem;
  members: readonly StudioItem[];
  /** Components outside the scope that a drawn dependency names. */
  context: readonly StudioItem[];
  dependencies: readonly DesignDependency[];
  /** Interface view only: the provider whose `public` operations form the drawn interface. */
  provider: StudioItem | null;
  contracts: ReadonlyMap<string, ContractNodeView>;
  /** Interface view: the interfaces to draw. Absent in older scopes. */
  interfaces?: readonly DesignInterface[];
}

export interface DesignBoardProps {
  scope: DesignScope;
  selectedId: string | null;
  /** The selected interface, apart from its provider component. */
  selectedInterfaceId?: string | null;
  onSelect(id: string | null): void;
  onSelectInterface?(id: string | null): void;
  onOpenComponent(item: StudioItem): void;
  onSelectDependency(dependency: DesignDependency): void;
}

export interface DesignInspectorProps {
  scope: DesignScope;
  selectedId: string | null;
  selectedInterfaceId?: string | null;
  selectedDependency: DesignDependency | null;
  onSelect(id: string): void;
  onSelectInterface?(id: string | null): void;
}

// The Contract JSON tab shows the parsed node of the selected component, read-only.
export interface ContractJsonProps {
  scope: DesignScope;
  selectedId: string | null;
}
