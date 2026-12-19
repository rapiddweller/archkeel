// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Interpret each ecosystem's manifest and source layout within its project directory.

use crate::config_scope::DeclaredScan;
use crate::refusal::{refused, Refusal};

pub(super) trait ProjectFiles {
    fn root_name(&self) -> Option<&str>;
    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, Refusal>;
    fn is_file(&self, path: &str) -> Result<bool, Refusal>;
    fn is_dir(&self, path: &str) -> Result<bool, Refusal>;
    fn child_names(&self, dir: &str) -> Result<Vec<String>, Refusal>;
}

pub(super) struct DetectedProject {
    pub(super) manifest: String,
    pub(super) scan: DeclaredScan,
    pub(super) owned_roots: Vec<String>,
}

pub(super) fn join_rel(base_dir: &str, child: &str) -> String {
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

pub(super) fn detect_rust(
    fs: &impl ProjectFiles,
    cargo: &mut crate::cargo_metadata::CargoMetadata,
    root_path: Option<&std::path::Path>,
    base_dir: &str,
    manifest: &str,
) -> Result<Option<DetectedProject>, Refusal> {
    let Some(root_path) = root_path else {
        return Err(Refusal::project(format!(
            "cannot read {manifest}: cargo metadata requires a filesystem directory"
        )));
    };
    let manifest_abs = root_path.join(manifest);
    let canon_manifest = manifest_abs
        .canonicalize()
        .map_err(|error| Refusal::project(format!("invalid {manifest}: {error}")))?;
    let meta = std::fs::metadata(&canon_manifest)
        .map_err(|error| Refusal::project(format!("invalid {manifest}: {error}")))?;
    if meta.len() > crate::repository::MAX_CONFIG_BYTES {
        return Err(refused("config", format!("{manifest} is too large")));
    }
    let cached = cargo
        .read(&canon_manifest, Some(root_path))
        .map_err(|error| Refusal::project(error.display()))?;
    let canon_str = canon_manifest.to_string_lossy().replace('\\', "/");
    let pkg = cached
        .workspace
        .packages
        .iter()
        .find(|pkg| pkg.manifest_path == canon_str);
    let namespace = if let Some(pkg) = pkg {
        sanitize_identifier(&pkg.name)
    } else if !cached.workspace.root_dir.is_empty() {
        fallback_namespace(fs.root_name(), base_dir)
    } else {
        return Ok(None);
    };
    let root = dir_or_dot(base_dir);
    Ok(Some(DetectedProject {
        manifest: manifest.to_owned(),
        scan: DeclaredScan {
            language: "rust".to_owned(),
            roots: vec![root.clone()],
            namespace,
            tsconfig: None,
        },
        owned_roots: vec![root],
    }))
}

pub(super) fn detect_typescript(
    fs: &impl ProjectFiles,
    base_dir: &str,
    tsconfig: &str,
) -> Result<Option<DetectedProject>, Refusal> {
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
        manifest: tsconfig.to_owned(),
        scan: DeclaredScan {
            language: "typescript".to_owned(),
            roots: vec![dir_or_dot(base_dir)],
            namespace,
            tsconfig: Some(tsconfig.to_owned()),
        },
        owned_roots: vec![owned],
    }))
}

pub(super) fn detect_dart(
    fs: &impl ProjectFiles,
    base_dir: &str,
    pubspec: &str,
) -> Result<Option<DetectedProject>, Refusal> {
    let Some(bytes) = fs.read_file(pubspec)? else {
        return Ok(None);
    };
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| Refusal::project(format!("invalid {pubspec}: not UTF-8")))?;
    let name = archkeel_dart_collector::package_name(text)
        .map_err(|error| Refusal::project(format!("invalid {pubspec}: {error}")))?;
    let namespace = name.map(|raw| sanitize_identifier(&raw)).ok_or_else(|| {
        Refusal::project(format!(
            "invalid {pubspec}: missing or invalid package name"
        ))
    })?;
    let lib = join_rel(base_dir, "lib");
    let scan_root = if fs.is_dir(&lib)? {
        lib
    } else {
        dir_or_dot(base_dir)
    };
    Ok(Some(DetectedProject {
        manifest: pubspec.to_owned(),
        scan: DeclaredScan {
            language: "dart".to_owned(),
            roots: vec![scan_root.clone()],
            namespace,
            tsconfig: None,
        },
        owned_roots: vec![scan_root],
    }))
}

pub(super) fn detect_python(
    fs: &impl ProjectFiles,
    base_dir: &str,
    manifest: &str,
    discovery: bool,
) -> Result<Option<DetectedProject>, Refusal> {
    let declared = if manifest.ends_with("setup.py") {
        None
    } else {
        fs.read_file(manifest)?
            .map(|bytes| archkeel_python_collector::python_source(&bytes))
            .transpose()
            .map_err(Refusal::project)?
            .flatten()
    };
    let src = archkeel_source::paths::join(base_dir, declared.as_deref().unwrap_or("src"));
    if !archkeel_facts::identity::inside(&src) {
        return Err(refused(
            "config",
            format!("{manifest}: python-source escapes repository"),
        ));
    }
    if !archkeel_source::paths::within(&dir_or_dot(base_dir), &src) {
        return Err(Refusal::project(format!(
            "{manifest}: python-source escapes project"
        )));
    }
    let src_pkgs = if fs.is_dir(&src)? {
        regular_python_packages(fs, &src)?
    } else {
        Vec::new()
    };
    let (scan_root, pkg_parent, packages) = if !src_pkgs.is_empty() || declared.is_some() {
        (src.clone(), src, src_pkgs)
    } else {
        (
            dir_or_dot(base_dir),
            base_dir.to_owned(),
            regular_python_packages(fs, base_dir)?,
        )
    };
    if packages.is_empty() {
        if declared.is_some() && discovery {
            return Err(Refusal::project(format!(
                "no importable packages in declared python-source {scan_root}"
            )));
        }
        return Ok(None);
    }
    // Report the concrete Python package directories so container roots (e.g. root `pyproject.toml`
    // packaging `src/archkeel` when `src/archkeel` is a child part) are distinguished cleanly from
    // root-owned packages sitting beside child parts.
    let owned_roots: Vec<String> = packages
        .iter()
        .map(|pkg| join_rel(&pkg_parent, pkg))
        .collect();
    // A dedicated import root can contain independent modules beside the package.
    // Flat projects must not treat every repository directory as part of one package.
    let namespace = if packages.len() == 1 && (!discovery || scan_root == dir_or_dot(base_dir)) {
        packages[0].clone()
    } else {
        String::new()
    };
    Ok(Some(DetectedProject {
        manifest: manifest.to_owned(),
        scan: DeclaredScan {
            language: "python".to_owned(),
            roots: if !discovery || namespace.is_empty() {
                vec![scan_root]
            } else {
                owned_roots.clone()
            },
            namespace,
            tsconfig: None,
        },
        owned_roots,
    }))
}

pub(super) const IGNORED_DIRS: [&str; 10] = [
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
