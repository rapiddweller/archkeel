// The closed wire vocabulary comes from native/facts/src/type_shape.rs.
export enum Shape {
  Unannotated = "unannotated",
  Nothing = "nothing",
  Primitive = "primitive",
  Dynamic = "dynamic",
  Collection = "collection",
  Union = "union",
  Literal = "literal",
  Annotated = "annotated",
  Named = "named",
  Applied = "applied",
  Forward = "forward",
  Unreadable = "unreadable",
}

enum Family {
  Sequence = "sequence",
  Mapping = "mapping",
  Tuple = "tuple",
}

enum Unreadable {
  NotATypeForm = "not_a_type_form",
  TextUnwritable = "text_unwritable",
  TooDeep = "too_deep",
}

export enum BindingKind {
  Builtin = "builtin",
  Defined = "defined",
  Imported = "imported",
  Unproven = "unproven",
}

export enum Unproven {
  StarImport = "star_import",
  Hidden = "hidden",
  NotSole = "not_sole",
  UnreadImport = "unread_import",
  Unbound = "unbound",
  Dotted = "dotted",
  LazyClassNamespace = "lazy_class_namespace",
  MissingCompilerEvidence = "missing_compiler_evidence",
  MissingDefinition = "missing_definition",
  UnsupportedForm = "unsupported_form",
  GenericParameter = "generic_parameter",
  TraitSelf = "trait_self",
  AssociatedType = "associated_type",
}

type Binding =
  | { binding: BindingKind.Builtin | BindingKind.Imported; target: string }
  | { binding: BindingKind.Defined; target: string; definition_id?: string; definition_element?: string }
  | { binding: BindingKind.Unproven; cause: Unproven };

export type TypeShape =
  | { shape: Shape.Unannotated | Shape.Nothing }
  | { shape: Shape.Primitive | Shape.Dynamic; text: string; name: string }
  | { shape: Shape.Collection; text: string; family: Family; name: string; args: TypeShape[]; open_end: boolean }
  | { shape: Shape.Union; text: string; arms: TypeShape[] }
  | { shape: Shape.Literal; text: string; plain: boolean }
  | { shape: Shape.Annotated; text: string; inner: TypeShape }
  | { shape: Shape.Named; text: string; binding: Binding }
  | { shape: Shape.Applied; text: string; head: TypeShape; args: TypeShape[] }
  | { shape: Shape.Forward; text: string }
  | { shape: Shape.Unreadable; text: string; cause: Unreadable };

const definedFields = new Set(["binding", "target", "definition_id", "definition_element"]);

function isBinding(value: unknown): value is Binding {
  if (typeof value !== "object" || value === null || !("binding" in value)) return false;
  const keys = Object.keys(value);
  switch (value.binding) {
    case BindingKind.Builtin:
    case BindingKind.Imported:
      return keys.length === 2 && "target" in value && typeof value.target === "string";
    case BindingKind.Defined: {
      const hasId = "definition_id" in value;
      const hasElement = "definition_element" in value;
      return keys.every(key => definedFields.has(key)) &&
        "target" in value && typeof value.target === "string" &&
        (!hasId || typeof value.definition_id === "string") &&
        (!hasElement || (hasId && typeof value.definition_element === "string" && value.definition_element !== ""));
    }
    case BindingKind.Unproven:
      return keys.length === 2 && "cause" in value &&
        Object.values(Unproven).some(cause => cause === value.cause);
    default:
      return false;
  }
}

export function isTypeShape(value: unknown): value is TypeShape {
  if (typeof value !== "object" || value === null || !("shape" in value)) return false;
  const keys = Object.keys(value).length;
  if (value.shape === Shape.Unannotated || value.shape === Shape.Nothing) return keys === 1;
  if (!("text" in value) || typeof value.text !== "string") return false;
  switch (value.shape) {
    case Shape.Primitive:
    case Shape.Dynamic:
      return keys === 3 && "name" in value && typeof value.name === "string";
    case Shape.Collection:
      return keys === 6 && "name" in value && typeof value.name === "string" &&
        "family" in value && Object.values(Family).some(family => family === value.family) &&
        "open_end" in value && typeof value.open_end === "boolean" &&
        "args" in value && isShapeList(value.args);
    case Shape.Union:
      return keys === 3 && "arms" in value && isShapeList(value.arms);
    case Shape.Literal:
      return keys === 3 && "plain" in value && typeof value.plain === "boolean";
    case Shape.Annotated:
      return keys === 3 && "inner" in value && isTypeShape(value.inner);
    case Shape.Named:
      return keys === 3 && "binding" in value && isBinding(value.binding);
    case Shape.Applied:
      return keys === 4 && "head" in value && isTypeShape(value.head) &&
        "args" in value && isShapeList(value.args);
    case Shape.Forward:
      return keys === 2;
    case Shape.Unreadable:
      return keys === 3 && "cause" in value && Object.values(Unreadable).some(cause => cause === value.cause);
    default:
      return false;
  }
}

function isShapeList(value: unknown): boolean {
  return Array.isArray(value) && value.every(isTypeShape);
}

export type ShapeLink =
  | { text: string; kind: BindingKind.Defined; target?: string }
  | { text: string; kind: BindingKind.Imported | BindingKind.Builtin }
  | { text: string; kind: BindingKind.Unproven; cause: Unproven };

export function shapeLinks(shape: TypeShape): ShapeLink[] {
  switch (shape.shape) {
    case Shape.Named: {
      const { binding, text } = shape;
      switch (binding.binding) {
        case BindingKind.Defined:
          return [{ text, kind: binding.binding, target: binding.definition_element }];
        case BindingKind.Unproven:
          return [{ text, kind: binding.binding, cause: binding.cause }];
        default:
          return [{ text, kind: binding.binding }];
      }
    }
    case Shape.Applied: return [...shapeLinks(shape.head), ...shape.args.flatMap(shapeLinks)];
    case Shape.Collection: return shape.args.flatMap(shapeLinks);
    case Shape.Union: return shape.arms.flatMap(shapeLinks);
    case Shape.Annotated: return shapeLinks(shape.inner);
    default: return [];
  }
}

export function errorType(shape: TypeShape | undefined, index: unknown): TypeShape | undefined {
  if (shape?.shape !== Shape.Applied || typeof index !== "number" ||
      !Number.isInteger(index) || index < 0) return undefined;
  return shape.args[index];
}
