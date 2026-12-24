// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The paths that a collector may read (#3013): the Git listing of the run and the extra inputs
//! that its producer declares in `Registration.extra_input`. The evidence key binds the same
//! listing and the same declarations, so a collector reads no file that the key does not bind.

use std::sync::Arc;

use archkeel_facts::envelope::Profile;
use archkeel_source::ReadScope;

use crate::git::GitListing;

/// The read scope of a collector of `profile`.
pub(crate) fn read_scope(listing: &GitListing, profile: Profile) -> ReadScope {
    let registration = crate::producers::registered(profile);
    if !registration.reads_inventory {
        return ReadScope::Whole;
    }
    let Some(extra) = registration.extra_input else {
        return ReadScope::Inventory(listing.shared());
    };
    let paths = crate::source_inventory::key_inputs(listing.paths(), &[extra]);
    ReadScope::Inventory(Arc::new(paths))
}

#[cfg(test)]
#[path = "../tests/unit/read_set_tests.rs"]
mod tests;
