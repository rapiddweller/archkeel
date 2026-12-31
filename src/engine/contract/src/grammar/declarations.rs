// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declared data types, constants, and grant member-use entries of a marker-6 tree, projected
//! as typed data for Eval. The Contract owns what is declared; Eval decides conformity.

use crate::grammar::signatures::DeclaredType;

closed_enum!(
    /// A planned component or declaration owns no module yet.
    Lifecycle {
        /// The item is planned.
        Planned,
    }
);

/// One `grant.uses` entry projected onto a `Requirement`: the provider type and allowed members.
#[derive(Clone, Debug, PartialEq, Eq, ::serde::Serialize, ::schemars::JsonSchema)]
pub struct MemberUse {
    /// The declared provider type name (`Use.type`).
    pub type_name: String,
    /// The provider type's explicit `module:Name` binding, when declared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub type_binding: Option<String>,
    /// The provider type members (fields, variants, or methods) that the consumer may use.
    pub members: Vec<String>,
    /// The provider grants all public fields of this record.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub projection: bool,
}

/// The declared kind of a marker-6 `DataType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclaredTypeKind {
    /// A named type alias. It publishes only the alias binding.
    Alias,
    /// An opaque type whose members are hidden unless explicitly declared as methods.
    Opaque,
    /// A foreign identity. The declaring component does not own it.
    External,
    /// A record type with named fields (closed full shape).
    Record,
    /// A record type whose declared fields are a selected subset; extra public fields are allowed.
    SelectedRecord,
    /// A record without a field shape commitment.
    Projection,
    /// An enumeration type with plain or field-carrying variants.
    Enumeration,
}

/// One declared field of a record type or a carrying enumeration variant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredField {
    /// The name of the field.
    pub name: String,
    /// The declared type of the field.
    pub ty: DeclaredType,
    /// True when the field may be omitted.
    pub omittable: bool,
}

/// One declared variant of an enumeration type: plain (`fields` empty) or carrying fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredVariant {
    /// The name of the variant.
    pub name: String,
    /// The fields carried by the variant (empty for a plain enumeration value).
    pub fields: Vec<DeclaredField>,
}

/// One declared `DataType` of a marker-6 node, projected for Eval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredTypeSpec {
    /// The component that declares the type.
    pub component: String,
    /// The declared type name.
    pub name: String,
    /// The explicit `module:Name` binding, when the contract states one.
    pub binding: Option<String>,
    /// The declared type kind, including the record's shape commitment.
    pub kind: DeclaredTypeKind,
    /// The declared fields of a closed or selected-fields record (empty for a projection).
    pub fields: Vec<DeclaredField>,
    /// The declared variants of an enumeration type (empty for opaque and record types).
    pub variants: Vec<DeclaredVariant>,
    /// Active method names. Only the signature projection carries their signatures.
    pub methods: Vec<String>,
    /// The declared lifecycle, when planned (`None` when built).
    pub lifecycle: Option<Lifecycle>,
}

impl DeclaredTypeSpec {
    /// Return the active method named by this declaration path.
    pub fn declares_method(&self, item: &str) -> Option<&str> {
        if self.lifecycle.is_some() {
            return None;
        }
        let owner = crate::grammar::signatures::Owner::Type(&self.name);
        self.methods
            .iter()
            .find(|name| owner.declaration(name) == item)
            .map(String::as_str)
    }

    /// True for a built type with a declared member surface.
    pub fn checks_members(&self) -> bool {
        self.lifecycle.is_none()
            && (matches!(
                self.kind,
                DeclaredTypeKind::Record
                    | DeclaredTypeKind::SelectedRecord
                    | DeclaredTypeKind::Enumeration
            ) || !self.methods.is_empty())
    }
}

/// One declared `Constant` of a marker-6 node, projected for Eval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredConstant {
    /// The component that declares the constant.
    pub component: String,
    /// The declared constant name.
    pub name: String,
    /// The explicit `module:Name` binding, when the contract states one.
    pub binding: Option<String>,
    /// The declared type of the constant.
    pub ty: DeclaredType,
    /// The declared lifecycle, when planned (`None` when built).
    pub lifecycle: Option<Lifecycle>,
}

#[cfg(test)]
#[path = "../../tests/unit/grammar/record_projection_tests.rs"]
mod record_projection_tests;

#[cfg(test)]
#[path = "../../tests/unit/grammar/selected_record_tests.rs"]
mod selected_record_tests;

#[cfg(test)]
#[path = "../../tests/unit/grammar/declarations_tests.rs"]
mod tests;
