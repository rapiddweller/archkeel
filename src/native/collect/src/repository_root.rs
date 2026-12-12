// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The canonical repository root boundary, contained file reads, and directory read errors.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// The work budget of the survey and directory walks: the most entries below the root (AD-406, #1099).
pub(crate) const MAX_ENTRIES: usize = 100_000;

/// The repository root: a canonical absolute directory.
#[derive(Clone, Debug)]
pub(crate) struct Root(PathBuf);

/// A file over the byte budget of its read.
#[derive(Debug, PartialEq, Eq)]
pub struct Over(pub String);

/// Why a controlled repository read failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectoryReadError {
    /// The named path could not be read.
    Unreadable,
    /// The path escapes the root or follows a link.
    Escape,
    /// The read exceeds the repository work budget.
    TooMany,
    /// A write found the target or a parent directory changed between the check and the rename.
    Changed,
    /// The write failed, and what it made (the temporary file or a directory) could not be removed.
    Residue,
    /// The rename succeeded, but the file is not at its path from the root: a directory moved in the window.
    Misplaced,
    /// The write is done; earlier temporary files of this file could not be removed.
    Leftover,
}

/// Only disk paths with ordinary Win32 names can lose their verbatim prefix (AD-442).
#[cfg(any(windows, test))]
pub(crate) fn disk_text(text: &str) -> Option<&str> {
    let plain = text.strip_prefix(r"\\?\").unwrap_or(text);
    let bytes = plain.as_bytes();
    if !matches!(bytes, [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic()) {
        return None;
    }
    let rest = plain.get(3..)?;
    (rest.is_empty() || rest.split('\\').all(ordinary_name)).then_some(plain)
}

#[cfg(any(windows, test))]
fn ordinary_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|ch| ch < ' ' || r#"/:<>"|?*"#.contains(ch))
        && !device
}

/// Keep one form for the request, the reported root and the contained reads.
pub(crate) fn local_path(path: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use std::path::Prefix;
        match path.components().next()? {
            Component::Prefix(prefix)
                if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) =>
            {
                disk_text(path.to_str()?).map(PathBuf::from)
            }
            _ => None,
        }
    }
    #[cfg(not(windows))]
    Some(path.to_path_buf())
}

impl Root {
    /// The root of `text`. It must be absolute and canonical, as the shell resolves it, so the
    /// root of the request and the snapshot root of the collector are one path.
    pub(crate) fn of(text: &str) -> Result<Root, String> {
        let path = Path::new(text);
        if !path.is_absolute() {
            return Err(format!("the root {text} is not an absolute path"));
        }
        let path = local_path(path).ok_or_else(|| {
            format!("the root {text} is not canonical or not a supported local disk path")
        })?;
        let canonical = fs::canonicalize(&path)
            .map_err(|error| format!("the root {text} cannot be resolved: {error}"))?;
        let canonical = local_path(&canonical)
            .ok_or_else(|| format!("the root {text} resolves to an unsupported path"))?;
        // The text, not the `Path`: `Path` equality skips a `.` part.
        if canonical.as_os_str() != path.as_os_str() {
            return Err(format!(
                "the root {text} is not canonical; it resolves to {}",
                canonical.display()
            ));
        }
        if !canonical.is_dir() {
            return Err(format!("the root {text} is not a directory"));
        }
        Ok(Root(canonical))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    /// The real path of `relative` when it resolves inside the root, else `None`.
    pub(crate) fn contained(&self, relative: &str) -> Option<PathBuf> {
        let target = local_path(&fs::canonicalize(self.0.join(relative)).ok()?)?;
        target.starts_with(&self.0).then_some(target)
    }

    pub(crate) fn absent(&self, relative: &str) -> bool {
        let (parent, name) = relative.rsplit_once('/').unwrap_or((".", relative));
        if name.is_empty() || matches!(name, "." | "..") {
            return false;
        }
        self.contained(parent).is_some_and(|folder| {
            folder.is_dir()
                && fs::symlink_metadata(folder.join(name))
                    .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
        })
    }

    /// The repository-relative POSIX path of a contained real path.
    pub(crate) fn identity(&self, target: &Path) -> Option<String> {
        let rest = target.strip_prefix(&self.0).ok()?;
        let parts: Option<Vec<&str>> = rest
            .components()
            .map(|part| match part {
                Component::Normal(name) => name.to_str(),
                _ => None,
            })
            .collect();
        Some(parts?.join("/"))
    }

    /// `read_inside` of the shell: the identity and the bytes of a contained file, `None` when
    /// the path is missing, not a file or outside the root, and an error over `budget` bytes.
    pub(crate) fn read(
        &self,
        relative: &str,
        budget: u64,
    ) -> Result<Option<(String, Vec<u8>)>, Over> {
        let Some(target) = self.contained(relative) else {
            return Ok(None);
        };
        let Some(identity) = self.identity(&target) else {
            return Ok(None);
        };
        if !target.is_file() {
            return Ok(None);
        }
        let Ok(file) = fs::File::open(&target) else {
            return Ok(None);
        };
        let mut bytes = Vec::new();
        if file
            .take(budget.saturating_add(1))
            .read_to_end(&mut bytes)
            .is_err()
        {
            return Ok(None);
        }
        if bytes.len() as u64 > budget {
            return Err(Over(relative.to_owned()));
        }
        Ok(Some((identity, bytes)))
    }

    /// `load_config`: the path is a contained directory, or a file when `file_too`.
    /// The names of a directory as a listing input records them (AD-538): the sorted names of its
    /// files and directories (a link counts as what it resolves to), one for each line. `None`
    /// when the directory cannot be read.
    pub(crate) fn names_of(&self, relative: &str) -> Option<String> {
        let path = self.contained(relative.trim_end_matches('/'))?;
        let mut names = Vec::new();
        for entry in std::fs::read_dir(path).ok()? {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            let kind = std::fs::metadata(entry.path()).ok()?;
            if kind.is_file() || kind.is_dir() {
                names.push(name);
            }
        }
        names.sort();
        Some(names.join("\n"))
    }

    pub(crate) fn is_dir_or_file(&self, relative: &str, file_too: bool) -> bool {
        self.contained(relative)
            .is_some_and(|target| target.is_dir() || (file_too && target.is_file()))
    }

    /// `load_config`: the path is a contained file.
    pub(crate) fn is_file(&self, relative: &str) -> bool {
        self.contained(relative)
            .is_some_and(|target| target.is_file())
    }
}
