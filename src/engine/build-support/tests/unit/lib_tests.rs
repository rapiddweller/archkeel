// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{check_tree, feature_bytes, Tree};
use std::{fs, time::SystemTime};

#[test]
fn each_build_uses_the_calling_crates_worktree() {
    use std::path::Path;

    for (tree, member) in [
        ("first", "core"),
        ("second", "collection/collectors/python"),
    ] {
        let native = Path::new(tree).join("src/engine");
        assert_eq!(
            super::engine_root(&native.join(member)),
            Some(native.as_path())
        );
    }
    assert_eq!(super::engine_root(Path::new("other/engine/core")), None);
}

fn names(items: &[&str]) -> impl Iterator<Item = String> {
    items
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>()
        .into_iter()
}

#[test]
fn a_build_without_a_feature_adds_nothing_to_the_digest() {
    assert!(feature_bytes(names(&["PATH", "CARGO_PKG_NAME", "CARGO"])).is_empty());
}

#[test]
fn the_feature_harness_of_the_core_adds_nothing() {
    assert!(feature_bytes(names(&["CARGO_FEATURE_HARNESS"])).is_empty());
}

#[test]
fn each_enabled_feature_adds_its_name_in_sorted_order() {
    let one = feature_bytes(names(&["CARGO_FEATURE_DUMP", "PATH"]));
    assert_eq!(one, b"features\0dump\0");
    let two = feature_bytes(names(&["CARGO_FEATURE_ZETA", "CARGO_FEATURE_ALPHA"]));
    assert_eq!(two, b"features\0alpha\0zeta\0");
}

#[test]
fn tree_records_distinguish_embedded_delimiters_and_remain_stable() {
    let root = std::env::temp_dir().join(format!(
        "archkeel-build-tree-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let native = root.join("src/engine");
    fs::create_dir_all(root.join("tools/rustc-facts")).unwrap();
    fs::create_dir_all(root.join("data")).unwrap();
    fs::write(root.join("data/archkeel-source-suffixes.txt"), b".rs").unwrap();
    fs::write(root.join("data/archkeel-python-tests.txt"), b"test/").unwrap();
    fs::create_dir_all(&native).unwrap();
    fs::write(native.join("a.bin"), b"X\0native/b.bin\0Y").unwrap();
    let one = Tree::read(&native).unwrap().digest(&[]).unwrap();
    assert!(check_tree(&native, &one).is_ok());
    fs::write(native.join("a.bin"), b"X").unwrap();
    fs::write(native.join("b.bin"), b"Y").unwrap();
    let two = Tree::read(&native).unwrap().digest(&[]).unwrap();
    assert_ne!(one, two);
    assert!(check_tree(&native, &one).is_err());
    assert_eq!(two, Tree::read(&native).unwrap().digest(&[]).unwrap());
    fs::rename(native.join("b.bin"), native.join("c.bin")).unwrap();
    assert_ne!(two, Tree::read(&native).unwrap().digest(&[]).unwrap());
    let mut reversed = Tree::read(&native).unwrap();
    reversed.inputs.reverse();
    assert_ne!(
        reversed.digest(&[]).unwrap(),
        Tree::read(&native).unwrap().digest(&[]).unwrap()
    );
}

#[test]
fn moved_workspace_digest_keeps_external_inputs() {
    let root = std::env::temp_dir().join(format!(
        "archkeel-moved-inputs-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let native = root.join("src/engine");
    let driver = root.join("tools/rustc-facts");
    let suffixes = root.join("data/archkeel-source-suffixes.txt");
    fs::create_dir_all(&native).unwrap();
    fs::create_dir_all(&driver).unwrap();
    fs::create_dir_all(suffixes.parent().unwrap()).unwrap();
    let tests = root.join("data/archkeel-python-tests.txt");
    fs::write(&tests, b"test/").unwrap();
    fs::write(driver.join("main.rs"), b"one").unwrap();
    fs::write(&suffixes, b".rs").unwrap();
    let one = Tree::read(&native).unwrap().digest(&[]).unwrap();
    fs::write(driver.join("main.rs"), b"two").unwrap();
    let two = Tree::read(&native).unwrap().digest(&[]).unwrap();
    assert_ne!(one, two);
    fs::write(&tests, b"tests/").unwrap();
    assert!(check_tree(&native, &two).is_err());
    let changed = Tree::read(&native).unwrap().digest(&[]).unwrap();
    fs::write(&suffixes, b".py").unwrap();
    let three = Tree::read(&native).unwrap().digest(&[]).unwrap();
    assert_ne!(changed, three);
    fs::remove_file(&suffixes).unwrap();
    assert!(Tree::read(&native).is_err());
    fs::write(&suffixes, b".py").unwrap();
    fs::remove_dir_all(&driver).unwrap();
    assert!(Tree::read(&native).is_err());
}

#[cfg(unix)]
#[test]
fn tree_rejects_non_utf8_paths() {
    use std::os::unix::ffi::OsStringExt;

    let root = std::env::temp_dir().join(format!(
        "archkeel-build-path-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let native = root.join("src/engine");
    fs::create_dir_all(root.join("tools/rustc-facts")).unwrap();
    fs::create_dir_all(root.join("data")).unwrap();
    fs::write(root.join("data/archkeel-source-suffixes.txt"), b".rs").unwrap();
    fs::write(root.join("data/archkeel-python-tests.txt"), b"test/").unwrap();
    fs::create_dir_all(&native).unwrap();
    fs::write(native.join("valid"), b"same").unwrap();
    assert!(Tree::read(&native).unwrap().digest(&[]).is_ok());
    for byte in [0x80, 0x81] {
        let path = native.join(std::ffi::OsString::from_vec(vec![byte]));
        #[cfg(target_os = "linux")]
        fs::write(&path, b"same").unwrap();
        let tree = Tree {
            root: root.clone(),
            inputs: vec![path],
            directories: Vec::new(),
        };
        let error = tree.digest(&[]).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("UTF-8"));
        #[cfg(target_os = "linux")]
        assert!(check_tree(&native, "unused").unwrap_err().contains("UTF-8"));
    }
}
