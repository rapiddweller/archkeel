// The closed wire vocabulary comes from native/facts/src/type_shape.rs.
var Shape;
(function (Shape) {
    Shape["Unannotated"] = "unannotated";
    Shape["Nothing"] = "nothing";
    Shape["Primitive"] = "primitive";
    Shape["Dynamic"] = "dynamic";
    Shape["Collection"] = "collection";
    Shape["Union"] = "union";
    Shape["Literal"] = "literal";
    Shape["Annotated"] = "annotated";
    Shape["Named"] = "named";
    Shape["Applied"] = "applied";
    Shape["Forward"] = "forward";
    Shape["Unreadable"] = "unreadable";
})(Shape || (Shape = {}));
var Family;
(function (Family) {
    Family["Sequence"] = "sequence";
    Family["Mapping"] = "mapping";
})(Family || (Family = {}));
var Unreadable;
(function (Unreadable) {
    Unreadable["NotATypeForm"] = "not_a_type_form";
    Unreadable["TextUnwritable"] = "text_unwritable";
    Unreadable["TooDeep"] = "too_deep";
})(Unreadable || (Unreadable = {}));
var BindingKind;
(function (BindingKind) {
    BindingKind["Builtin"] = "builtin";
    BindingKind["Defined"] = "defined";
    BindingKind["Imported"] = "imported";
    BindingKind["Unproven"] = "unproven";
})(BindingKind || (BindingKind = {}));
var Unproven;
(function (Unproven) {
    Unproven["StarImport"] = "star_import";
    Unproven["Hidden"] = "hidden";
    Unproven["NotSole"] = "not_sole";
    Unproven["UnreadImport"] = "unread_import";
    Unproven["Unbound"] = "unbound";
    Unproven["Dotted"] = "dotted";
    Unproven["LazyClassNamespace"] = "lazy_class_namespace";
})(Unproven || (Unproven = {}));
function isBinding(value) {
    if (typeof value !== "object" || value === null || !("binding" in value) ||
        Object.keys(value).length !== 2)
        return false;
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
export function isTypeShape(value) {
    if (typeof value !== "object" || value === null || !("shape" in value))
        return false;
    const keys = Object.keys(value).length;
    if (value.shape === Shape.Unannotated || value.shape === Shape.Nothing)
        return keys === 1;
    if (!("text" in value) || typeof value.text !== "string")
        return false;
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
function isShapeList(value) {
    return Array.isArray(value) && value.every(isTypeShape);
}
