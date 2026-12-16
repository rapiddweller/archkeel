// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check the independent file selection and retain all read failures (AD-1870).

use archkeel_contract::FileSize;
use archkeel_facts::data::file_sizes::FileSizes;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_model::Reason;

use crate::violation::{Check, OversizedFile, Violation};

pub(crate) fn check(rule: &FileSize, sizes: Option<&FileSizes>) -> Check {
    let id = rule.head().id().as_text();
    let Some(sizes) = sizes else {
        return Check {
            violations: Vec::new(),
            holds: vec![Reason::MissingSource("no file size inventory".to_owned())],
        };
    };
    let mut violations: Vec<_> = sizes
        .lines
        .iter()
        .filter(|(_, lines)| *lines > rule.max_lines())
        .map(|(path, &lines)| {
            Violation::FileSize(Box::new(OversizedFile {
                id: stable_id("VIO", &[Part::Text(id), Part::Text(path)]),
                rule: id.to_owned(),
                path: path.clone(),
                lines,
            }))
        })
        .collect();
    violations.sort_by(|a, b| a.id().cmp(b.id()));
    let mut holds: Vec<_> = sizes
        .listing_error
        .iter()
        .cloned()
        .map(Reason::MissingSource)
        .chain(
            sizes
                .unreadable
                .iter()
                .map(|path| Reason::MissingSource(format!("read {path} as UTF-8"))),
        )
        .collect();
    if holds.is_empty() && sizes.lines.is_empty() {
        holds.push(Reason::NoSubjects);
    }
    Check { violations, holds }
}
