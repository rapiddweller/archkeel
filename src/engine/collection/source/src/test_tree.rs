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
