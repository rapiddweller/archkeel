// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Results of comparing declared types with measured shapes.

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Compared {
    Same,
    Differ,
    Unmapped,
    Unproven(String),
}

pub(crate) fn short_name(qualified: &str) -> &str {
    qualified.rsplit('.').next().unwrap_or(qualified)
}

/// A proven difference wins even when another position lacks evidence.
pub(crate) fn all(results: impl IntoIterator<Item = Compared>) -> Compared {
    let mut found = Compared::Same;
    for result in results {
        match result {
            Compared::Differ => return Compared::Differ,
            Compared::Unproven(cause) if !matches!(found, Compared::Unproven(_)) => {
                found = Compared::Unproven(cause);
            }
            Compared::Unmapped if found == Compared::Same => found = Compared::Unmapped,
            Compared::Unmapped | Compared::Unproven(_) | Compared::Same => {}
        }
    }
    found
}
