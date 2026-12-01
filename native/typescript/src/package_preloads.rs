// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Discover Node preload configurations in the written launch or the whole repository.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::identity::{inside, sha256_hex};
use archkeel_snapshot::paths::{dirname, is_outside, join};

use crate::collect::preloads;
use crate::collection::{Collection, GapKind};
use crate::source_input::skipped_directory;

impl Collection<'_> {
    pub(super) fn named_preloads(
        &mut self,
        launch: Option<&BTreeMap<String, String>>,
    ) -> Vec<preloads::Named> {
        let launch = launch.and_then(|inputs| self.launch_inputs(inputs));
        let scoped = launch.is_some();
        let files = launch.unwrap_or_else(|| self.preload_configs());
        let mut found = Vec::new();
        let mut source_unknown = false;
        for file in files {
            let (named, unknown) = self.read_named_preload(&file);
            if scoped && unknown && named.is_empty() {
                self.gap(
                    &format!("Launch configuration {file} has unobserved Node execution context"),
                    None,
                    "",
                    GapKind::Resolution,
                );
            }
            Vec::extend(&mut found, named);
            source_unknown |= unknown;
        }
        for preload in &mut found {
            preload.resolution_unknown |= source_unknown;
        }
        found
    }

    fn launch_inputs(&mut self, inputs: &BTreeMap<String, String>) -> Option<Vec<String>> {
        for (path, digest) in inputs {
            let bound = inside(path)
                && self.snapshot.real(path).as_deref() == Some(path.as_str())
                && self
                    .snapshot
                    .read(path)
                    .is_some_and(|data| sha256_hex(&data) == *digest);
            if !bound {
                self.gap(
                    &format!("Node launch has a changed or unread input: {path}"),
                    None,
                    "",
                    GapKind::Resolution,
                );
                return None;
            }
        }
        if let Some(path) = self.unpinned_config(inputs) {
            self.gap(
                &format!("Node launch has an unreviewed preload configuration: {path}"),
                None,
                "",
                GapKind::Resolution,
            );
            return None;
        }
        Some(
            inputs
                .keys()
                .filter(|file| is_config(file))
                .cloned()
                .collect(),
        )
    }

    fn unpinned_config(&mut self, inputs: &BTreeMap<String, String>) -> Option<String> {
        // A launcher can read configuration beside a reviewed input or above it.
        let mut directories = BTreeSet::from([""]);
        for path in inputs.keys() {
            let mut parent = dirname(path);
            while directories.insert(parent) {
                parent = dirname(parent);
            }
        }
        directories.into_iter().find_map(|directory| {
            self.snapshot
                .entries(directory)
                .0
                .into_iter()
                .filter(|file| is_config(file))
                .map(|file| join(directory, &file))
                .find(|path| !inputs.contains_key(path))
        })
    }

    fn preload_configs(&mut self) -> Vec<String> {
        let mut found = Vec::new();
        let mut pending = vec![".".to_owned()];
        while let Some(directory) = Vec::pop(&mut pending) {
            let (files, children) = self.snapshot.entries(&directory);
            found.extend(
                files
                    .iter()
                    .filter(|name| preloads::preload_file(name))
                    .map(|name| join(&directory, name)),
            );
            pending.extend(
                children
                    .into_iter()
                    .filter(|name| !skipped_directory(name))
                    .map(|name| join(&directory, &name)),
            );
        }
        found
    }

    fn read_named_preload(&mut self, file: &str) -> (Vec<preloads::Named>, bool) {
        let Some(data) = self.snapshot.read(file) else {
            self.gap(
                &format!("Preload configuration {file} cannot be read"),
                None,
                "",
                GapKind::Collection,
            );
            return (Vec::new(), true);
        };
        let text = String::from_utf8_lossy(&data);
        let base = basename(file).to_ascii_lowercase();
        let context_unknown = preloads::node_context_unknown(&base, &text, |path| {
            let p = join(dirname(file), path);
            p.starts_with('/')
                || is_outside(&p)
                || self.snapshot.is_file(&p)
                || self.snapshot.is_dir(&p)
        });
        if preloads::malformed_config(&base, &text) {
            self.gap(
                &format!("Preload configuration {file} is malformed"),
                None,
                "",
                GapKind::Collection,
            );
            return (Vec::new(), true);
        }
        (
            preloads::names_of(&base, &text)
                .into_iter()
                .map(|name| preloads::Named {
                    line: preloads::line_of(&text, &name),
                    mode: preloads::mode_of(&base, &text, &name),
                    resolution_unknown: false,
                    name,
                    file: file.to_owned(),
                })
                .collect(),
            preloads::has_custom_conditions(&base, &text) || context_unknown,
        )
    }
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

fn is_config(path: &str) -> bool {
    preloads::preload_file(&basename(path).to_ascii_lowercase())
}
