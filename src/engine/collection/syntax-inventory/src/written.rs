// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The names of one file that can hide the package of a type written in full (JLS 6.4.2).
use super::declaration::Declaration;
use archkeel_facts::envelope::Evidence;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct File {
    /// Single-type imports, variables, parameters, type parameters and local types.
    hidden: BTreeSet<String>,
    /// An import on demand can bring a name that hides a package. An escape, a CR or parser
    /// recovery can hide a declaration of this file.
    pub(super) uncertain: bool,
    /// The types written in full, until every name of the file is known.
    pub(super) qualified: Vec<(String, Evidence)>,
}

impl File {
    /// Keep the simple name of a single-type import.
    pub(super) fn import(&mut self, written: &str) {
        let simple = written.rsplit('.').next().unwrap_or(written).trim();
        self.hidden.insert(simple.to_owned());
    }

    /// Keep a written name that publishes no symbol. False if `site` is another declaration.
    pub(super) fn keep(
        &mut self,
        site: &Declaration,
        name: &str,
        evidence: impl Fn() -> Result<Evidence, String>,
    ) -> Result<bool, String> {
        match site {
            Declaration::HiddenName(_) => {
                self.hidden.insert(name.to_owned());
            }
            Declaration::ImportOnDemand(_) => self.uncertain = true,
            Declaration::QualifiedType(_) => self.qualified.push((name.to_owned(), evidence()?)),
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Whether a name of this file can hide the package that starts the written path. In an
    /// uncertain file the path itself can be part of a comment.
    pub(super) fn hides_package(&self, written: &str) -> bool {
        self.uncertain
            || self
                .hidden
                .contains(written.split('.').next().unwrap_or(written))
    }
}
