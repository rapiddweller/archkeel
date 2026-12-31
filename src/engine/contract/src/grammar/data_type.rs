// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Data type grammar definitions (`Field`, `EnumValue`, `Variant`, `DataType`).

use super::{present, ItemBinding, Lifecycle, Name, Operation, Seq, TypeExpr};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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
    #[schemars(extend(
        "if" = serde_json::json!({"required":["projection"]}),
        "then" = serde_json::json!({"required":["binding"],"not":{"anyOf":[{"required":["fields"]},{"required":["lifecycle"]},{"required":["open_fields"]}]}}),
        "else" = serde_json::json!({"required":["fields"]})
    ))]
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
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        #[schemars(with = "Seq<Field, 1, false>")]
        fields: Option<Seq<Field, 1, false>>,
        /// `true`: `fields` names a selected subset; extra public fields are allowed. Absent: closed full shape.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        #[schemars(with = "bool", extend("const" = true))]
        open_fields: Option<bool>,
        /// Local transport references of an open public field surface.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        #[schemars(with = "Seq<Name, 0, true>")]
        projection: Option<Seq<Name, 0, true>>,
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
        #[serde(deserialize_with = "crate::grammar::names::external_reference")]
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
