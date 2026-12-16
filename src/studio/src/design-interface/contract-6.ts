// Generated from schema/archkeel-contract-6.schema.json. Do not edit; not versioned.

export type Slug = string;
export type Name = string;
/**
 * A declaration that exists in the contract but not yet in code (component.rs:57-65). Absent: built.
 */
export type Lifecycle = "planned";
export type TypeExpr = TypeName | Optional | List | SetOf | Map_ | ResultOf | Tuple;
export type TypeName = string;
/**
 * A non-callable export that is authorized by name. `methods` reuse the operation model (name, signature, errors, async, lifecycle, binding): there is no second model for methods. The kind decides which keys exist.
 */
export type DataType =
  | {
      kind: "record";
      name: Name;
      binding?: ItemBinding;
      lifecycle?: Lifecycle;
      /**
       * @minItems 1
       */
      methods?: [Operation, ...Operation[]];
      /**
       * @minItems 1
       */
      fields: [Field, ...Field[]];
    }
  | {
      kind: "enumeration";
      name: Name;
      binding?: ItemBinding;
      lifecycle?: Lifecycle;
      /**
       * @minItems 1
       */
      methods?: [Operation, ...Operation[]];
      /**
       * @minItems 1
       */
      values: [EnumValue, ...EnumValue[]];
    }
  | {
      kind: "external";
      name: Name;
      reference: ItemBinding;
    }
  | {
      kind: "alias";
      name: Name;
      binding: ItemBinding;
    }
  | {
      kind: "opaque";
      name: Name;
      binding?: ItemBinding;
      lifecycle?: Lifecycle;
      /**
       * @minItems 1
       */
      methods?: [Operation, ...Operation[]];
    };
export type ItemBinding = string;
/**
 * One value of an enumeration: a bare name, or a name that carries fields (a sum type; a tuple payload is one field named `value`).
 */
export type EnumValue = Name | Variant;
export type Text = string;
export type DecidedBy = "architect" | "agent";
export type OperationRef = string;
export type ModulePath = string;

/**
 * REVIEW ONLY. Entry points #/$defs/RootNode (repository root), #/$defs/ChildNode (every other file) and #/$defs/LayoutFile (.archkeel.layout.json); the path decides. The schema is a necessary-condition filter: patterns are HINTS written beside the reader predicates (copied from native/contract/src/names.rs and policy/reference.rs); parity.py runs the corpus through predicate, pattern and today's Core. Rule kinds and fields come from archkeel_contract::rule_forms().
 */
export interface ContractParts {
  interface?: Interface;
  data_type?: DataType;
  grant?: Grant;
}
export interface Interface {
  id: Slug;
  /**
   * An empty list requires at least one member grant in `uses`.
   */
  operations: Operation[];
  /**
   * Explicit member grants on types of this component. Only a whole-interface selector grants them.
   *
   * @minItems 1
   */
  uses?: [Use, ...Use[]];
}
export interface Operation {
  name: Name;
  /**
   * Explicit binding. Absent: the binding derives from the declared name and the language rules (one unique result), else it is required (Core, SM14).
   */
  binding?: string;
  lifecycle?: Lifecycle;
  /**
   * `true`: the caller receives the reply later (promise, future, HTTP reply). `returns` is the value of the reply; a failure is the second element of a `result` return type.
   */
  async?: boolean;
  signature?: Signature;
  /**
   * Only when `returns` is not a `result`.
   *
   * @minItems 1
   */
  errors?: [TypeExpr, ...TypeExpr[]];
}
/**
 * Both keys or none: a half signature cannot be written.
 */
export interface Signature {
  parameters: Parameter[];
  returns: TypeExpr;
}
export interface Parameter {
  name: Name;
  type: TypeExpr;
  /**
   * `true`: the argument may be left out. Default: it must be given. `optional<T>` stays "the value may be null".
   */
  omittable?: boolean;
}
export interface Optional {
  optional: TypeExpr;
}
export interface List {
  list: TypeExpr;
}
export interface SetOf {
  set: TypeExpr;
}
export interface Map_ {
  /**
   * @minItems 2
   * @maxItems 2
   */
  map: [TypeExpr, TypeExpr];
}
export interface ResultOf {
  /**
   * @minItems 2
   * @maxItems 2
   */
  result: [TypeExpr, TypeExpr];
}
export interface Tuple {
  /**
   * @minItems 2
   */
  tuple: [TypeExpr, TypeExpr, ...TypeExpr[]];
}
/**
 * The members of one provider type that the consumer may use: methods, fields or variants. Without an entry the consumer may name and pass the type, and use no member.
 */
export interface Use {
  type: Name;
  members: Name[];
}
export interface Field {
  name: Name;
  type: TypeExpr;
  /**
   * `true`: the key may be absent. Default: it must be present. `optional<T>` stays "the value may be null".
   */
  omittable?: boolean;
}
export interface Variant {
  name: Name;
  /**
   * @minItems 1
   */
  fields: [Field, ...Field[]];
}
export interface Grant {
  component: Slug;
  rationale: Text;
  decided_by?: DecidedBy;
  /**
   * A declaration that exists in the contract but not yet in code (component.rs:57-65). Absent: built.
   */
  lifecycle?: "planned";
  /**
   * Required. Select an entire `interface` or one `interface.operation`. An entire interface grants its active operations with explicit bindings and its declared member uses. `[]` grants neither.
   */
  through: OperationRef[];
  /**
   * `required`: the consumer must use this provider by design. Absent: the grant only allows. Observed use is a fact, not an obligation.
   */
  obligation?: "required";
  /**
   * @minItems 1
   */
  modules?: [ModulePath, ...ModulePath[]];
  /**
   * Transport these provider types without granting any members.
   *
   * @minItems 1
   */
  types?: [Name, ...Name[]];
  /**
   * @minItems 1
   */
  uses?: [Use, ...Use[]];
  /**
   * Published constants of the provider, by their declared names.
   *
   * @minItems 1
   */
  constants?: [Name, ...Name[]];
}
