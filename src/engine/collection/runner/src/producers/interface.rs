// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Operations on a concrete producer. Detection and collection state stay local to it.
use crate::config::Config;
use crate::config_scope::DeclaredScan;
use crate::observations::{ClaimFailure, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::{self, Root};
use archkeel_facts::data::entry_points::EntryPoints;
use archkeel_facts::envelope::{Facts, Reply};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{Request, Resolver};

#[derive(Clone, Copy)]
pub(crate) struct Scan<'a> {
    pub(crate) root: &'a str,
    pub(crate) exclude_tests: bool,
    pub(crate) code_index: bool,
}

#[derive(Default)]
pub(crate) struct Files {
    pub(super) excluded: Vec<String>,
    pub(super) manifest: Option<String>,
}

pub(crate) struct Registration {
    pub(crate) manifests: &'static [&'static str],
    pub(crate) priority: u8,
    pub(crate) tests: bool,
}

pub(crate) trait Producer {
    type Detection;
    type Prepared;
    const MANIFESTS: &'static [&'static str] = &[];
    const PRIORITY: u8 = 255;
    fn entry_points(
        _: &Root,
        _: Option<&str>,
        _: &[(&str, &str)],
        _: Option<&Resolver>,
    ) -> Option<EntryPoints> {
        None
    }
    const TESTS: bool = false;
    const FEATURES: &'static [&'static str] = &[];
    // Admission permissions for specific evidence, independent of rule capabilities.
    const ROUTES: bool = false;
    const HTTP_GETS: bool = false;
    const WRITTEN_TARGETS: bool = false;
    fn permissions() -> Permissions {
        Permissions {
            routes: Self::ROUTES,
            http_gets: Self::HTTP_GETS,
            written_targets: Self::WRITTEN_TARGETS,
        }
    }
    fn registration() -> Registration {
        Registration {
            manifests: Self::MANIFESTS,
            priority: Self::PRIORITY,
            tests: Self::TESTS,
        }
    }
    fn detect(
        _: &Root,
        _: &mut Self::Detection,
        _: DetectionInput<'_>,
    ) -> Result<Option<DetectedProject>, Refusal> {
        Ok(None)
    }
    fn configure(config: &Config) -> Resolver;
    fn version(config: &Config) -> Version {
        if config.exclude_test_sources {
            Version::V18
        } else {
            Version::V17
        }
    }
    fn collect(inputs: Self::Prepared, request: Request, explorer: bool) -> Production;
    fn check(facts: &Facts, scanned: Option<Scan<'_>>) -> Result<(), ClaimFailure>;
    fn bind(root: &Root, reply: &Reply) -> Result<(), Refusal>;
    fn is_test(_: &str) -> bool {
        false
    }
    fn code_index(_: &mut Resolver, _: Vec<String>) {}
}

pub(crate) struct Permissions {
    pub(super) routes: bool,
    pub(super) http_gets: bool,
    pub(super) written_targets: bool,
}

pub(crate) trait ProjectFiles {
    fn root_name(&self) -> Option<&str>;
    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, Refusal>;
    fn is_file(&self, path: &str) -> Result<bool, Refusal>;
    fn is_dir(&self, path: &str) -> Result<bool, Refusal>;
    fn child_names(&self, dir: &str) -> Result<Vec<String>, Refusal>;
}

pub(crate) struct DetectionInput<'a> {
    pub(crate) base_dir: &'a str,
    pub(crate) manifest: &'a str,
    pub(crate) discovery: bool,
}

pub(crate) struct DetectedProject {
    pub(crate) manifest: String,
    pub(crate) scan: DeclaredScan,
    pub(crate) owned_roots: Vec<String>,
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
