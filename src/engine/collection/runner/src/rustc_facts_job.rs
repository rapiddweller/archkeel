// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The bound inputs shared by Rust check and release compiler runs.

use std::path::{Path, PathBuf};

use archkeel_facts::type_reach::Config;

use crate::rustc_facts_members::Members;

pub(super) struct Job<'a> {
    pub(super) rustup: &'a Path,
    pub(super) channel: &'a str,
    pub(super) manifest: &'a Path,
    pub(super) driver: &'a Path,
    pub(super) root: &'a str,
    pub(super) driver_sha256: &'a str,
    pub(super) rustc: &'a str,
    pub(super) target_triple: &'a str,
    pub(super) lock_sha256: &'a str,
    pub(super) identity: &'a str,
    pub(super) work: &'a Path,
    pub(super) published: &'a Path,
    pub(super) donors: Vec<PathBuf>,
    pub(super) members: &'a Members,
    pub(super) excludes_tests: bool,
    pub(super) navigation: bool,
}

impl Job<'_> {
    pub(super) fn check_vars(&self, config: &Config, raw: &Path) -> Vec<(&'static str, String)> {
        let mut vars = self.unit_vars(config, raw, self.excludes_tests);
        vars.push((
            "AK_FACTS_NAVIGATION_CALLS",
            u8::from(self.navigation).to_string(),
        ));
        vars
    }

    fn unit_vars(
        &self,
        config: &Config,
        raw: &Path,
        excludes_tests: bool,
    ) -> Vec<(&'static str, String)> {
        vec![
            ("AK_FACTS_DIR", raw.display().to_string()),
            ("AK_FACTS_CFG", config.cfg_name()),
            ("AK_FACTS_ROOT", self.root.to_owned()),
            ("AK_FACTS_DRIVER_SHA256", self.driver_sha256.to_owned()),
            ("AK_FACTS_LOCK_SHA256", self.lock_sha256.to_owned()),
            (
                "AK_FACTS_EXCLUDE_TEST_REGISTRATIONS",
                u8::from(excludes_tests).to_string(),
            ),
        ]
    }

    /// The variables that tell the driver where to write and what the analysis pass records.
    pub(super) fn analysis_vars(
        &self,
        config: &Config,
        raw: &Path,
        keep_written: bool,
    ) -> Vec<(&'static str, String)> {
        let mut vars = self.unit_vars(config, raw, false);
        vars.extend([
            ("AK_FACTS_INDIRECT_CALLS", "1".to_owned()),
            (
                "AK_FACTS_ANALYSIS_WRITTEN",
                u8::from(keep_written).to_string(),
            ),
        ]);
        vars
    }
}
