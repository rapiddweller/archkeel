// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Find a JDK for the call targets of Java. No process starts.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A JDK of this machine. Its class image gives the types of library calls.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Jdk {
    /// The version that its `release` file states.
    pub(crate) version: String,
    /// `lib/modules` of Java 9 or later, or `rt.jar` of Java 8.
    pub(crate) image: PathBuf,
}

/// The class image below the home of a JDK: Java 9 or later, a JDK 8 and a JRE 8.
const IMAGES: [&str; 3] = ["lib/modules", "jre/lib/rt.jar", "lib/rt.jar"];
/// The folders that installers put a JDK in on this platform. On another platform, a Windows path is
/// relative: it can name a folder of the project.
const FOLDERS: &[&str] = if cfg!(windows) {
    &[
        "C:/Program Files/Java",
        "C:/Program Files/Eclipse Adoptium",
        "C:/Program Files/Microsoft",
    ]
} else if cfg!(target_os = "macos") {
    &[
        "/Library/Java/JavaVirtualMachines",
        "/opt/homebrew/opt/openjdk/libexec",
        "/usr/local/opt/openjdk/libexec",
    ]
} else {
    &["/usr/lib/jvm", "/usr/java", "/opt/java"]
};
/// The same below the home directory of the user.
const USER_FOLDERS: [&str; 3] = [
    "Library/Java/JavaVirtualMachines",
    ".sdkman/candidates/java",
    ".jdks",
];

/// The JDK of `JAVA_HOME`, or else the newest JDK of the known folders. The project at `root` cannot
/// supply it: a JDK decides the target of a call.
pub(crate) fn find(root: &str) -> Option<Jdk> {
    let mut folders: Vec<_> = FOLDERS.iter().map(PathBuf::from).collect();
    if let Some(user) = std::env::home_dir() {
        folders.extend(USER_FOLDERS.iter().map(|folder| user.join(folder)));
    }
    let home = std::env::var_os("JAVA_HOME").filter(|home| !home.is_empty());
    let root = std::fs::canonicalize(root).ok()?;
    find_in(&root, home.map(PathBuf::from).as_deref(), &folders)
}

fn find_in(root: &Path, home: Option<&Path>, folders: &[PathBuf]) -> Option<Jdk> {
    home.and_then(|home| read(root, home)).or_else(|| {
        folders
            .iter()
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter_map(|home| {
                read(root, &home).or_else(|| read(root, &home.join("Contents/Home")))
            })
            .max_by_key(|jdk| (numbers(&jdk.version), jdk.image.clone()))
    })
}

/// The JDK at `home`, with the version that its `release` file states. A relative path and a path into
/// the project at `root` name no JDK.
fn read(root: &Path, home: &Path) -> Option<Jdk> {
    let mut images = IMAGES.iter().map(|image| home.join(image));
    let image = images.find(|image| image.is_file())?;
    let outside = |path: &Path| std::fs::canonicalize(path).is_ok_and(|at| !at.starts_with(root));
    if !home.is_absolute() || !outside(home) || !outside(&image) {
        return None;
    }
    let release = std::fs::read_to_string(home.join("release")).unwrap_or_default();
    let version = release
        .lines()
        .find_map(|line| line.strip_prefix("JAVA_VERSION="))
        .map_or("of unknown version", |written| {
            written.trim().trim_matches('"')
        });
    Some(Jdk {
        version: version.to_owned(),
        image,
    })
}

/// `1.8.0_402` is older than `17.0.2`.
fn numbers(version: &str) -> Vec<u32> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect()
}

/// The JDK that a code index of the project at `root` uses, so that no index of another JDK is used.
/// A repaired image can keep its size, so its modification time counts too. Every check asks for this
/// value, and a hash of a real image needs about 0.3 s.
pub fn code_tool(root: &str) -> Result<String, String> {
    let jdk = find(root);
    let state = jdk
        .as_ref()
        .and_then(|jdk| std::fs::metadata(&jdk.image).ok())
        .map(|image| (image.len(), image.modified().ok()));
    serde_json::to_string(&(jdk, state)).map_err(|why| format!("cannot encode the JDK: {why}"))
}

#[cfg(test)]
#[path = "../tests/unit/jdk_tests.rs"]
mod tests;
