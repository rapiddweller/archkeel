// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Match a written use to a lifecycle entry for interface hygiene.

/// True when a written use of the entry reaches it: its module and its name, or its module alone.
pub(crate) fn written_entry(records: &[(String, String)], entry: &str) -> bool {
    records
        .iter()
        .any(|(module, name)| match entry.split_once(':') {
            Some((entry_module, entry_name)) => module == entry_module && name == entry_name,
            None => module == entry,
        })
}
