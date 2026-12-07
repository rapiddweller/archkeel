// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The rules and the declarations of a marker-6 root node. They are the typed definitions that the
//! contract crate already owns: the 13 rule kinds with their typed parameters, and the window
//! approvals, premises and budgets. The marker-6 reader calls the existing rule and declaration
//! readers; it keeps no second definition, and it reads no other marker.

use std::borrow::Cow;

use schemars::{json_schema, JsonSchema, Schema, SchemaGenerator};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::contract::parse_rules;
use crate::declarations::{declarations_object, finish, later_records};
use crate::json::{read, Json};
use crate::model_declarations::Declarations as DeclarationRecords;
use crate::node::NODE_FEATURES;
use crate::rule::Rule;

/// The value as the contract crate's own JSON tree.
fn contract_json<E: serde::de::Error>(value: &Value) -> Result<Json, E> {
    let bytes = serde_json::to_vec(value).map_err(E::custom)?;
    read(&bytes).map_err(|error| E::custom(error.message))
}

/// The rules of a root node: the complete existing catalog, typed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rules(pub(crate) Vec<Rule>);

impl<'de> Deserialize<'de> for Rules {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        match contract_json::<D::Error>(&value)? {
            Json::Array(items) => parse_rules(NODE_FEATURES, &items)
                .map(Self)
                .map_err(|error| D::Error::custom(error.message)),
            _ => Err(D::Error::custom("rules must be an array")),
        }
    }
}

impl Serialize for Rules {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        crate::node_write::Rules(&self.0).serialize(serializer)
    }
}

impl JsonSchema for Rules {
    fn schema_name() -> Cow<'static, str> {
        "Rules".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"x-existing": "rules"})
    }
}

/// The declarations of a root node: window approvals, premises, budgets, reach, public API and
/// module grants.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Declarations(
    pub(crate) DeclarationRecords,
    /// The shape of `uml` as written: a document that keeps it serializes back to the same form.
    pub(crate) Option<crate::node_uml::UmlPresence>,
);

impl<'de> Deserialize<'de> for Declarations {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let json = contract_json::<D::Error>(&value)?;
        let read_all = || -> Result<Declarations, crate::error::ParseError> {
            let object = declarations_object(&json)?;
            let records = finish(object, later_records(object, NODE_FEATURES)?)?;
            let uml = crate::json::field(object, "uml")
                .map(crate::node_uml::read)
                .transpose()?;
            Ok(Declarations(records, uml))
        };
        read_all().map_err(|error| D::Error::custom(error.message))
    }
}

impl Serialize for Declarations {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        crate::node_write::Declarations(&self.0, self.1.as_ref()).serialize(serializer)
    }
}

impl JsonSchema for Declarations {
    fn schema_name() -> Cow<'static, str> {
        "Declarations".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"x-existing": "declarations"})
    }
}
