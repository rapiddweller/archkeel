// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read project files and derive paths and namespaces for manifest detection.
use super::interface::ProjectFiles;
use crate::refusal::{refused, Refusal};
use crate::repository::{self, Root};
use archkeel_facts::envelope::CollectorFailure;
use archkeel_facts::request::{Request, SyntaxSettings};

pub(super) fn syntax_candidates<S: SyntaxSettings>(
    request: &Request<S>,
) -> Result<Vec<String>, CollectorFailure> {
    crate::git::project_files(
        std::path::Path::new(&request.source.root),
        &[format!("**/*.{}", S::extension())],
    )
    .map_err(|why| why.to_string().into())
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

fn entry_type(root: &Root, path: &str) -> Result<Option<std::fs::FileType>, Refusal> {
    match root.contained(path) {
        Some(target) => target
            .metadata()
            .map(|m| Some(m.file_type()))
            .map_err(|_| refused("config", format!("cannot inspect {path}"))),
        None if root.absent(path) => Ok(None),
        None => Err(refused("config", format!("cannot inspect {path}"))),
    }
}

impl ProjectFiles for Root {
    fn root_name(&self) -> Option<&str> {
        self.path().file_name().and_then(|name| name.to_str())
    }

    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, Refusal> {
        match self.read(path, repository::MAX_CONFIG_BYTES) {
            Ok(Some((_, bytes))) => Ok(Some(bytes)),
            Ok(None) if self.absent(path) => Ok(None),
            Ok(None) => Err(refused("config", format!("cannot read {path}"))),
            Err(repository::Over(_)) => Err(refused("config", format!("{path} is too large"))),
        }
    }

    fn is_file(&self, path: &str) -> Result<bool, Refusal> {
        Ok(entry_type(self, path)?.is_some_and(|kind| kind.is_file()))
    }

    fn is_dir(&self, path: &str) -> Result<bool, Refusal> {
        Ok(entry_type(self, path)?.is_some_and(|kind| kind.is_dir()))
    }

    fn child_names(&self, dir: &str) -> Result<Vec<String>, Refusal> {
        self.names_of(dir, false)
            .ok_or_else(|| refused("config", format!("cannot list {dir}")))
    }
}
