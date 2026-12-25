// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A temporary source tree for the unit tests; it is removed when it goes out of scope.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use crate::ReadScope;

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A temporary tree of files that a unit test writes and removes.
pub struct Tree {
    /// The directory that holds the tree.
    pub root: PathBuf,
    // The files that `new` wrote: the Git listing of the tree.
    listed: Arc<BTreeSet<String>>,
}

impl Tree {
    /// Writes the given `(path, content)` files into a new temporary directory.
    pub fn new(files: &[(&str, &str)]) -> Self {
        let name = format!(
            "archkeel-native-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        );
        let root = std::env::temp_dir().join(name);
        for (path, text) in files {
            let file = root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        fs::create_dir_all(&root).unwrap();
        let listed = Arc::new(files.iter().map(|(path, _)| (*path).to_owned()).collect());
        Self { root, listed }
    }

    /// The read scope of a run on this tree: the files that `new` wrote.
    pub fn scope(&self) -> ReadScope {
        ReadScope::Inventory(Arc::clone(&self.listed))
    }

    /// The read scope of the files and links in the tree now, as Git lists the untracked files
    /// that it does not ignore. A test that plants a file after `new` reads it through this scope.
    pub fn listed_now(&self) -> ReadScope {
        let mut found = BTreeSet::new();
        let mut pending = vec![self.root.clone()];
        while let Some(dir) = pending.pop() {
            let entries = fs::read_dir(&dir).into_iter().flatten().flatten();
            let (dirs, files): (Vec<_>, Vec<_>) = entries
                .map(|entry| entry.path())
                .partition(|path| path.is_dir() && !path.is_symlink());
            pending.extend(dirs);
            let listed = files
                .iter()
                .filter_map(|path| path.strip_prefix(&self.root).ok());
            found.extend(listed.map(|rel| rel.to_string_lossy().into_owned()));
        }
        ReadScope::Inventory(Arc::new(found))
    }

    /// The root of the tree as text.
    pub fn path(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
