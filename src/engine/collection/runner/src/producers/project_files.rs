// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read project files and derive paths and namespaces for manifest detection.
use crate::git::GitListing;
use crate::refusal::{refused, Refusal};
use crate::repository::{self, Root};
use archkeel_facts::envelope::CollectorFailure;
use archkeel_facts::request::{JavaSettings, KotlinSettings, Request, SyntaxSettings};
use archkeel_source::{ReadScope, SourceTree};

pub(super) fn syntax_candidates<S: SyntaxSettings>(
    request: &Request<S>,
) -> Result<Vec<String>, CollectorFailure> {
    crate::git::project_files(
        std::path::Path::new(&request.source.root),
        // Both JVM suffixes: a file of the other language under a root is stated, not unseen.
        &jvm_sources(""),
    )
    .map_err(|why| why.to_string().into())
}

/// The patterns of the sources of both JVM languages below `base_dir`. Both languages compile in
/// one build, so a JVM scan states a file of either language.
pub(super) fn jvm_sources(base_dir: &str) -> [String; 2] {
    [JavaSettings::extension(), KotlinSettings::extension()]
        .map(|suffix| join_rel(base_dir, &format!("**/*.{suffix}")))
}

pub(crate) fn join_rel(base_dir: &str, child: &str) -> String {
    if base_dir.is_empty() || base_dir == "." {
        child.to_owned()
    } else {
        format!("{base_dir}/{child}")
    }
}

pub(crate) fn dir_or_dot(base_dir: &str) -> String {
    if base_dir.is_empty() {
        ".".to_owned()
    } else {
        base_dir.to_owned()
    }
}

pub(crate) fn fallback_namespace(root_name: Option<&str>, base_dir: &str) -> String {
    let raw = if base_dir.is_empty() || base_dir == "." {
        root_name.unwrap_or("app")
    } else {
        base_dir.rsplit('/').next().unwrap_or("app")
    };
    sanitize_identifier(raw)
}

pub(crate) fn sanitize_identifier(raw: &str) -> String {
    let trimmed = raw.rsplit('/').next().unwrap_or(raw);
    let mut out = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        return "app".to_owned();
    }
    if trimmed.as_bytes()[0].is_ascii_digit() {
        format!("_{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

pub(crate) const IGNORED_DIRS: [&str; 10] = [
    ".git",
    ".venv",
    "venv",
    "node_modules",
    "target",
    "build",
    "dist",
    "test",
    "tests",
    "__tests__",
];

/// The project files of one run that `detect` probes: the paths of its Git listing (#3013).
pub(crate) struct ProjectTree<'a> {
    root: &'a Root,
    listing: GitListing,
    tree: SourceTree,
}

impl<'a> ProjectTree<'a> {
    pub(crate) fn new(root: &'a Root, listing: &GitListing) -> Result<Self, Refusal> {
        let text = root
            .path()
            .to_str()
            .ok_or_else(|| refused("root", "the root is not UTF-8"))?;
        Ok(Self {
            root,
            listing: listing.clone(),
            tree: SourceTree::scoped(text, ReadScope::Inventory(listing.shared())),
        })
    }

    /// The same files without what this run has met so far: a probe leaves no trace here.
    pub(super) fn fresh(&self) -> Result<Self, Refusal> {
        Self::new(self.root, &self.listing)
    }

    pub(crate) fn root(&self) -> &Root {
        self.root
    }

    /// The one Git listing of the run, if Git gave no warning.
    pub(crate) fn listing(&self) -> Result<GitListing, Refusal> {
        self.listing.for_projects()
    }

    /// A refused link, or a link to a path that the inventory does not list, is an error and not
    /// an absent file: the target can decide the detection (D1).
    fn checked(&self, path: &str, found: bool) -> Result<bool, Refusal> {
        if self.tree.refused().contains(path) || self.tree.unlisted().contains(path) {
            return Err(refused(
                "config",
                format!("cannot inspect {path}: the link target is outside the Git inventory or the repository"),
            ));
        }
        Ok(found)
    }

    pub(crate) fn root_name(&self) -> Option<&str> {
        self.root.path().file_name().and_then(|name| name.to_str())
    }

    pub(crate) fn read_file(&mut self, path: &str) -> Result<Option<Vec<u8>>, Refusal> {
        if !self.is_file(path)? {
            return Ok(None);
        }
        match self.tree.read(path) {
            Some(bytes) if bytes.len() as u64 > repository::MAX_CONFIG_BYTES => {
                Err(refused("config", format!("{path} is too large")))
            }
            Some(bytes) => Ok(Some(bytes)),
            None if self.tree.size_gap(path).is_some() => {
                Err(refused("config", format!("{path} is too large")))
            }
            None => Err(refused("config", format!("cannot read {path}"))),
        }
    }

    pub(crate) fn is_file(&mut self, path: &str) -> Result<bool, Refusal> {
        let found = self.tree.is_file(path);
        self.checked(path, found)
    }

    pub(crate) fn is_dir(&mut self, path: &str) -> Result<bool, Refusal> {
        let found = self.tree.is_dir(path);
        self.checked(path, found)
    }

    pub(crate) fn child_names(&mut self, dir: &str) -> Result<Vec<String>, Refusal> {
        let counts = |tree: &SourceTree| {
            (
                tree.problems.len(),
                tree.refused().len(),
                tree.unlisted().len(),
            )
        };
        let before = counts(&self.tree);
        let (_, mut directories) = self.tree.entries(dir);
        // A refused or unlisted link in the directory can hide a package, so the listing is
        // unsound (D1).
        if counts(&self.tree) != before {
            return Err(refused("config", format!("cannot list {dir}")));
        }
        directories.sort();
        Ok(directories)
    }
}
