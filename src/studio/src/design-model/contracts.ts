import type { ReactNode } from "react";
import type { MemberUse, ReviewResponse } from "../model/review-model.js";
import type { ArtifactKind, CardPositions, JsonValue, MapEdge, MapResponse, Point, StudioItem } from "../model/studio-model.js";

// The four UML diagrams of the owner mock. Each reads one DesignScope.
export type UmlView = "system" | "components" | "internal" | "interface";


export interface ProjectedGrant {
  readonly sourceId: string;
  readonly targetId: string;
  readonly sourceName: string;
  readonly targetName: string;
  readonly through: readonly string[];
  readonly grantedConstants?: readonly string[];
  readonly typeBindings: readonly string[];
  readonly rationale: string | null;
  readonly planned?: boolean;
}

// A published `requires` edge, unchanged, with its two ends resolved to published items.
export interface DesignDependency {
  edge: MapEdge;
  source: StudioItem;
  target: StudioItem;
  /** The selectors written in `through`. Never includes auto-granted types. */
  through: readonly string[];
  /** Explicit granted operations when published separately from type bindings. */
  grantedOperations?: readonly string[];
  /** Names explicitly granted by the consumer's declaration. */
  grantedConstants?: readonly string[];
  /** Auto-granted provider type bindings. */
  typeBindings?: readonly string[];
  /** Underlying child grants when projected onto top-level System containers. */
  projectedFrom?: readonly ProjectedGrant[];
  rationale: string | null;
  planned?: boolean;
}

// Live contract documents read from `/api/v1/contract`, keyed by repo-relative contract file path.
export interface ContractDocumentSnapshot {
  readonly revision: string;
  readonly architectureRevision: string | null;
  readonly documents: Readonly<Record<string, JsonValue>>;
}

// The marker-6 document of one component and the path of its `.archkeel.json`, as the Shared Query publishes them.
export interface ContractNodeView {
  path: string | null;
  node: JsonValue | null;
}

export function declaredLayer(node: JsonValue | undefined): string | null {
  return node && typeof node === "object" && "layer" in node &&
    typeof node.layer === "string" && node.layer.trim() ? node.layer : null;
}

// A declaration that the build reads but cannot check yet. A verdict must not rest on it.
export type DeclaredHold = NonNullable<MapResponse["declared_hold"]>[number];


// A parameter of a published operation. The type is the published annotation text, never parsed.
export interface DesignParameter {
  name: string;
  type: string | null;
  /** `true`: the argument may be left out. Not the same as a type that may hold null (`optional<T>`). */
  omittable?: boolean;
}

// One operation of an interface, as declared. Signature fields stay absent when the contract states none.
export interface DesignOperation {
  id: string;
  name: string;
  visibility: string | null;
  parameters: readonly DesignParameter[];
  returns: string | null;
  /** The named errors of the operation. Absent: the source states none (marker 5). */
  errors?: readonly string[];
  /** `true` when the reply comes later. Absent: not stated. */
  async?: boolean;
  /** `false`: the contract states no signature (not the same as an empty parameter list). Absent: not stated (marker 5). */
  signatureStated?: boolean;
  /** `true`: declared in the contract, not yet in code. */
  planned?: boolean;
}

// A data type that a declared operation references.
export interface DesignDataType {
  id: string;
  name: string;
  kind: string;
  qualifiedName: string;
  /** A written alias binding and an external reference have distinct meanings. */
  binding?: string;
  reference?: string;
  /** The operations that reference this type, by operation id. */
  referencedBy: readonly string[];
  /** The fields of a record, as declared. Absent: not stated. */
  fields?: readonly DesignField[];
  /** `true`: `fields` names a selected subset; extra public fields are allowed. */
  openFields?: boolean;
  projection?: readonly string[];
  /** The values of an enumeration, as declared. A value may carry fields (a sum type). */
  values?: readonly DesignEnumValue[];
  /** The methods of the type, as declared. They reuse the operation model. */
  methods?: readonly DesignOperation[];
  /** The component whose document declares the type, when it is not the provider of the interface. */
  owner?: string;
  /** `true`: declared in the contract, not yet in code. */
  planned?: boolean;
}

export interface DesignEnumValue {
  name: string;
  fields: readonly DesignField[];
}

export interface DesignField {
  name: string;
  type: string;
  omittable: boolean;
}

// How a consumer reaches an interface. `calls` is a declared UML relationship to an operation.
// `requires-through` is the text of a component `requires` entry and names operations only as text.
export interface DesignConsumer {
  componentId: string;
  basis: "calls" | "requires-through" | "declared";
  operationIds: readonly string[];
  members?: readonly string[];
  planned?: boolean;
}

// An interface drawn in the Interface view. It comes from a UML entity of kind interface in the contract.
// A component with public names and no such entity has no interface: Studio draws no interface for it.
export interface DesignInterface {
  id: string;
  name: string;
  providerId: string | null;
  consumers: readonly DesignConsumer[];
  operations: readonly DesignOperation[];
  uses?: readonly MemberUse[];
  dataTypes: readonly DesignDataType[];
  /** True when the contract marks the interface as planned: a modelling proposal, not an observed fact. */
  proposal: boolean;
  /** Where the record comes from. A drawing that mixes origins marks each one. */
  origin?: DesignOrigin;
}

// The origin of a drawn record. `declared`: written in the contract. `proposed`: only in the Init sidecar, never
// authorized. `observed`: measured in the source. `verified`: a verdict of Eval covers it.
export type DesignOrigin = "declared" | "proposed" | "observed" | "verified";

// Only an Eval result per interface makes a card verified. No operation publishes one by interface today, so no
// projection sets `verified` and every card reads "not verified". Never infer it from declared or observed data.
export function verificationLabel(origin: DesignOrigin): string {
  return origin === "verified" ? "verified (Eval result)" : "not verified";
}

// What the published records say about the interfaces of a scope. An empty list alone cannot tell
// "none exist" from "not loaded", "not published" or "some records were skipped", so each case has a state.
export type InterfaceSet =
  | { state: "not-loaded" }
  | { state: "unknown"; reason: string }
  | { state: "empty" }
  | { state: "partial"; items: readonly DesignInterface[]; reason: string }
  | { state: "complete"; items: readonly DesignInterface[] };

export function interfaceItems(set: InterfaceSet): readonly DesignInterface[] {
  return set.state === "partial" || set.state === "complete" ? set.items : [];
}

// One text for the Board and the Inspector. Null when the list is complete and has items to show.
export function interfaceNotice(set: InterfaceSet): string | null {
  switch (set.state) {
    case "not-loaded": return "Interfaces are not loaded yet.";
    case "unknown": return `Interfaces not published: ${set.reason}`;
    case "empty": return "No interface is declared.";
    case "partial": return `Interfaces incomplete: ${set.reason}`;
    case "complete": return null;
  }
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
  interfaces: InterfaceSet;
  /** Declarations the build holds back, as the Target publishes them. */
  holds: readonly DeclaredHold[];
}

export interface BoardViewport {
  x: number;
  y: number;
  zoom: number;
}

type ChangeMark = "added" | "changed" | "moved" | "removed";
export interface DesignBoardProps {
  changes?: {
    cards: ReadonlyMap<string, ChangeMark>;
    links: ReadonlyMap<string, ReadonlyMap<string, ChangeMark>>;
  } | null;
  focusChange?: { id: string };
  operationStatus?(name: string, operation: string): ReactNode;
  scope: DesignScope;
  selectedId: string | null;
  /** The selected interface, apart from its provider component. */
  selectedInterfaceId?: string | null;
  onSelect(id: string | null): void;
  onSelectInterface?(id: string | null): void;
  onOpenComponent(item: StudioItem): void;
  onSelectDependency(dependency: DesignDependency): void;
  positions: CardPositions;
  onMove(page: string, card: string, point: Point): void;
  panMode?: boolean;
  viewport?: BoardViewport | null;
  viewportRestoreKey?: number;
  onViewportChange?(viewport: BoardViewport): void;
  onAutoArrange?(page: string): void;
  onResetLayout?(page: string): void;
}

export interface DesignReviewContext {
  readonly status: "idle" | "loading" | "ready" | "error";
  readonly data: ReviewResponse | null;
  readonly error: string | null;
}

export interface DesignInspectorProps {
  scope: DesignScope;
  selectedId: string | null;
  selectedInterfaceId?: string | null;
  selectedDependency: DesignDependency | null;
  artifact?: ArtifactKind;
  review?: DesignReviewContext;
  onSelect(id: string): void;
  onSelectInterface?(id: string | null): void;
  operationEvidence?(provider: string, interfaceName: string, operation: string): ReactNode;
  onShowAccess?(provider: string, consumer: string | null): void;
}

// The Contract JSON tab shows the parsed node of the selected component, read-only.
export interface ContractJsonProps {
  scope: DesignScope;
  selectedId: string | null;
}

// The one formatter of a signature, for the Whiteboard and the Inspector. It shows what the contract states: omittable
// parameters (`name?`), errors (`throws`), `async`, `planned`, and a missing signature as "not declared".
export function signatureLine({ name, parameters, returns, errors, async, signatureStated, planned }: DesignOperation) {
  const lifecycle = planned ? " «planned»" : "";
  // The contract states no signature: say so. An empty parameter list is a signature (`name()`).
  if (signatureStated === false) {
    const raises = errors?.length ? ` throws ${errors.join(", ")}` : "";
    return `+ ${name} · signature not declared${raises}${async ? " «async»" : ""}${lifecycle}`;
  }
  const args = parameters.map(parameter => {
    const label = parameter.omittable ? `${parameter.name}?` : parameter.name;
    return parameter.type == null ? label : `${label}: ${parameter.type}`;
  }).join(", ");
  const raises = errors?.length ? ` throws ${errors.join(", ")}` : "";
  return `+ ${name}(${args})${returns == null ? "" : `: ${returns}`}${raises}${async ? " «async»" : ""}${lifecycle}`;
}

// Keep the card label and the member lines identical in layout, rendering and inspection.
export function typePresentation(type: DesignDataType) {
  const identity = type.reference ?? type.binding;
  const caption = identity ? `${type.qualifiedName} · ${identity}` : type.qualifiedName;
  const field = (entry: { name: string; type: string; omittable: boolean }) =>
    `${entry.name}${entry.omittable ? "?" : ""}: ${entry.type}`;
  const members = [
    ...(type.projection ? ["All public fields", `Transport: ${type.projection.join(", ") || "none"}`] : []),
    ...(type.openFields ? ["Selected fields only"] : []),
    ...(type.fields ?? []).map(field),
    ...(type.values ?? []).map(value => value.fields.length ? `${value.name}(${value.fields.map(field).join(", ")})` : value.name),
    ...(type.methods ?? []).map(signatureLine),
  ];
  return { caption, members };
}
