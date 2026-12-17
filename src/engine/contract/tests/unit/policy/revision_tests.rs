// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn revision_encoding_has_a_fixed_result() {
    let files = BTreeMap::from([(".archkeel.json".to_owned(), b"root".to_vec())]);
    assert_eq!(
        ContractRevision::from_files(&files).digest().as_text(),
        "6b44c4854edd58f4d07914ba7e25f3682f1b84f5ada94476a91845fe79ee87ce"
    );
}

#[test]
fn revision_binds_paths_and_file_bytes() {
    let files = BTreeMap::from([
        (".archkeel.json".to_owned(), b"root".to_vec()),
        ("a/.archkeel.json".to_owned(), b"child".to_vec()),
    ]);
    let revision = ContractRevision::from_files(&files);
    assert_eq!(revision, ContractRevision::from_files(&files));
    assert_eq!(revision.files().len(), 2);
    let mut moved = files.clone();
    moved.insert("b/.archkeel.json".to_owned(), b"child".to_vec());
    moved.remove("a/.archkeel.json");
    assert_ne!(
        revision.digest(),
        ContractRevision::from_files(&moved).digest()
    );
    let mut edited = files;
    edited.insert("a/.archkeel.json".to_owned(), b"other".to_vec());
    assert_ne!(
        revision.digest(),
        ContractRevision::from_files(&edited).digest()
    );
}
