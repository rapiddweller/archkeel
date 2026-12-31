// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: every collector that reads through the read scope (#3013). The scope must hold the
// Git listing and exactly the extra inputs that the producer declares, and nothing else.

use std::sync::Arc;

use archkeel_facts::envelope::Profile;
use archkeel_source::ReadScope;

use super::read_scope;
use crate::git::GitListing;
use crate::producers::registered;
use crate::source_inventory::key_inputs;

fn listing() -> GitListing {
    let paths = [
        "Cargo.toml",
        "crates/a/Cargo.toml",
        "pkg/a.py",
        "pubspec.yaml",
    ];
    GitListing::from_paths(paths.map(str::to_owned).into())
}

#[test]
fn a_collector_that_reads_the_inventory_reads_exactly_the_key_inputs() {
    let listed = listing();
    for &profile in Profile::ALL {
        let registration = registered(profile);
        match read_scope(&listed, profile) {
            ReadScope::Inventory(paths) => {
                assert!(registration.reads_inventory, "{profile:?}");
                let extra: Vec<_> = registration.extra_input.into_iter().collect();
                assert_eq!(*paths, key_inputs(listed.paths(), &extra), "{profile:?}");
            }
            other => {
                assert_eq!(other, ReadScope::Whole, "{profile:?}");
                assert!(!registration.reads_inventory, "{profile:?}");
            }
        }
    }
}

#[test]
fn a_producer_without_extra_inputs_reads_the_listing_without_a_copy() {
    let listed = listing();
    let scope = read_scope(&listed, Profile::Python);
    assert!(matches!(scope, ReadScope::Inventory(paths) if Arc::ptr_eq(&paths, &listed.shared())));
}

#[test]
fn the_dart_scope_reads_the_ignored_package_files() {
    let mut expected = listing().paths().clone();
    expected.extend(
        archkeel_dart_collector::PACKAGE_INPUTS
            .iter()
            .map(|path| (*path).to_owned()),
    );
    assert_eq!(
        read_scope(&listing(), Profile::Dart),
        ReadScope::Inventory(Arc::new(expected))
    );
}
