// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The completed scan output and its post-collection repository queries (AD-406, AD-1870).

use std::time::Duration;

use archkeel_admission::Ingested;
use archkeel_facts::data::entry_points::EntryPoints;
use archkeel_facts::data::file_sizes::FileSizeInventory;
use archkeel_facts::envelope::Profile;
use archkeel_facts::request::Request;

use crate::producers::ScannedFile;
use crate::repository::{Over, Root};
use crate::{file_sizes, implicit_scope};

/// The result of one scan: what the core needs to decide the run.
pub struct Scanned {
    pub(crate) manifest: Option<String>,
    // The paths that the collector read, for a later read of the same run (`entry_points`).
    pub(crate) read_scope: archkeel_source::ReadScope,
    /// The profile whose collector made the reply; the core reads its name (`collector`).
    pub(crate) profile: Profile,
    /// The scan roots of the contract.
    pub roots: Vec<String>,
    /// The namespace of the scanned code.
    pub namespace: String,
    /// The repository path of the root contract and its bytes.
    pub contract: Option<(String, Vec<u8>)>,
    /// The typed collection request that ran.
    pub request: Request,
    /// The reply of the linked collector, validated once by admission.
    pub reply: Ingested,
    /// The time of the configuration, the Git state and the survey, before the collector (#659).
    pub prepared: Duration,
    /// The time of compiler-facts / producer preparation before the linked collector runs.
    pub producer_prepared: Duration,
    /// The time of the linked collector, on its own thread.
    pub collected: Duration,
    /// The time of the one validation of the reply by admission, with the checks of its profile.
    pub validated: Duration,
    /// The Explorer default left test sources out because the config states no scope (AD-1119).
    pub(crate) implicit_test_exclusion: bool,
    pub(crate) root: Root,
    // The one Git listing of the run: the file-size measurement reads only these paths (#3013).
    pub(crate) listing: crate::git::GitListing,
}

impl Scanned {
    /// Read the operator-configured Git origin of the verified scan root.
    pub fn git_origin(&self) -> Option<String> {
        crate::git::origin(self.root.path())
    }

    /// Measure every `limit` rule in one batch, memoizing listings per unique
    /// `(include, exclude)` scope and line counts per unique matched file path.
    pub fn measure_file_sizes(
        &self,
        rules: &[(&str, &[String], &[String])],
        max_bytes: u64,
    ) -> FileSizeInventory {
        file_sizes::measure_batch((&self.root, &self.listing), rules, max_bytes)
    }

    /// The entry points that the manifests and the files of the scan prove (#2040); `None` when no
    /// reader exists for the language of the scan.
    pub fn entry_points(&self) -> Option<EntryPoints> {
        let files: Vec<ScannedFile<'_>> = (self.reply.facts().files.iter())
            .map(|file| ScannedFile {
                module: file.module.as_str(),
                path: file.rel_path.as_str(),
            })
            .collect();
        crate::producers::entry_points(
            self.profile,
            &self.root,
            self.manifest.as_deref(),
            &files,
            Some(&self.request.resolver),
            &self.read_scope,
        )
    }

    /// The name of the collector that made the reply: the adapter name that its reply must have.
    pub fn collector(&self) -> &'static str {
        self.profile.as_str()
    }

    /// An inside contract: its identity and bytes, `None` when the path is missing, not a file
    /// or outside the root, and `Over` above `budget` bytes (`read_inside` of the shell).
    pub fn read_inside(
        &self,
        reference: &str,
        budget: u64,
    ) -> Result<Option<(String, Vec<u8>)>, Over> {
        self.root.read(reference, budget)
    }

    /// True when the scan can verify the absence of an exact input.
    pub fn absent_input(&self, path: &str) -> bool {
        self.root.absent(path)
    }

    /// AD-1119: a scan that left test sources out because the config states no scope holds the
    /// verdict.
    pub fn test_scope_hold(&self) -> Option<String> {
        implicit_scope::test_scope_hold(self.implicit_test_exclusion, &self.reply)
    }

    /// Number of `git ls-files` calls executed by file-size measurement inside `with_prep_counts`.
    #[cfg(feature = "test-prep-count")]
    pub fn file_size_listing_count() -> usize {
        file_sizes::listing_count()
    }

    /// Number of unique file reads executed by file-size measurement inside `with_prep_counts`.
    #[cfg(feature = "test-prep-count")]
    pub fn file_size_read_count() -> usize {
        file_sizes::read_count()
    }
}
