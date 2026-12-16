// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The marker-6 node grammar (`archkeel-contract-6`) as Rust types: the reader and the source of the
//! generated schema. Rust is the grammar authority; the schema is generated from these types and is not
//! a second definition. The rules and the declarations are the typed catalog that the contract crate
//! already owns (13 rule kinds, window approvals, premises, budgets), read by its own readers.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::node6_names::{
    present, ItemBinding, ModulePath, Name, OperationRef, RootPath, SafePath, Seq, Slug, Text,
    TypeName,
};
use crate::node6_rules::{Declarations, Rules};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum TypeExpr {
    Name(TypeName),
    Optional(Optional),
    List(List),
    Set(SetOf),
    Map(Map_),
    Result(ResultOf),
    Tuple(Tuple),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Optional {
    pub(crate) optional: Box<TypeExpr>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct List {
    pub(crate) list: Box<TypeExpr>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetOf {
    pub(crate) set: Box<TypeExpr>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Map_ {
    pub(crate) map: (Box<TypeExpr>, Box<TypeExpr>),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ResultOf {
    pub(crate) result: (Box<TypeExpr>, Box<TypeExpr>),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Tuple {
    pub(crate) tuple: Seq<TypeExpr, 2, false>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Parameter {
    pub(crate) name: Name,
    #[serde(rename = "type")]
    pub(crate) ty: TypeExpr,
    /// `true`: the argument may be left out. Default: it must be given. `optional<T>` stays "the value may be null".
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "bool")]
    pub(crate) omittable: Option<bool>,
}

/// Both keys or none: a half signature cannot be written.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Signature {
    pub(crate) parameters: Vec<Parameter>,
    pub(crate) returns: TypeExpr,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Operation {
    pub(crate) name: Name,
    /// Explicit binding. Absent: the binding derives from the declared name and the language rules (one unique result), else it is required (Core, SM14).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "ItemBinding")]
    pub(crate) binding: Option<ItemBinding>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "Lifecycle")]
    pub(crate) lifecycle: Option<Lifecycle>,
    /// `true`: the caller receives the reply later (promise, future, HTTP reply). `returns` is the value of the reply; a failure is the second element of a `result` return type.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[serde(rename = "async")]
    #[schemars(with = "bool")]
    pub(crate) is_async: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "Signature")]
    pub(crate) signature: Option<Signature>,
    /// Only when `returns` is not a `result`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "Seq<TypeExpr, 1, false>")]
    pub(crate) errors: Option<Seq<TypeExpr, 1, false>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend(
    "if" = serde_json::json!({"properties": {"operations": {"maxItems": 0}}}),
    "then" = serde_json::json!({
        "required": ["uses"],
        "properties": {"uses": {"contains": {"properties": {"members": {"minItems": 1}}}}}
    })
))]
pub(crate) struct Interface {
    pub(crate) id: Slug,
    /// An empty list requires at least one member grant in `uses`.
    pub(crate) operations: Seq<Operation, 0, false>,
    /// Explicit member grants on types of this component. Only a whole-interface selector grants them.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "Seq<Use, 1, false>")]
    pub(crate) uses: Option<Seq<Use, 1, false>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Field {
    pub(crate) name: Name,
    #[serde(rename = "type")]
    pub(crate) ty: TypeExpr,
    /// `true`: the key may be absent. Default: it must be present. `optional<T>` stays "the value may be null".
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "bool")]
    pub(crate) omittable: Option<bool>,
}

/// One value of an enumeration: a bare name, or a name that carries fields (a sum type; a tuple payload is one field named `value`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum EnumValue {
    Plain(Name),
    Carrying(Variant),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Variant {
    pub(crate) name: Name,
    pub(crate) fields: Seq<Field, 1, false>,
}

/// A non-callable export that is authorized by name. `methods` reuse the operation model (name, signature, errors, async, lifecycle, binding): there is no second model for methods. The kind decides which keys exist.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum DataType {
    Record {
        name: Name,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        #[schemars(with = "ItemBinding")]
        binding: Option<ItemBinding>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        #[schemars(with = "Lifecycle")]
        lifecycle: Option<Lifecycle>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        #[schemars(with = "Seq<Operation, 1, false>")]
        methods: Option<Seq<Operation, 1, false>>,
        fields: Seq<Field, 1, false>,
    },
    Enumeration {
        name: Name,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        #[schemars(with = "ItemBinding")]
        binding: Option<ItemBinding>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        #[schemars(with = "Lifecycle")]
        lifecycle: Option<Lifecycle>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        #[schemars(with = "Seq<Operation, 1, false>")]
        methods: Option<Seq<Operation, 1, false>>,
        values: Seq<EnumValue, 1, false>,
    },
    External {
        name: Name,
        #[serde(deserialize_with = "crate::node6_names::external_reference")]
        #[schemars(with = "ItemBinding")]
        reference: ItemBinding,
    },
    /// The binding of a type alias. It grants no access to the target or its members.
    Alias { name: Name, binding: ItemBinding },
    Opaque {
        name: Name,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        #[schemars(with = "ItemBinding")]
        binding: Option<ItemBinding>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        #[schemars(with = "Lifecycle")]
        lifecycle: Option<Lifecycle>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        #[schemars(with = "Seq<Operation, 1, false>")]
        methods: Option<Seq<Operation, 1, false>>,
    },
}

/// A published value (constant) that is authorized by name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Constant {
    pub(crate) name: Name,
    #[serde(rename = "type")]
    pub(crate) ty: TypeExpr,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "Lifecycle")]
    pub(crate) lifecycle: Option<Lifecycle>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "ItemBinding")]
    pub(crate) binding: Option<ItemBinding>,
}

/// A declaration that exists in the contract but not yet in code (component.rs:57-65). Absent: built.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Lifecycle {
    Planned,
}

/// A positive architectural obligation on a grant: the consumer MUST use the provider by design. Absent: the grant only ALLOWS access.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Obligation {
    Required,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum DecidedBy {
    Architect,
    Agent,
}

/// The members of one provider type that the consumer may use: methods, fields or variants. Without an entry the consumer may name and pass the type, and use no member.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Use {
    #[serde(rename = "type")]
    pub(crate) ty: Name,
    pub(crate) members: Seq<Name, 0, true>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Grant {
    pub(crate) component: Slug,
    pub(crate) rationale: Text,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "DecidedBy")]
    pub(crate) decided_by: Option<DecidedBy>,
    /// `planned`: the grant (or the obligation) exists in the contract but not yet in code.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "Lifecycle")]
    pub(crate) lifecycle: Option<Lifecycle>,
    /// Required. Select an entire `interface` or one `interface.operation`. An entire interface grants its active operations with explicit bindings and its declared member uses. `[]` grants neither.
    pub(crate) through: Seq<OperationRef, 0, true>,
    /// `required`: the consumer must use this provider by design. Absent: the grant only allows. Observed use is a fact, not an obligation.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "Obligation")]
    pub(crate) obligation: Option<Obligation>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "Seq<ModulePath, 1, true>")]
    pub(crate) modules: Option<Seq<ModulePath, 1, true>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "Seq<Use, 1, false>")]
    pub(crate) uses: Option<Seq<Use, 1, false>>,
    /// Published constants of the provider, by their declared names.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "Seq<Name, 1, true>")]
    pub(crate) constants: Option<Seq<Name, 1, true>>,
}

/// The measuring area. It is not ownership. `language` is any text: the collector checks its vocabulary (scan_scope.rs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scan {
    /// The three fields `language`, `roots` and `namespace` are stated together or not at all: a root that only
    /// excludes directories from the node walk states no measuring area.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub(crate) language: Option<Text>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub(crate) roots: Option<Seq<RootPath, 1, true>>,
    /// Any string: the collector checks the vocabulary when it uses the scope (collect/src/config.rs:346). scan_scope.rs:44 reads a plain string.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub(crate) namespace: Option<String>,
    /// Repository-relative directories that the WALK OF THE CONTRACT NODES skips: a test fixture that holds its own
    /// root contract, an installed package tree, a build output. It hides no code from any rule: the code scan reads
    /// the roots of each part's `archkeel.toml`. A path that does not exist is no error.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub(crate) exclude: Option<Seq<SafePath, 1, true>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "SafePath")]
    pub(crate) tsconfig: Option<SafePath>,
}

/// The measuring area of a child node (OD-4). It is not ownership and carries no `exclude` (node-walk
/// exclusions live on the root node only).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChildScan {
    pub(crate) language: Text,
    pub(crate) roots: Seq<RootPath, 1, true>,
    /// Any string: the collector checks the vocabulary when it uses the scope (collect/src/config.rs:346).
    pub(crate) namespace: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    #[schemars(with = "SafePath")]
    pub(crate) tsconfig: Option<SafePath>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub(crate) enum Marker {
    #[serde(rename = "archkeel-contract-6")]
    V6,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub(crate) enum LayoutMarker {
    #[serde(rename = "archkeel-layout-1")]
    V1,
}

macro_rules! node {
    ($(#[$m:meta])* $name:ident { $($extra:tt)* }) => {
        $(#[$m])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub(crate) struct $name {
            pub(crate) schema: Marker,
            pub(crate) id: Slug,
            pub(crate) responsibilities: Seq<Text, 0, true>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Seq<Text, 0, true>")]
            pub(crate) forbidden_responsibilities: Option<Seq<Text, 0, true>>,
            /// The layer of the component. Kept: `layer_order` (a rule of the catalog) reads it; its own `components` field only names components.
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Text")]
            pub(crate) layer: Option<Text>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Vec<Interface>")]
            pub(crate) provides: Option<Vec<Interface>>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::node6_names::present_types")] #[schemars(with = "Vec<DataType>")]
            pub(crate) types: Option<Vec<DataType>>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Vec<Constant>")]
            pub(crate) constants: Option<Vec<Constant>>,
            /// Whole-module ports: a module path that other components may import as a module object (TypeScript forms).
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Seq<ModulePath, 1, true>")]
            pub(crate) modules: Option<Seq<ModulePath, 1, true>>,
            /// Repository-relative files or directory trees. Replaces implicit directory ownership. An empty list owns nothing.
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Seq<SafePath, 0, true>")]
            pub(crate) owns: Option<Seq<SafePath, 0, true>>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Lifecycle")]
            pub(crate) lifecycle: Option<Lifecycle>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "DecidedBy")]
            pub(crate) decided_by: Option<DecidedBy>,
            #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Vec<Grant>")]
            pub(crate) requires: Option<Vec<Grant>>,
            $($extra)*
        }
    };
}
node!(/// A `.archkeel.json` below the repository root.
ChildNode {
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "ChildScan")]
    pub(crate) scan: Option<ChildScan>,
});
node!(/// The `.archkeel.json` at the repository root: adds the measuring area and the rules.
RootNode {
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "crate::ContractMode")]
    pub(crate) contract_mode: Option<crate::ContractMode>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Scan")]
    pub(crate) scan: Option<Scan>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Rules")]
    pub(crate) rules: Option<Rules>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")] #[schemars(with = "Declarations")]
    pub(crate) declarations: Option<Declarations>,
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Position {
    pub(crate) id: Slug,
    pub(crate) x: f64,
    pub(crate) y: f64,
}
/// Layout only, in its own file `.archkeel.layout.json` beside the node: outside the revision digest of the contract.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LayoutFile {
    pub(crate) schema: LayoutMarker,
    pub(crate) positions: Vec<Position>,
}
