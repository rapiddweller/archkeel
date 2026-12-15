// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Expose only compiler-requested snapshot inputs through a read-only virtual root.

use archkeel_snapshot::{
    Snapshot,
    paths::{join, normpath},
    work,
};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    sync::{Mutex, MutexGuard},
    time::SystemTime,
};
use tsrs_vfs::{Entries, FS, FileInfo, FileMode};

pub(super) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(super) const ROOT: &str = "/work";

pub(super) fn relative(file: &str) -> &str {
    file.strip_prefix("/work/").unwrap_or(file)
}

pub(super) fn installed(file: &str) -> bool {
    file.split('/').any(|part| part == "node_modules")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
/// Compiler evidence requested by the caller.
pub enum Mode {
    /// Record unsupported legacy option diagnostics alongside the measured inventory.
    Discovery,
    /// Include test and source navigation evidence.
    CodeIndex,
    /// Strict project diagnostics.
    Verification,
    /// Strict export evidence.
    Exports,
}

pub(crate) struct Scope {
    pub(crate) roots: Vec<String>,
    pub(crate) tests: Vec<String>,
    pub(crate) excluded: BTreeSet<String>,
    pub(crate) bundler: bool,
    pub(crate) page_inputs: Vec<crate::page_loads::PageInput>,
    pub(crate) assembly: Option<archkeel_facts::request::TypeScriptAssembly>,
}

pub(super) struct Request {
    pub(super) root: String,
    pub(super) config: String,
    pub(super) mode: Mode,
    pub(super) scope: Scope,
    pub(super) inventory: Option<BTreeSet<String>>,
}

#[cfg(test)]
impl Request {
    pub(super) fn new(root: String) -> Self {
        Self {
            root,
            config: "tsconfig.json".to_owned(),
            mode: Mode::CodeIndex,
            inventory: None,
            scope: Scope {
                roots: vec![".".into()],
                tests: vec![],
                excluded: BTreeSet::new(),
                bundler: false,
                page_inputs: vec![],
                assembly: None,
            },
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Measured {
    pub(crate) path: String,
    pub(crate) sha256: String,
}

pub(in crate::compiler) struct Inputs {
    snapshot: Mutex<Snapshot>,
    inventory: Option<BTreeSet<String>>,
}

impl Inputs {
    pub(in crate::compiler) fn new(request: &mut Request) -> Result<Self> {
        Ok(Self {
            snapshot: Mutex::new(Snapshot::open_root(&request.root)?),
            inventory: request.inventory.take(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Snapshot> {
        self.snapshot.lock().unwrap_or_else(|poisoned| {
            let mut snapshot = poisoned.into_inner();
            snapshot
                .problems
                .insert("compiler snapshot lock poisoned".into());
            snapshot
        })
    }

    fn path(path: &str) -> Option<&str> {
        if path == ROOT {
            return Some(".");
        }
        let name = path.strip_prefix("/work/")?;
        if name
            .split('/')
            .any(|p| matches!(p, "" | "." | ".." | ".git"))
            || name.contains(['\\', '\0'])
        {
            return None;
        }
        Some(name)
    }

    fn admitted(&self, path: &str, snapshot: &mut Snapshot) -> bool {
        self.inventory
            .as_ref()
            .is_none_or(|set| set.contains(path) && snapshot.real(path).as_deref() == Some(path))
    }

    pub(in crate::compiler) fn validate(&self) -> Result<()> {
        Self::check(&self.lock())
    }

    fn check(snapshot: &Snapshot) -> Result<()> {
        if let Some(reason) = snapshot.problems.first() {
            return Err(reason.clone().into());
        }
        Ok(())
    }

    pub(in crate::compiler) fn digest(&self, path: &str) -> Option<String> {
        self.lock().input_digest(path).map(str::to_owned)
    }

    /// Call after the last compiler read. The compiler can retain its host.
    /// Release its captured bytes before the collector verifies the digests on disk.
    pub(in crate::compiler) fn finish(&self, root: &str) -> Result<Vec<Measured>> {
        let snapshot = std::mem::replace(&mut *self.lock(), Snapshot::new(root));
        Self::check(&snapshot)?;
        Ok(snapshot.inputs(|path, digest, _| Measured {
            path: path.to_owned(),
            sha256: digest.to_owned(),
        }))
    }

    /// Transfer only this detached read's size failure to the installed import witness.
    /// A required input failure must stop the scan before the detached read starts.
    pub(super) fn take_detached_size_gap(&self, file: &str) -> Option<String> {
        let path = Self::path(file)?;
        if !installed(path) {
            return None;
        }
        let mut snapshot = self.lock();
        let reason = snapshot.size_gap(path)?;
        snapshot.problems.remove(&reason).then_some(reason)
    }

    pub(super) fn bind_target(&self, path: &str) -> Result<()> {
        if self.lock().input_digest(path).is_none() && self.bytes(path).is_none() {
            return Err(format!("unavailable local import target: {path}").into());
        }
        Ok(())
    }

    pub(in crate::compiler) fn bytes(&self, path: &str) -> Option<Vec<u8>> {
        let mut snapshot = self.lock();
        if work::depth_limit().is_none() {
            snapshot
                .problems
                .insert("compiler read outside the scan budget".into());
            return None;
        }
        if Self::path(&join(ROOT, path)) != Some(path)
            || !self.admitted(path, &mut snapshot)
            || !snapshot.is_file(path)
        {
            return None;
        }
        let result = if snapshot.input_digest(path).is_some() {
            snapshot.read(path)
        } else {
            snapshot.capture(path)
        };
        if result.is_none() {
            let reason = snapshot
                .size_gap(path)
                .unwrap_or_else(|| format!("unavailable source: {path}"));
            snapshot.problems.insert(reason);
        }
        result
    }
}

impl FS for Inputs {
    fn use_case_sensitive_file_names(&self) -> bool {
        true
    }

    fn file_exists(&self, path: &str) -> bool {
        let Some(name) = Self::path(path) else {
            return false;
        };
        let mut snapshot = self.lock();
        self.admitted(name, &mut snapshot) && snapshot.is_file(name)
    }

    fn read_file(&self, path: &str) -> Option<String> {
        self.bytes(Self::path(path)?)
            .map(tsrs_vfs::internal::decode_bytes)
    }

    fn directory_exists(&self, path: &str) -> bool {
        Self::path(path.trim_end_matches('/')).is_some_and(|name| self.lock().is_dir(name))
    }

    fn get_accessible_entries(&self, path: &str) -> Entries {
        let Some(name) = Self::path(path) else {
            return Entries::default();
        };
        let mut snapshot = self.lock();
        if !snapshot.is_dir(name) {
            return Entries::default();
        }
        let (mut files, mut directories) = snapshot.entries(name);
        files.retain(|file| file != ".git" && self.admitted(&join(name, file), &mut snapshot));
        directories.retain(|dir| dir != ".git");
        Entries {
            files,
            directories,
            symlinks: None,
        }
    }

    fn realpath(&self, path: &str) -> String {
        let canonical = normpath(path);
        Self::path(&canonical)
            .and_then(|name| self.lock().real(name))
            .map_or(canonical, |name| join(ROOT, &name))
    }

    fn stat(&self, path: &str) -> Option<FileInfo> {
        let name = Self::path(path)?;
        let (mode, size) = if self.directory_exists(path) {
            (FileMode::Dir, 0)
        } else {
            (FileMode::None, i64::try_from(self.bytes(name)?.len()).ok()?)
        };
        Some(FileInfo {
            name: archkeel_snapshot::paths::basename(name).to_owned(),
            size,
            mode,
            mod_time: None,
        })
    }

    fn write_file(&self, _: &str, _: &str) -> std::result::Result<(), String> {
        Err("read-only snapshot".into())
    }
    fn append_file(&self, _: &str, _: &str) -> std::result::Result<(), String> {
        Err("read-only snapshot".into())
    }
    fn remove(&self, _: &str) -> std::result::Result<(), String> {
        Err("read-only snapshot".into())
    }
    fn chtimes(&self, _: &str, _: SystemTime, _: SystemTime) -> std::result::Result<(), String> {
        Err("read-only snapshot".into())
    }
}
