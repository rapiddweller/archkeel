// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Single authoritative standalone-project manifest detector (OD-4).
//!
//! Both optional-TOML configuration resolution (`config_resolve`) and Core part discovery (`part`)
//! use the same detectors. Only Discovery may admit independent scopes in one directory.

use crate::config_scope::DeclaredScan;
use crate::refusal::{refused, ProjectFailure, Refusal, RefusalKind};
use crate::repository::{self, Root};
use archkeel_facts::language::Language;
use std::collections::BTreeMap;

mod layouts;
use layouts::{
    detect_dart, detect_python, detect_rust, detect_typescript, join_rel, DetectedProject,
    ProjectFiles, IGNORED_DIRS,
};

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

struct CallbackFiles<R, D> {
    read_file: R,
    child_dirs: D,
}

impl<R, D> ProjectFiles for CallbackFiles<R, D>
where
    R: Fn(&str) -> Result<Option<Vec<u8>>, String>,
    D: Fn(&str) -> Result<Vec<String>, String>,
{
    fn root_name(&self) -> Option<&str> {
        None
    }

    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, Refusal> {
        (self.read_file)(path).map_err(|why| refused("config", why))
    }

    fn is_file(&self, path: &str) -> Result<bool, Refusal> {
        Ok(self.read_file(path)?.is_some())
    }

    fn is_dir(&self, path: &str) -> Result<bool, Refusal> {
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        Ok(self.child_names(parent)?.iter().any(|child| child == name))
    }

    fn child_names(&self, dir: &str) -> Result<Vec<String>, Refusal> {
        let clean = if dir == "." { "" } else { dir };
        let dirs = (self.child_dirs)(clean).map_err(|why| refused("config", why))?;
        Ok(dirs
            .into_iter()
            .map(|entry| entry.rsplit('/').next().unwrap_or(&entry).to_owned())
            .collect())
    }
}

/// Detect whether `base_dir` holds a single unambiguous standalone project manifest and return
/// its repository-relative owned source roots (`None` when no standalone project is present).
pub(crate) fn standalone_project_roots(
    base_dir: &str,
    part_id: &str,
    read_file: impl Fn(&str) -> Result<Option<Vec<u8>>, String>,
    child_dirs: impl Fn(&str) -> Result<Vec<String>, String>,
) -> Result<Option<Vec<String>>, String> {
    let fs = CallbackFiles {
        read_file,
        child_dirs,
    };
    let mut found = probe_directory(&fs, base_dir, Purpose::Standalone)
        .map_err(|refusal| refusal.to_string())?;
    match found.len() {
        0 => Ok(None),
        1 => Ok(Some(found.remove(0).owned_roots)),
        _ => {
            let languages: Vec<&str> = found
                .iter()
                .map(|item| item.scan.language.as_str())
                .collect();
            let display_dir = if base_dir.is_empty() { "." } else { base_dir };
            Err(format!(
                "part {part_id} in {display_dir} has an ambiguous project layout ({}); declare scan in .archkeel.json or provide archkeel.toml",
                languages.join(", ")
            ))
        }
    }
}

/// Detect deterministic single-language project evidence in `base_dir`.
/// Refuses when zero languages match or when more than one language matches (never guesses).
pub(crate) fn detect_single_language(root: &Root, base_dir: &str) -> Result<DeclaredScan, Refusal> {
    one_project(root, base_dir)?.ok_or_else(no_project)
}

fn no_project() -> Refusal {
    refused("config", "cannot read archkeel.toml: no archkeel.toml, no contract scan, and no deterministic single-language project found")
}

fn one_project(root: &Root, base_dir: &str) -> Result<Option<DeclaredScan>, Refusal> {
    let mut found = probe_directory(root, base_dir, Purpose::Standalone)?;
    match found.len() {
        0 => Ok(None),
        1 => Ok(Some(found.remove(0).scan)),
        _ => {
            let languages: Vec<&str> = found
                .iter()
                .map(|item| item.scan.language.as_str())
                .collect();
            Err(refused(
                "config",
                format!(
                    "ambiguous project layout ({}) in {base_dir}: declare scan in .archkeel.json or provide archkeel.toml",
                    languages.join(", ")
                ),
            ))
        }
    }
}

enum Purpose<'a> {
    Standalone,
    Discovery {
        manifests: &'a [&'a str],
        failures: &'a mut Vec<ProjectFailure>,
    },
}

struct Detector {
    manifests: &'static [&'static str],
    language: Language,
}

const DETECTORS: &[Detector] = &[
    Detector {
        manifests: &["Cargo.toml"],
        language: Language::Rust,
    },
    Detector {
        manifests: &["tsconfig.json"],
        language: Language::TypeScript,
    },
    Detector {
        manifests: &["pubspec.yaml"],
        language: Language::Dart,
    },
    Detector {
        manifests: &["pyproject.toml", "setup.py"],
        language: Language::Python,
    },
];

fn probe_directory(
    fs: &impl ProjectFiles,
    base_dir: &str,
    mut purpose: Purpose<'_>,
) -> Result<Vec<DetectedProject>, Refusal> {
    let dir = if base_dir == "." { "" } else { base_dir };
    let mut found = Vec::new();
    for detector in DETECTORS {
        for name in detector.manifests {
            if matches!(&purpose, Purpose::Discovery { manifests, .. } if !manifests.contains(name))
            {
                continue;
            }
            let path = join_rel(dir, name);
            if !fs.is_file(&path)? {
                continue;
            }
            let result = match detector.language {
                Language::Rust => detect_rust(fs, dir, &path),
                Language::TypeScript => detect_typescript(fs, dir, &path),
                Language::Dart => detect_dart(fs, dir, &path),
                Language::Python => {
                    detect_python(fs, dir, &path, matches!(purpose, Purpose::Discovery { .. }))
                }
            };
            match result {
                Ok(Some(project)) => found.push(project),
                Ok(None) => {}
                Err(error) if error.kind == RefusalKind::Project => match &mut purpose {
                    Purpose::Standalone => return Err(error),
                    Purpose::Discovery { failures, .. } => failures.push(ProjectFailure {
                        id: path.clone(),
                        manifest: path,
                        reason: error.reason,
                    }),
                },
                Err(error) => return Err(error),
            }
            break;
        }
    }
    Ok(found)
}

#[cfg(all(test, unix))]
#[test]
fn discovery_refuses_unreadable_inputs_but_allows_absent_manifests() {
    let dir = crate::repository::tests::scratch("project-detect");
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    assert!(root.read_file("Cargo.toml").unwrap().is_none());
    std::fs::write(dir.join("LICENSE"), "").unwrap();
    assert!(root.child_names(".").unwrap().is_empty());
    for name in ["tsconfig.json", "pyproject.toml", "setup.py"] {
        std::os::unix::fs::symlink("missing", dir.join(name)).unwrap();
        assert!(ProjectFiles::is_file(&root, name).is_err());
    }
    std::os::unix::fs::symlink("missing", dir.join("Cargo.toml")).unwrap();
    assert!(root.read_file("Cargo.toml").is_err());
    assert!(root.child_names(".").is_err());
}

#[test]
fn discovery_only_probes_git_visible_manifests() {
    use std::fs;

    let dir = crate::repository::tests::scratch("manifest-inventory");
    assert!(std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&dir)
        .status()
        .unwrap()
        .success());
    fs::write(dir.join(".gitignore"), "Cargo.toml\npyproject.toml\n").unwrap();
    fs::write(dir.join("Cargo.toml"), "[workspace]").unwrap();
    fs::create_dir_all(dir.join("app/pkg")).unwrap();
    fs::write(dir.join("app/pkg/__init__.py"), "").unwrap();
    fs::write(dir.join("app/setup.py"), "").unwrap();
    fs::write(dir.join("app/pyproject.toml"), "[").unwrap();
    let root = Root::of(dir.to_str().unwrap()).unwrap();
    let mut failures = Vec::new();
    let projects = discovery_projects(&root, &mut failures).unwrap();
    assert_eq!(
        projects.iter().map(|p| p.1.as_str()).collect::<Vec<_>>(),
        ["app/setup.py"]
    );
    assert!(failures.is_empty());
    assert_eq!(detect_single_language(&root, ".").unwrap().language, "rust");

    fs::write(dir.join(".gitignore"), "pyproject.toml\n").unwrap();
    let projects = discovery_projects(&root, &mut failures).unwrap();
    assert_eq!(
        projects.iter().map(|p| p.1.as_str()).collect::<Vec<_>>(),
        ["Cargo.toml", "app/setup.py"]
    );
    assert!(failures.is_empty());

    fs::write(dir.join(".gitignore"), "").unwrap();
    let projects = discovery_projects(&root, &mut failures).unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].1, "Cargo.toml");
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].manifest, "app/pyproject.toml");
}

/// Git supplies the candidate manifests. The shared detectors interpret them in priority order.
pub(super) fn discovery_projects(
    root: &Root,
    failures: &mut Vec<ProjectFailure>,
) -> Result<Vec<(String, String, DeclaredScan)>, Refusal> {
    let paths: Vec<_> = DETECTORS
        .iter()
        .flat_map(|d| d.manifests)
        .map(|name| format!("**/{name}"))
        .collect();
    let listing = crate::git::files(root.path(), &paths, &[])
        .map_err(|why| refused("config", format!("cannot list project manifests: {why}")))?;
    if !listing.status.success() || !listing.stderr.is_empty() {
        return Err(refused("config", "cannot list project manifests with Git"));
    }
    let names = std::str::from_utf8(&listing.stdout)
        .map_err(|_| refused("config", "a project manifest path is not UTF-8"))?;
    let mut dirs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for path in names.split_terminator('\0') {
        let (dir, manifest) = path.rsplit_once('/').unwrap_or((".", path));
        if !dir
            .split('/')
            .any(|name| IGNORED_DIRS.contains(&name) || name == "fixtures")
        {
            dirs.entry(dir).or_default().push(manifest);
        }
    }
    let mut projects = Vec::new();
    for (dir, manifests) in dirs {
        let purpose = Purpose::Discovery {
            manifests: &manifests,
            failures,
        };
        for project in probe_directory(root, dir, purpose)? {
            projects.push((dir.to_owned(), project.manifest, project.scan));
        }
    }
    if projects.is_empty() && failures.is_empty() {
        return Err(no_project());
    }
    Ok(projects)
}
