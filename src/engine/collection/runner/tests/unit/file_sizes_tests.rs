// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the `limit` rules of the core (`scan_contracts::file_sizes`). A stored verdict stays
// valid only while its inputs stay the same, so a file outside the Git inventory must not be
// measured, also behind a tracked link (#3013).

use std::fs;
use std::os::unix::fs::symlink;

use super::*;

const FIVE: &str = "1\n2\n3\n4\n5\n";

fn measure(dir: &std::path::Path) -> Option<FileSizes> {
    let root = Root::of(dir.to_str()?).ok()?;
    let listing = git::listing(root.path()).ok()?;
    let include = ["**/*.py".to_owned()];
    let mut inventory = measure_batch((&root, &listing), &[("SIZE", &include, &[])], 1 << 20);
    inventory.remove("SIZE")
}

#[test]
fn a_link_is_measured_only_when_the_inventory_lists_its_target() {
    let dir = crate::repository::tests::scratch("file-sizes-links");
    fs::write(dir.join(".gitignore"), "gen.py\n").unwrap();
    fs::write(dir.join("a.py"), FIVE).unwrap();
    fs::write(dir.join("gen.py"), FIVE).unwrap();
    symlink("a.py", dir.join("listed.py")).unwrap();
    symlink("gen.py", dir.join("ignored.py")).unwrap();
    symlink("missing.py", dir.join("missing_target.py")).unwrap();
    symlink(dir.join("a.py"), dir.join("absolute.py")).unwrap();
    crate::tests::commit(&dir);
    let found = measure(&dir).expect("the measurement of the test repository");
    // Case A: the link is measured with the lines of its target, as before.
    assert_eq!(
        found
            .lines
            .iter()
            .map(|(path, lines)| (path.as_str(), *lines))
            .collect::<Vec<_>>(),
        [("a.py", 5), ("listed.py", 5)]
    );
    // Case B (missing or ignored target alike) and case C are unreadable.
    assert_eq!(
        found.unreadable,
        ["absolute.py", "ignored.py", "missing_target.py"]
    );
    assert!(found.listing_error.is_none());
}
