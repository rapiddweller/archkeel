// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Single authoritative standalone-project manifest detector (OD-4).
//!
//! Both optional-TOML configuration resolution (`config_resolve`) and Core part discovery (`part`)
//! call this module so project detection never diverges and ambiguous multi-language directories
//! are always refused rather than guessed.

use crate::config_scope::DeclaredScan;
use crate::refusal::{refused, Refusal};
use crate::repository::{self, Root};

trait ProjectFiles {
    fn root_name(&self) -> Option<&str>;
    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, Refusal>;
    fn is_file(&self, path: &str) -> Result<bool, Refusal>;
    fn is_dir(&self, path: &str) -> Result<bool, Refusal>;
    fn child_names(&self, dir: &str) -> Result<Vec<String>, Refusal>;
}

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

struct DetectedProject {
    scan: DeclaredScan,
    owned_roots: Vec<String>,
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
    let mut found = detect_candidates(&fs, base_dir).map_err(|refusal| refusal.to_string())?;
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
    let mut found = detect_candidates(root, base_dir)?;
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

fn detect_candidates(
    fs: &impl ProjectFiles,
    base_dir: &str,
) -> Result<Vec<DetectedProject>, Refusal> {
    let dir = if base_dir == "." { "" } else { base_dir };
    let mut found = Vec::new();
    if let Some(rust) = detect_rust(fs, dir)? {
        found.push(rust);
    }
    if let Some(ts) = detect_typescript(fs, dir)? {
        found.push(ts);
    }
    if let Some(dart) = detect_dart(fs, dir)? {
        found.push(dart);
    }
    if let Some(python) = detect_python(fs, dir)? {
        found.push(python);
    }
    Ok(found)
}

fn join_rel(base_dir: &str, child: &str) -> String {
    if base_dir.is_empty() || base_dir == "." {
        child.to_owned()
    } else {
        format!("{base_dir}/{child}")
    }
}

fn dir_or_dot(base_dir: &str) -> String {
    if base_dir.is_empty() {
        ".".to_owned()
    } else {
        base_dir.to_owned()
    }
}

fn fallback_namespace(root_name: Option<&str>, base_dir: &str) -> String {
    let raw = if base_dir.is_empty() || base_dir == "." {
        root_name.unwrap_or("app")
    } else {
        base_dir.rsplit('/').next().unwrap_or("app")
    };
    sanitize_identifier(raw)
}

fn sanitize_identifier(raw: &str) -> String {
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

fn detect_rust(fs: &impl ProjectFiles, base_dir: &str) -> Result<Option<DetectedProject>, Refusal> {
    let manifest = join_rel(base_dir, "Cargo.toml");
    let Some(bytes) = fs.read_file(&manifest)? else {
        return Ok(None);
    };
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| refused("config", format!("invalid {manifest}: not UTF-8")))?;
    let table: toml::Table = text
        .parse()
        .map_err(|error| refused("config", format!("invalid {manifest}: {error}")))?;
    let namespace = table
        .get("package")
        .and_then(toml::Value::as_table)
        .and_then(|pkg| pkg.get("name"))
        .and_then(toml::Value::as_str)
        .map(sanitize_identifier)
        .or_else(|| {
            table
                .contains_key("workspace")
                .then(|| fallback_namespace(fs.root_name(), base_dir))
        });
    let Some(namespace) = namespace else {
        return Ok(None);
    };
    let root = dir_or_dot(base_dir);
    Ok(Some(DetectedProject {
        scan: DeclaredScan {
            language: "rust".to_owned(),
            roots: vec![root.clone()],
            namespace,
            tsconfig: None,
        },
        owned_roots: vec![root],
    }))
}

fn detect_typescript(
    fs: &impl ProjectFiles,
    base_dir: &str,
) -> Result<Option<DetectedProject>, Refusal> {
    let tsconfig = join_rel(base_dir, "tsconfig.json");
    if !fs.is_file(&tsconfig)? {
        return Ok(None);
    }
    let package_name = fs
        .read_file(&join_rel(base_dir, "package.json"))?
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|doc| doc.get("name")?.as_str().map(sanitize_identifier));
    let namespace = package_name.unwrap_or_else(|| fallback_namespace(fs.root_name(), base_dir));
    // Part ownership separates a conventional src tree from sibling projects.
    // The compiler can still select other files inside the project boundary.
    let src = join_rel(base_dir, "src");
    let owned = if fs.is_dir(&src)? {
        src
    } else {
        dir_or_dot(base_dir)
    };
    Ok(Some(DetectedProject {
        scan: DeclaredScan {
            language: "typescript".to_owned(),
            roots: vec![dir_or_dot(base_dir)],
            namespace,
            tsconfig: Some(tsconfig),
        },
        owned_roots: vec![owned],
    }))
}

fn detect_dart(fs: &impl ProjectFiles, base_dir: &str) -> Result<Option<DetectedProject>, Refusal> {
    let pubspec = join_rel(base_dir, "pubspec.yaml");
    let Some(bytes) = fs.read_file(&pubspec)? else {
        return Ok(None);
    };
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| refused("config", format!("invalid {pubspec}: not UTF-8")))?;
    let name = archkeel_dart_collector::package_name(text)
        .map_err(|error| refused("config", format!("invalid {pubspec}: {error}")))?;
    let Some(namespace) = name.map(|raw| sanitize_identifier(&raw)) else {
        return Ok(None);
    };
    let lib = join_rel(base_dir, "lib");
    let scan_root = if fs.is_dir(&lib)? {
        lib
    } else {
        dir_or_dot(base_dir)
    };
    Ok(Some(DetectedProject {
        scan: DeclaredScan {
            language: "dart".to_owned(),
            roots: vec![scan_root.clone()],
            namespace,
            tsconfig: None,
        },
        owned_roots: vec![scan_root],
    }))
}

fn detect_python(
    fs: &impl ProjectFiles,
    base_dir: &str,
) -> Result<Option<DetectedProject>, Refusal> {
    let has_manifest = fs.is_file(&join_rel(base_dir, "pyproject.toml"))?
        || fs.is_file(&join_rel(base_dir, "setup.py"))?;
    if !has_manifest {
        return Ok(None);
    }
    let src = join_rel(base_dir, "src");
    let src_pkgs = if fs.is_dir(&src)? {
        regular_python_packages(fs, &src)?
    } else {
        Vec::new()
    };
    let (scan_root, pkg_parent, packages) = if !src_pkgs.is_empty() {
        (src.clone(), src, src_pkgs)
    } else {
        (
            dir_or_dot(base_dir),
            base_dir.to_owned(),
            regular_python_packages(fs, base_dir)?,
        )
    };
    if packages.is_empty() {
        return Ok(None);
    }
    // Report the concrete Python package directories so container roots (e.g. root `pyproject.toml`
    // packaging `src/archkeel` when `src/archkeel` is a child part) are distinguished cleanly from
    // root-owned packages sitting beside child parts.
    let owned_roots = packages
        .iter()
        .map(|pkg| join_rel(&pkg_parent, pkg))
        .collect();
    let namespace = if packages.len() == 1 {
        packages[0].clone()
    } else {
        String::new()
    };
    Ok(Some(DetectedProject {
        scan: DeclaredScan {
            language: "python".to_owned(),
            roots: vec![scan_root],
            namespace,
            tsconfig: None,
        },
        owned_roots,
    }))
}

const IGNORED_DIRS: [&str; 10] = [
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

fn regular_python_packages(fs: &impl ProjectFiles, dir: &str) -> Result<Vec<String>, Refusal> {
    let mut pkgs = Vec::new();
    for name in fs.child_names(dir)? {
        if !name.is_empty()
            && !name.starts_with('.')
            && !IGNORED_DIRS.contains(&name.as_str())
            && is_python_identifier(&name)
            && fs.is_file(&join_rel(dir, &format!("{name}/__init__.py")))?
        {
            pkgs.push(name);
        }
    }
    Ok(pkgs)
}

fn is_python_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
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

/// Candidate directories come from Git. The same detector owns each manifest decision.
pub(crate) fn discovery_projects(root: &Root) -> Result<Vec<(String, DeclaredScan)>, Refusal> {
    let manifests = [
        "Cargo.toml",
        "tsconfig.json",
        "pyproject.toml",
        "setup.py",
        "pubspec.yaml",
    ];
    let paths = manifests.map(|name| format!("**/{name}"));
    let listing = crate::git::files(root.path(), &paths, &[])
        .map_err(|why| refused("config", format!("cannot list project manifests: {why}")))?;
    if !listing.status.success() || !listing.stderr.is_empty() {
        return Err(refused("config", "cannot list project manifests with Git"));
    }
    let names = std::str::from_utf8(&listing.stdout)
        .map_err(|_| refused("config", "a project manifest path is not UTF-8"))?;
    let mut dirs = std::collections::BTreeSet::from(["."]);
    for path in names.split_terminator('\0') {
        let Some((dir, _)) = path.rsplit_once('/') else {
            continue;
        };
        if !dir
            .split('/')
            .any(|name| IGNORED_DIRS.contains(&name) || name == "fixtures")
        {
            dirs.insert(dir);
        }
    }
    let mut projects = Vec::new();
    for dir in dirs {
        let Some(scan) = one_project(root, dir)? else {
            continue;
        };
        projects.push((dir.to_owned(), scan));
    }
    if projects.is_empty() {
        return Err(no_project());
    }
    Ok(projects)
}
