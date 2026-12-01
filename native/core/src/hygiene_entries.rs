// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The two tests of a `public` entry that the interface hygiene reads: a written use and a
//! `public` list. A leaf of `hygiene_interface`; it imports nothing from it.

use archkeel_model::Model;

/// True when a written use of the entry reaches it: its module and its name, or its module alone.
pub(crate) fn written_entry(records: &[(String, String)], entry: &str) -> bool {
    records
        .iter()
        .any(|(module, name)| match entry.split_once(':') {
            Some((entry_module, entry_name)) => module == entry_module && name == entry_name,
            None => module == entry,
        })
}

/// True when the component `owner` lists the name, or its whole module, in `public`.
pub(crate) fn lists_name(model: &Model, owner: &str, module: &str, name: &str) -> bool {
    model.contract().components().iter().any(|component| {
        component.label().as_text() == owner
            && component.public().iter().flatten().any(|entry| {
                entry.as_text() == module || entry.as_text().split_once(':') == Some((module, name))
            })
    })
}
