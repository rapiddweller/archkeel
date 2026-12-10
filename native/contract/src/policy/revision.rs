// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The revision of the contract files, independent of source and scan identity.

use std::collections::BTreeMap;

use crate::model::ContractDigest;

record!(
    pub(crate),
    /// The digest of a contract tree and the digests of its files.
    ContractRevision {
        /// The digest of the ordered paths and file digests.
        digest: ContractDigest,
        /// The digest of each repository-relative contract path.
        files: BTreeMap<String, ContractDigest>,
    }
);

impl ContractRevision {
    /// Calculate a revision from contract file bytes indexed by repository-relative path.
    ///
    /// Each pair is encoded as a decimal byte length, a colon, UTF-8 path bytes,
    /// and the 64 ASCII bytes of the file digest. Paths are ordered by the map.
    /// Path validation and the required root file remain the caller's responsibility.
    #[cfg(test)]
    pub(crate) fn from_files(files: &BTreeMap<String, Vec<u8>>) -> Self {
        let files = files
            .iter()
            .map(|(path, bytes)| (path.clone(), ContractDigest::of_bytes(bytes)))
            .collect();
        Self::from_digests(files)
    }

    pub(crate) fn from_digests(files: BTreeMap<String, ContractDigest>) -> Self {
        let mut encoded = Vec::new();
        for (path, digest) in &files {
            encoded.extend_from_slice(path.len().to_string().as_bytes());
            encoded.push(b':');
            encoded.extend_from_slice(path.as_bytes());
            encoded.extend_from_slice(digest.as_text().as_bytes());
        }
        Self {
            digest: ContractDigest::of_bytes(&encoded),
            files,
        }
    }
}

#[cfg(test)]
mod tests {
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
}
