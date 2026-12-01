// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Record the provenance of a native binary when it is built.
//!
//! The `build.rs` of each collector crate calls `emit`, so that one script owns the digest (AD-335).
//!
//! `ARCHKEEL_CODE_DIGEST` is SHA-256 over each source input of the native workspace, as
//! `analyzer/runtime.collector_provenance` digests the Python collector: the relative path, a NUL,
//! the bytes, a NUL. It is the same on every platform.
//!
//! The inputs are the native tree and the build inputs it embeds from outside `native/`.
//! This includes report assets and lookup tables as well as code. Cargo watches files and
//! subdirectories. Watching either workspace root would also watch its `target/`.
//!
//! Walk rules:
//! - A directory named `target` is skipped at any depth. It holds build output, not sources.
//! - Hidden files and directories (names starting with `.`) are skipped.
//! - Python bytecode caches are skipped.
//! - A symbolic link is ignored. It is neither followed nor hashed.
//!
//! The enabled cargo features of the crate are part of the digest (`CARGO_FEATURE_*`): a build with
//! the test feature `dump` has another digest than the build without it (#1095).
//! The feature `harness` of the core is the one
//! exception: it adds request kinds to the core and changes no collector, and the core must keep
//! the digest of the collectors that it checks against.
//!
//! Not part of the digest: `RUSTFLAGS` and the profile. The digest identifies the source and the
//! features, not the other build options.

// A build script that fails stops the build, not a scan, so it may expect.
#![allow(clippy::expect_used)]
#![forbid(unsafe_code)]
#![deny(unreachable_pub)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, io};

use sha2::{Digest, Sha256};

/// Print the `cargo:` lines from a native crate's `build.rs`.
pub fn emit() {
    // Cargo runs each build script one directory below `native/`.
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets the manifest directory");
    let native = Path::new(&manifest)
        .parent()
        .expect("the crate is in native/");
    let tree = Tree::read(native).expect("the native build inputs are readable");
    for path in &tree.inputs {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    for directory in &tree.directories {
        println!("cargo:rerun-if-changed={}", directory.display());
    }
    let features = feature_bytes(std::env::vars().map(|(name, _)| name));
    let hex = tree
        .digest(&features)
        .expect("the native build inputs are readable");
    println!("cargo:rustc-env=ARCHKEEL_CODE_DIGEST={hex}");
    println!("cargo:rustc-env=ARCHKEEL_RUSTC_VERSION={}", rustc_version());
    // Let `make core` rerun this script if Cargo misses a new input at a workspace root.
    println!("cargo:rerun-if-env-changed=ARCHKEEL_REFRESH_BUILD_TREE");
    // The wheel build sets the Archkeel version; a local build reports an unknown version.
    println!("cargo:rerun-if-env-changed=ARCHKEEL_VERSION");
    let version = std::env::var("ARCHKEEL_VERSION").unwrap_or_else(|_| "0+unknown".to_owned());
    println!("cargo:rustc-env=ARCHKEEL_VERSION={version}");
}

/// Check the core and its workers before a build tool uses them on this checkout.
/// `built` is the digest embedded in the core or its Rust test executable.
pub fn check_tree(native: &Path, workers: &[PathBuf], built: &str) -> Result<(), String> {
    let expected = Tree::read(native)
        .and_then(|tree| tree.digest(&[]))
        .map_err(|error| format!("cannot read native tree at {}: {error}", native.display()))?;
    if built != expected {
        return Err(format!(
            "core is from a different native tree: built {built}, expected {expected}"
        ));
    }
    for path in workers {
        let reply = Command::new(path)
            .arg("--build-tree")
            .output()
            .map_err(|error| format!("cannot check worker {}: {error}", path.display()))?;
        if !reply.status.success() {
            return Err(format!("worker {} has no build identity", path.display()));
        }
        if reply.stdout.strip_suffix(b"\n") != Some(expected.as_bytes()) {
            return Err(format!(
                "worker {} does not match the native tree (expected {expected})",
                path.display()
            ));
        }
    }
    Ok(())
}

struct Tree {
    root: PathBuf,
    inputs: Vec<PathBuf>,
    directories: Vec<PathBuf>,
}

impl Tree {
    fn read(native: &Path) -> io::Result<Self> {
        let native = native.canonicalize()?;
        let root = native
            .parent()
            .ok_or(io::ErrorKind::InvalidInput)?
            .to_path_buf();
        let mut tree = Self {
            root,
            inputs: Vec::new(),
            directories: Vec::new(),
        };
        tree.walk(&native)?;
        let driver = tree.root.join("tools/rustc-facts");
        if driver.try_exists()? {
            tree.walk(&driver)?;
        }
        tree.directories
            .retain(|path| *path != native && *path != driver);
        let suffixes = tree.root.join("schema/archkeel-source-suffixes.txt");
        if suffixes.try_exists()? {
            tree.inputs.push(suffixes);
        }
        tree.inputs.sort();
        tree.directories.sort();
        Ok(tree)
    }

    fn walk(&mut self, directory: &Path) -> io::Result<()> {
        self.directories.push(directory.to_path_buf());
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') || name == "__pycache__" {
                continue;
            }
            let file_type = entry.file_type()?;
            if file_type.is_dir() && name != "target" {
                self.walk(&entry.path())?;
            } else if file_type.is_file() {
                self.inputs.push(entry.path());
            }
        }
        Ok(())
    }

    fn digest(&self, features: &[u8]) -> io::Result<String> {
        let mut digest = Sha256::new();
        for path in &self.inputs {
            let relative = path.strip_prefix(&self.root).map_err(io::Error::other)?;
            let name: Vec<_> = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect();
            digest.update(name.join("/").as_bytes());
            digest.update(b"\0");
            digest.update(fs::read(path)?);
            digest.update(b"\0");
        }
        digest.update(features);
        Ok(format!("{:x}", digest.finalize()))
    }
}

/// The bytes that the enabled features add to the digest: nothing without a feature, else the
/// marker, then each feature name in sorted order, each ended by a NUL. `names` are the names of
/// the environment variables; cargo sets `CARGO_FEATURE_<NAME>` for each enabled feature.
fn feature_bytes(names: impl Iterator<Item = String>) -> Vec<u8> {
    let mut features: Vec<String> = names
        .filter_map(|name| name.strip_prefix("CARGO_FEATURE_").map(str::to_lowercase))
        .filter(|feature| feature != "harness")
        .collect();
    features.sort();
    if features.is_empty() {
        return Vec::new();
    }
    let mut bytes = b"features\0".to_vec();
    for feature in features {
        bytes.extend_from_slice(feature.as_bytes());
        bytes.push(0);
    }
    bytes
}

// `rustc 1.88.0 (6b00bc388 2025-06-23)` gives `1.88.0`.
fn rustc_version() -> String {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let output = Command::new(rustc)
        .arg("--version")
        .output()
        .expect("rustc reports its version");
    let text = String::from_utf8_lossy(&output.stdout);
    text.split_whitespace()
        .nth(1)
        .expect("rustc version text has a version")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::feature_bytes;

    fn names(items: &[&str]) -> impl Iterator<Item = String> {
        items
            .iter()
            .map(|name| (*name).to_owned())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn a_build_without_a_feature_adds_nothing_to_the_digest() {
        assert!(feature_bytes(names(&["PATH", "CARGO_PKG_NAME", "CARGO"])).is_empty());
    }

    #[test]
    fn the_feature_harness_of_the_core_adds_nothing() {
        assert!(feature_bytes(names(&["CARGO_FEATURE_HARNESS"])).is_empty());
    }

    #[test]
    fn each_enabled_feature_adds_its_name_in_sorted_order() {
        let one = feature_bytes(names(&["CARGO_FEATURE_DUMP", "PATH"]));
        assert_eq!(one, b"features\0dump\0");
        let two = feature_bytes(names(&["CARGO_FEATURE_ZETA", "CARGO_FEATURE_ALPHA"]));
        assert_eq!(two, b"features\0alpha\0zeta\0");
    }
}
