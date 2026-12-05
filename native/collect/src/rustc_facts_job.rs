// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The bound inputs shared by Rust check and release compiler runs.

use std::path::{Path, PathBuf};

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
}
