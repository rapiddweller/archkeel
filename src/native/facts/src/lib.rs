// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one typed definition of each collector fact that crosses the process boundary (AD-345).
//!
//! A collector builds these types, and the same types give two JSON forms:
//!
//! 1. The protocol 9 wire (`serde::Serialize`). For the native TypeScript collector it is
//!    byte-equal to the reply of today, so it adopts the types without a change of the wire. A
//!    Python or Dart reply decodes and encodes to an equal value, not to equal bytes: Python sorts
//!    the keys, and the types write them in the order of the declaration.
//!
//! `schema::schema` generates the JSON schema of the wire from the types. The committed schema
//! never changes: a change of a type that changes the schema fails `schema_tests`.
//!
//! The vocabularies are closed enums. A value that the protocol does not know is an error, not a
//! string. A field that the wire always writes, also as `null`, must be present. The ids have no
//! conversion between them (`ids`).

// AD-327: a public item that no other crate can reach is a lie in a library.
#![deny(unreachable_pub)]

#[cfg(test)]
mod construct_golden_tests;

#[macro_use]
mod macros;

pub mod data;
pub mod door;
pub mod envelope;
mod envelope_vocab;
pub mod fields;
mod gap;
pub mod identity;
pub mod ids;
pub mod indirect_calls;
pub mod language;
pub mod measures;
pub mod nested;
pub mod nullable;
pub mod page_load;
mod printable;
pub mod profile_traits;
pub mod protocol;
pub mod pyminor;
pub mod pyrepr;
pub mod reason;
mod record;
pub mod request;
#[cfg(test)]
mod schema;
pub mod sections;
mod skip;
pub mod surveys;
pub mod type_reach;
pub mod type_shape;
pub mod vocab;
mod vocab_constructs;

pub use record::{FactData, Record};
/// The pinned standard-library tables shared by collectors and the store.
pub const STANDARD_LIBRARY: &str = include_str!("standard_library.txt");
/// The pinned SDK libraries that a contract can forbid by name although no scan lists them as a
/// module, one `owner name` pair on each line: the `sdk_libraries` of the Dart profile of release
/// 4.0.1 (`ir/profiles.py`). A reply names its owner through its standard library key (AD-688).
pub const SDK_LIBRARIES: &str = include_str!("sdk_libraries.txt");
/// Parse an `owner name` table (such as `STANDARD_LIBRARY` or `SDK_LIBRARIES`) into `(owner, name)` pairs.
pub fn owner_table_rows(table: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    table.lines().filter_map(|line| line.split_once(' '))
}

/// Public class identities exported by the exact library version. No family fallback.
pub fn pinned_types(owner_key: &str) -> Vec<&'static str> {
    owner_table_rows(include_str!("standard_types.txt"))
        .filter_map(|(owner, name)| (owner == owner_key).then_some(name))
        .collect()
}

/// Read one exact pinned list. The caller decides what to do when its owner key is absent.
pub fn pinned_names(owner_key: &str) -> Option<Vec<&'static str>> {
    let names: Vec<_> = owner_table_rows(STANDARD_LIBRARY)
        .filter_map(|(owner, name)| (owner == owner_key).then_some(name))
        .collect();
    (!names.is_empty()).then_some(names)
}

pub use sections::{
    BindingFact, CallFact, CommonData, ConstructFact, GapFact, ImportFact, IntoSection,
    ReferenceFact, Section, SymbolFact,
};

/// The provenance of a linked native collector of `profile` (a variant of
/// [`envelope::Profile`]). The four values come from the build script of the crate that calls it:
/// `env!` expands where the macro expands.
#[macro_export]
macro_rules! native_provenance {
    ($profile:ident) => {
        $crate::envelope::Provenance::native(
            $crate::envelope::Profile::$profile,
            (env!("ARCHKEEL_VERSION"), env!("ARCHKEEL_CODE_DIGEST")),
            (
                env!("ARCHKEEL_RUSTC_VERSION"),
                env!("CARGO_PKG_RUST_VERSION"),
            ),
        )
    };
}

#[cfg(test)]
mod tests {
    use super::pinned_names;

    #[test]
    fn pinned_names_distinguishes_versions_from_absent_owners() {
        assert!(pinned_names("archkeel-python-analyzer@3.12").is_some_and(|n| n.contains(&"os")));
        let older = pinned_names("archkeel-python-analyzer@3.13").unwrap();
        let newer = pinned_names("archkeel-python-analyzer@3.14").unwrap();
        assert!(older.contains(&"os") && newer.contains(&"os"));
        assert!(!older.contains(&"compression"));
        assert!(newer.contains(&"compression"));
        assert!(!older.contains(&"requests") && !newer.contains(&"requests"));
        assert!(pinned_names("archkeel-python-analyzer@3.10").is_none());
    }
}
