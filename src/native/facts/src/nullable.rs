// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Two value shapes of protocol 9 that `Option` cannot hold.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A field that one producer omits and another writes as `null`. The wire keeps the difference:
/// `Absent` writes no key (with `skip_serializing_if = "Nullable::is_absent"`), `Null` writes `null`.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Nullable<T> {
    /// The key is not in the text.
    #[default]
    Absent,
    /// The key is in the text with the value `null`.
    Null,
    /// The key is in the text with a value.
    Value(T),
}

impl<T> Nullable<T> {
    /// True when the field was absent from the text.
    pub fn is_absent(&self) -> bool {
        matches!(self, Nullable::Absent)
    }
}

impl<T: Serialize> Serialize for Nullable<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Nullable::Value(value) => value.serialize(serializer),
            Nullable::Absent | Nullable::Null => serializer.serialize_none(),
        }
    }
}

/// A key that is present gives `Null` or `Value`; `#[serde(default)]` gives `Absent`.
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Nullable<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match Option::<T>::deserialize(deserializer)? {
            Some(value) => Nullable::Value(value),
            None => Nullable::Null,
        })
    }
}

impl<T: JsonSchema> JsonSchema for Nullable<T> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        Option::<T>::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        Option::<T>::json_schema(generator)
    }
}

/// Read a field that the wire always writes and that can be `null`. With `deserialize_with`, a
/// missing key is a decode error: serde gives `None` for a missing `Option` key otherwise.
pub(crate) fn required<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(deserializer)
}

/// Read an optional field that must be non-null when present.
pub(crate) fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

/// A written constant: a Python or Dart literal of one of the JSON scalar types.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Literal {
    /// A boolean constant.
    Bool(bool),
    /// A whole number constant.
    Integer(i64),
    /// A decimal number constant.
    Float(f64),
    /// A text constant.
    Text(String),
}
