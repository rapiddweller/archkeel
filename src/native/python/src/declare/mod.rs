// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Python definition identities and name visibility (AD-518).

use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::nested::VisibilityDetail;

use crate::module::definition::Def;
use crate::module::{Location, Module};

pub(crate) fn visibility(name: &str) -> VisibilityDetail {
    let special = name.starts_with("__") && name.ends_with("__") && name.chars().count() > 4;
    let private = name.starts_with('_') && !special;
    VisibilityDetail {
        kind: if private { "private" } else { "public" }.to_owned(),
        basis: "convention".to_owned(),
        spelling: name.to_owned(),
    }
}

/// `definition_id`: the qualified name and the location of the `def` or `class` keyword.
pub(crate) fn definition_id(module: &Module, def: Def<'_>, qualname: &str) -> String {
    let Location { line, column, .. } = module.location(&def.range(module.text()));
    stable_id(
        "SYM",
        &[
            Part::Text(qualname),
            Part::Text(&module.rel),
            Part::Number(line),
            Part::Number(column),
        ],
    )
}
