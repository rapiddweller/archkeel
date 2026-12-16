// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The validated names, paths and lists of the marker-6 grammar (`archkeel-contract-6`). Each newtype
//! calls the predicate that the grammar already owns (`names.rs`, `policy/reference.rs`): there is one
//! definition of each constraint. The pattern in the schema is a hint written beside the predicate; it
//! never rejects a text that the predicate accepts.

use std::borrow::Cow;

use schemars::{json_schema, JsonSchema, Schema, SchemaGenerator};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::names::{ascii_identifier, component_slug, dotted_name, has_text, public_entry};
use crate::policy::reference::safe;

const BUILTIN: [&str; 6] = ["bool", "integer", "number", "text", "bytes", "unit"];

/// Whether the name is a builtin type.
pub(crate) fn is_builtin(value: &str) -> bool {
    BUILTIN.contains(&value)
}

/// A builtin, a type of this component (`Name`) or a type of another (`component.Name`).
fn type_name(value: &str) -> bool {
    BUILTIN.contains(&value)
        || ascii_identifier(value)
        || value
            .split_once('.')
            .is_some_and(|(component, name)| component_slug(component) && ascii_identifier(name))
}

/// `module.path:Name`: an item, never a bare module path.
fn public_item(value: &str) -> bool {
    value.contains(':') && public_entry(value)
}

/// A provider interface id or an explicit operation in that interface.
fn grant_selector(value: &str) -> bool {
    match value.split_once('.') {
        Some((interface, operation)) => component_slug(interface) && ascii_identifier(operation),
        None => component_slug(value),
    }
}

/// A module path: dotted identifiers, no colon.
fn module_path(value: &str) -> bool {
    !value.contains(':') && dotted_name(value)
}

macro_rules! checked {
    ($(#[$m:meta])* $name:ident, $check:expr, $pattern:expr) => {
        $(#[$m])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub(crate) struct $name(String);
        impl TryFrom<String> for $name {
            type Error = String;
            fn try_from(v: String) -> Result<Self, String> {
                if ($check)(v.as_str()) { Ok(Self(v)) } else { Err(format!("{} does not accept {:?}", stringify!($name), v)) }
            }
        }
        impl $name {
            /// The text of the name.
            pub(crate) fn as_str(&self) -> &str {
                &self.0
            }
        }
        impl From<$name> for String { fn from(v: $name) -> String { v.0 } }
        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> { stringify!($name).into() }
            fn json_schema(_: &mut SchemaGenerator) -> Schema { json_schema!({"type": "string", "pattern": $pattern}) }
        }
    };
}
checked!(
    /// A component or interface id: `component_slug` (names.rs:62-69).
    Slug,
    component_slug,
    r"^[a-z0-9][a-z0-9_-]*$(?!\n)"
);
checked!(
    /// A code name: ASCII identifier (names.rs:30-39).
    Name,
    ascii_identifier,
    r"^[A-Za-z_][A-Za-z0-9_]*$(?!\n)"
);
checked!(
    /// Text that is not blank by Python `strip` (names.rs:14-17; U+001C to U+001F count as space). The pattern lists the White_Space characters itself: `\\s` differs between Python and JavaScript (U+FEFF, U+0085).
    Text,
    has_text,
    r"[^\t-\r \u001c-\u001f\u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]"
);
checked!(
    /// A path below the repository root: `safe` (policy/reference.rs:34). No empty or `.` part, no `..` part, no colon, no backslash.
    SafePath,
    safe,
    r"^(?!/)(?!.*//)(?!.*/$)(?!(.*/)?\.\.?(/|$))[^\\:\u0000]+$(?!\n)"
);
checked!(
    /// A builtin (`bool integer number text bytes unit`), a type of this component (`Name`) or of another (`component.Name`).
    TypeName,
    type_name,
    r"^[A-Za-z_][A-Za-z0-9_]*$(?!\n)|^[a-z0-9][a-z0-9_-]*\.[A-Za-z_][A-Za-z0-9_]*$(?!\n)"
);
checked!(
    /// A binding of an item: `module.path:Name`. A bare module path is not an item (names.rs:47-52, colon required).
    ItemBinding,
    public_item,
    r"^[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z_][A-Za-z0-9_]*)*:[A-Za-z_][A-Za-z0-9_]*$(?!\n)"
);
checked!(
    /// A module path, the unit of a module port: dotted identifiers, no colon.
    ModulePath,
    module_path,
    r"^[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z_][A-Za-z0-9_]*)*$(?!\n)"
);
checked!(
    /// `interface-id` or `interface-id.operation-name`, local to the provider of a grant.
    OperationRef,
    grant_selector,
    r"^[a-z0-9][a-z0-9_-]*(\.[A-Za-z_][A-Za-z0-9_]*)?$(?!\n)"
);

/// A scan root: `.` or a safe path (scan_scope.rs:37-39: `!safe(path) && path != "."` is refused).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(crate) struct RootPath(String);
impl TryFrom<String> for RootPath {
    type Error = String;
    fn try_from(v: String) -> Result<Self, String> {
        if v == "." || safe(&v) {
            Ok(Self(v))
        } else {
            Err(format!("RootPath does not accept {v:?}"))
        }
    }
}
impl RootPath {
    /// The text of the path.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}
impl From<RootPath> for String {
    fn from(v: RootPath) -> String {
        v.0
    }
}
impl JsonSchema for RootPath {
    fn schema_name() -> Cow<'static, str> {
        "RootPath".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"type": "string", "pattern": r"^\.$(?!\n)|^(?!/)(?!.*//)(?!.*/$)(?!(.*/)?\.\.?(/|$))[^\\:\u0000]+$(?!\n)"})
    }
}

/// A list with a lower bound and optional uniqueness, enforced by the reader and written into the schema from the same constants.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Seq<T, const MIN: usize, const UNIQUE: bool>(pub(crate) Vec<T>);
impl<'de, T: Deserialize<'de> + PartialEq, const MIN: usize, const UNIQUE: bool> Deserialize<'de>
    for Seq<T, MIN, UNIQUE>
{
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Vec::<T>::deserialize(d)?;
        if v.len() < MIN {
            return Err(D::Error::custom(format!("at least {MIN} item(s) needed")));
        }
        if UNIQUE && v.iter().enumerate().any(|(i, a)| v[..i].contains(a)) {
            return Err(D::Error::custom("items are not unique"));
        }
        Ok(Self(v))
    }
}
impl<T: Serialize, const MIN: usize, const UNIQUE: bool> Serialize for Seq<T, MIN, UNIQUE> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}
impl<T: JsonSchema, const MIN: usize, const UNIQUE: bool> JsonSchema for Seq<T, MIN, UNIQUE> {
    fn schema_name() -> Cow<'static, str> {
        format!("Seq_{}_{}_{}", T::schema_name(), MIN, UNIQUE).into()
    }
    fn inline_schema() -> bool {
        true
    }
    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        let items = g.subschema_for::<T>();
        let mut s = json_schema!({"type": "array", "items": items});
        if MIN > 0 {
            s.insert("minItems".into(), MIN.into());
        }
        if UNIQUE {
            s.insert("uniqueItems".into(), true.into());
        }
        s
    }
}

/// Reads a present value without accepting `null` (an absent key stays `None`).
pub(crate) fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

pub(crate) fn external_reference<'de, D: Deserializer<'de>>(d: D) -> Result<ItemBinding, D::Error> {
    ItemBinding::deserialize(d)
        .map_err(|error| D::Error::custom(format!("reference must name module:Name. {error}")))
}

/// Keep the authoring index when serde rejects a type before projection.
pub(crate) fn present_types<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Vec<T>>, D::Error> {
    struct Types<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Types<T> {
        type Value = Vec<T>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("an array of type declarations")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let mut types = Vec::new();
            while let Some(ty) = seq
                .next_element()
                .map_err(|error| A::Error::custom(format!("/types/{}: {error}", types.len())))?
            {
                types.push(ty);
            }
            Ok(types)
        }
    }
    d.deserialize_seq(Types(std::marker::PhantomData)).map(Some)
}
