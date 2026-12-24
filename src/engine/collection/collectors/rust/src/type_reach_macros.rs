// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read what the compiler driver found in the expansion of each written macro call.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::Value;

/// Where a macro call is written: file, line and column of the first name in its path.
pub(crate) type Place = (String, i64, i64);

/// The results that `tools/rustc-facts/src/written_macro.rs` states.
#[derive(Clone, Copy, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
enum Found {
    Site,
    Language,
    StandardLibrary,
    OutsideCrate,
    SameModule,
    NotBuilt,
    Unread,
}

#[derive(Default)]
pub(crate) struct MacroCalls(BTreeMap<Place, BTreeSet<Found>>);

impl MacroCalls {
    pub(crate) fn read(&mut self, record: &Value, names: &[String]) -> Option<()> {
        let number = |key| record.get(key)?.as_i64();
        let found: BTreeSet<Found> = BTreeSet::deserialize(record.get("found")?).ok()?;
        let file = usize::try_from(number("file")?).ok()?;
        let place = (names.get(file)?.clone(), number("line")?, number("col")?);
        self.0.entry(place).or_default().extend(found);
        Some(())
    }

    pub(crate) fn examine<'a>(all: impl Iterator<Item = &'a Self>) -> Examined {
        let mut calls: BTreeMap<&Place, bool> = BTreeMap::new();
        for (place, found) in all.flat_map(|calls| &calls.0) {
            let read = !found.is_empty() && !found.contains(&Found::Unread);
            *calls.entry(place).or_insert(true) &= read;
        }
        let mut examined = Examined::default();
        for (place, read) in calls {
            let places = if read {
                &mut examined.read
            } else {
                &mut examined.unread
            };
            places.insert(place.clone());
        }
        examined
    }
}

/// The macro calls of the compiler, joined over the configurations.
#[derive(Default)]
pub(crate) struct Examined {
    /// Every configuration that names the call states a result and skips no node.
    pub(crate) read: BTreeSet<Place>,
    /// Some configuration skipped a node or found nothing.
    pub(crate) unread: BTreeSet<Place>,
    /// The files that only another platform builds. A platform row covers them.
    pub(crate) unopened: BTreeSet<String>,
}

impl Examined {
    /// The files in which the compiler expanded a macro call.
    pub(crate) fn opened(&self) -> BTreeSet<&str> {
        (self.read.iter().chain(&self.unread))
            .map(|(file, _, _)| file.as_str())
            .collect()
    }
}
