// The closed wire vocabulary comes from native/facts/src/type_shape.rs.
enum Shape {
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
}

enum Unreadable {
  NotATypeForm = "not_a_type_form",
  TextUnwritable = "text_unwritable",
  TooDeep = "too_deep",
}

enum BindingKind {
  Builtin = "builtin",
  Defined = "defined",
  Imported = "imported",
  Unproven = "unproven",
}

enum Unproven {
  StarImport = "star_import",
  Hidden = "hidden",
  NotSole = "not_sole",
  UnreadImport = "unread_import",
  Unbound = "unbound",
  Dotted = "dotted",
  LazyClassNamespace = "lazy_class_namespace",
}

type Binding =
  | { binding: BindingKind.Builtin | BindingKind.Defined | BindingKind.Imported; target: string }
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

function isBinding(value: unknown): value is Binding {
  if (typeof value !== "object" || value === null || !("binding" in value) ||
      Object.keys(value).length !== 2) return false;
  switch (value.binding) {
    case BindingKind.Builtin:
    case BindingKind.Defined:
    case BindingKind.Imported:
      return "target" in value && typeof value.target === "string";
    case BindingKind.Unproven:
      return "cause" in value && Object.values(Unproven).some(cause => cause === value.cause);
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
