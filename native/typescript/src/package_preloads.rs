// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Discover Node preload configurations in the written launch or the whole repository.

use std::collections::BTreeMap;

use archkeel_facts::identity::{inside, sha256_hex};
use archkeel_snapshot::paths::{dirname, is_outside, join};
use serde_json::Value;

use crate::collect::preloads;
use crate::collection::{Collection, GapKind};
use crate::source_input::skipped_directory;

struct Launch {
    entry: String,
    inputs: BTreeMap<String, String>,
}

impl Launch {
    fn read(data: &[u8]) -> Option<Self> {
        let mut raw: serde_json::Map<String, Value> = serde_json::from_slice(data).ok()?;
        let entry: String = serde_json::from_value(raw.remove("entry")?).ok()?;
        let inputs: BTreeMap<String, String> =
            serde_json::from_value(raw.remove("inputs")?).ok()?;
        (raw.is_empty() && inputs.contains_key(&entry)).then_some(Self { entry, inputs })
    }
}

impl Collection<'_> {
    pub(super) fn named_preloads(&mut self) -> Vec<preloads::Named> {
        let launch = self.launch_inputs();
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

    fn launch_inputs(&mut self) -> Option<Vec<String>> {
        let scope = join(
            dirname(&self.request.resolver.tsconfig),
            "archkeel-node-launch.json",
        );
        if !self.snapshot.is_file(&scope) {
            return None;
        }
        let launch = self
            .snapshot
            .read(&scope)
            .and_then(|data| Launch::read(&data));
        let Some(launch) = launch else {
            self.gap(
                &format!("Node launch scope {scope} is unreadable or does not bind its entry"),
                None,
                "",
                GapKind::Resolution,
            );
            return None;
        };
        for (path, digest) in &launch.inputs {
            let bound = inside(path)
                && self.snapshot.real(path).as_deref() == Some(path.as_str())
                && self
                    .snapshot
                    .read(path)
                    .is_some_and(|data| sha256_hex(&data) == *digest);
            if !bound {
                self.gap(
                    &format!(
                        "Node launch {} has a changed or unread input: {path}",
                        launch.entry
                    ),
                    None,
                    "",
                    GapKind::Resolution,
                );
                return None;
            }
        }
        Some(
            launch
                .inputs
                .into_keys()
                .filter(|file| is_config(file))
                .collect(),
        )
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
        let base = basename(file);
        let context_unknown = preloads::node_context_unknown(base, &text, |path| {
            let p = join(dirname(file), path);
            p.starts_with('/')
                || is_outside(&p)
                || self.snapshot.is_file(&p)
                || self.snapshot.is_dir(&p)
        });
        if preloads::malformed_config(base, &text) {
            self.gap(
                &format!("Preload configuration {file} is malformed"),
                None,
                "",
                GapKind::Collection,
            );
            return (Vec::new(), true);
        }
        (
            preloads::names_of(base, &text)
                .into_iter()
                .map(|name| preloads::Named {
                    line: preloads::line_of(&text, &name),
                    mode: preloads::mode_of(base, &text, &name),
                    resolution_unknown: false,
                    name,
                    file: file.to_owned(),
                })
                .collect(),
            preloads::has_custom_conditions(base, &text) || context_unknown,
        )
    }
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

fn is_config(path: &str) -> bool {
    preloads::preload_file(basename(path))
}
