// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Python reports navigation coverage and binds ordered source bytes.
use super::declared::DeclaredLanguage;
use super::interface::{DetectedProject, DetectionInput, TestSources};
use super::interface::{Files, Producer, Registration, Scan, ScannedFile};
use super::project_files::{dir_or_dot, join_rel, ProjectTree, IGNORED_DIRS};
use crate::config::Config;
use crate::config::{flag, invalid, namespace, Refused};
use crate::config_scope::DeclaredScan;
use crate::entry_points::declared;
use crate::observations::{ClaimFailure, Observations, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use archkeel_facts::data::entry_points::{
    EntryBasis, EntryEvidence, EntryKind, EntryPoint, EntryPoints,
};
use archkeel_facts::envelope::{CollectionState, Facts, Profile, Reply};
use archkeel_facts::language::Language;
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{PythonPhase, PythonSettings, Request, Resolver};
use archkeel_python_collector::{Script, ScriptTable};
use archkeel_source::ReadScope;
use toml::{Table, Value};

pub(crate) struct Python;

impl Producer for Python {
    type Detection = ();
    type Prepared = Files;
    const REGISTRATION: Registration = Registration {
        manifests: &["pyproject.toml", "setup.py"],
        priority: 3,
        http_get_routes: true,
        process_launches: true,
        features: archkeel_python_collector::TEST_FEATURES,
        tests: Some(TestSources::Python),
        reads_inventory: true,
        ..Registration::EXPLICIT_ROOTS
    };

    fn entry_points(
        root: &Root,
        manifest: Option<&str>,
        files: &[ScannedFile<'_>],
        _: Option<&Resolver>,
        scope: &archkeel_source::ReadScope,
    ) -> Option<EntryPoints> {
        let mut found = EntryPoints::default();
        let manifest = manifest.unwrap_or("pyproject.toml");
        match root.path().to_str() {
            Some(text) => match archkeel_python_collector::scripts(text, manifest, scope.clone()) {
                Ok(scripts) => found
                    .entries
                    .extend(scripts.iter().map(|script| script_entry(script, manifest))),
                Err(why) => found.unread.push(format!("{manifest}: {why}")),
            },
            None => found
                .unread
                .push("pyproject.toml: the root is not UTF-8".to_owned()),
        }
        for ScannedFile { module, path } in files {
            if path.rsplit('/').next() == Some("__main__.py") {
                found
                    .entries
                    .push(observed(EntryKind::PythonMainModule, module, path));
            }
        }
        Some(found)
    }
    fn detect(
        fs: &mut ProjectTree<'_>,
        _: &mut Self::Detection,
        DetectionInput {
            base_dir,
            manifest,
            discovery,
        }: DetectionInput<'_>,
    ) -> Result<Option<DetectedProject>, Refusal> {
        let text = if manifest.ends_with("setup.py") {
            None
        } else {
            fs.read_file(manifest)?
        };
        // A declaration that the scan cannot use must not change what the search below meets.
        let mut probe = fs.fresh()?;
        let setup_cfg = setup_cfg(&mut probe, base_dir);
        let (declared, folders) = archkeel_python_collector::python_source(
            text.as_deref(),
            setup_cfg.as_ref().ok().and_then(Option::as_deref),
        )
        .map_err(Refusal::project)?;
        let mut unused_declaration = None;
        if declared.is_none() {
            let (usable, mut reasons) = usable_folders(&mut probe, base_dir, &folders);
            if folders.is_empty() {
                reasons.extend(setup_cfg.err());
            }
            if !reasons.is_empty() {
                let reasons = reasons.join("; ");
                unused_declaration =
                    Some(format!("package folder declaration not used: {reasons}"));
            }
            if !usable.is_empty() {
                return Ok(Some(DetectedProject {
                    unused_declaration,
                    ..project(manifest, base_dir, discovery, usable)
                }));
            }
        }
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
        let (scan_root, packages) = if !src_pkgs.is_empty() || declared.is_some() {
            (src, src_pkgs)
        } else {
            (dir_or_dot(base_dir), regular_python_packages(fs, base_dir)?)
        };
        if packages.is_empty() {
            if declared.is_some() && discovery {
                return Err(Refusal::project(format!(
                    "no importable packages in declared python-source {scan_root}"
                )));
            }
            return match unused_declaration.filter(|_| discovery) {
                Some(reason) => Err(Refusal::project(reason)),
                None => Ok(None),
            };
        }
        Ok(Some(DetectedProject {
            unused_declaration,
            ..project(manifest, base_dir, discovery, vec![(scan_root, packages)])
        }))
    }

    fn version(_: &Config) -> Version {
        Version::V19
    }

    fn configure(config: &Config) -> Resolver {
        Resolver::Python(PythonSettings {
            code_index: false,
            phase: PythonPhase::Imports,
            import_roots_ambiguous: config.import_roots_ambiguous,
            python: config.python.clone(),
            interpreter: None,
        })
    }

    fn collect(inputs: Self::Prepared, request: Request, explorer: bool) -> Production {
        let (mut reply, state, limits) = archkeel_python_collector::typed_reply_with_navigation(
            &request.python()?,
            explorer,
            &inputs.excluded,
            inputs.manifest.as_deref(),
            inputs.scope,
        )?;
        reply.collection_mut().coverage.source_call_limitations = limits;
        Ok(Observations::new(reply, CollectionState::Complete, state))
    }

    fn check(facts: &Facts, _: Option<Scan<'_>>) -> Result<(), ClaimFailure> {
        archkeel_python_collector::check(facts).map_err(|reason| ClaimFailure::Producer {
            profile: facts.profile,
            reason,
        })
    }

    fn bind(root: &Root, scope: &ReadScope, reply: &Reply) -> Result<(), Refusal> {
        crate::python::bound(root, scope, reply).map_err(|why| refused("collector", why))
    }
}

pub(crate) fn target_version(scan: &Table, profile: Profile) -> Result<Option<String>, Refused> {
    match scan.get("python") {
        None => Ok(None),
        Some(Value::String(value)) if profile == Profile::Python => Ok(Some(value.clone())),
        Some(_) => Err(invalid(
            "scan.python must be a Python target version string",
        )),
    }
}

/// Only Python may describe import roots without a namespace.
pub(crate) fn import_scope(scan: &Table, profile: Profile) -> Result<(String, bool), Refused> {
    let namespace = namespace(scan, profile == Profile::Python)?;
    let ambiguous = flag(
        scan,
        "import_roots_ambiguous",
        "scan.import_roots_ambiguous must be a boolean",
    )?;
    if scan.contains_key("import_roots_ambiguous")
        && (profile != Profile::Python || !namespace.is_empty())
    {
        return Err(invalid(
            "scan.import_roots_ambiguous needs Python import roots",
        ));
    }
    Ok((namespace, ambiguous))
}

/// The project of the packages in each scan root.
fn project(
    manifest: &str,
    base_dir: &str,
    discovery: bool,
    found: Vec<(String, Vec<String>)>,
) -> DetectedProject {
    // Report the concrete Python package directories so container roots (e.g. root `pyproject.toml`
    // packaging `src/archkeel` when `src/archkeel` is a child part) are distinguished cleanly from
    // root-owned packages sitting beside child parts.
    let owned_roots: Vec<String> = found
        .iter()
        .flat_map(|(root, packages)| packages.iter().map(|package| join_rel(root, package)))
        .collect();
    // A dedicated import root can contain independent modules beside the package.
    // Flat projects must not treat every repository directory as part of one package.
    let namespace = match &found[..] {
        [(root, packages)]
            if packages.len() == 1 && (!discovery || *root == dir_or_dot(base_dir)) =>
        {
            packages[0].clone()
        }
        _ => String::new(),
    };
    DetectedProject {
        manifest: manifest.to_owned(),
        scan: DeclaredScan {
            language: DeclaredLanguage::Default(Language::Python),
            roots: if !discovery || namespace.is_empty() {
                found.into_iter().map(|(root, _)| root).collect()
            } else {
                owned_roots.clone()
            },
            namespace,
        },
        owned_roots,
        unused_declaration: None,
    }
}

/// The text of `setup.cfg`, or why the scan cannot read it.
fn setup_cfg(probe: &mut ProjectTree<'_>, base_dir: &str) -> Result<Option<String>, String> {
    let path = join_rel(base_dir, "setup.cfg");
    let bytes = probe.read_file(&path).map_err(|refusal| refusal.reason)?;
    let text = bytes.map(String::from_utf8).transpose();
    text.map_err(|_| format!("{path} is not UTF-8"))
}

/// The declared folders that hold a package, and why the scan cannot use the others. A folder inside
/// another one is already read.
fn usable_folders(
    probe: &mut ProjectTree<'_>,
    base_dir: &str,
    folders: &[String],
) -> (Vec<(String, Vec<String>)>, Vec<String>) {
    let mut usable: Vec<(String, Vec<String>)> = Vec::new();
    let mut reasons = Vec::new();
    for folder in folders {
        let path = archkeel_source::paths::join(base_dir, folder);
        match declared_packages(probe, &dir_or_dot(base_dir), folder, &path) {
            Ok(packages) => usable.push((path, packages)),
            Err(reason) => reasons.push(format!("{folder:?} {reason}")),
        }
    }
    usable.sort();
    usable.dedup();
    let roots: Vec<String> = usable.iter().map(|(root, _)| root.clone()).collect();
    let inner = |path: &str| {
        let mut others = roots.iter().filter(|root| *root != path);
        others.any(|root| archkeel_source::paths::within(root, path))
    };
    usable.retain(|(path, _)| !inner(path));
    (usable, reasons)
}

fn declared_packages(
    probe: &mut ProjectTree<'_>,
    project: &str,
    folder: &str,
    path: &str,
) -> Result<Vec<String>, String> {
    if !archkeel_facts::identity::inside(path) || !archkeel_source::paths::within(project, path) {
        return Err("is not inside the project".to_owned());
    }
    if folder.is_empty() || path == project {
        return Err("is the project folder".to_owned());
    }
    let is_dir = probe.is_dir(path).map_err(|refusal| refusal.reason)?;
    let packages = if is_dir {
        regular_python_packages(probe, path).map_err(|refusal| refusal.reason)?
    } else {
        Vec::new()
    };
    if packages.is_empty() {
        return Err("has no package".to_owned());
    }
    Ok(packages)
}

fn regular_python_packages(fs: &mut ProjectTree<'_>, dir: &str) -> Result<Vec<String>, Refusal> {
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
fn observed(kind: EntryKind, name: &str, path: &str) -> EntryPoint {
    EntryPoint {
        kind,
        basis: EntryBasis::Observed,
        name: name.to_owned(),
        target: Some(path.to_owned()),
        evidence: EntryEvidence {
            path: path.to_owned(),
            key: None,
        },
    }
}

fn script_entry(script: &Script, manifest: &str) -> EntryPoint {
    let (kind, table) = match script.table {
        ScriptTable::Console => (EntryKind::PythonScript, "project.scripts"),
        ScriptTable::Gui => (EntryKind::PythonGuiScript, "project.gui-scripts"),
    };
    let key = format!("{table}.{}", script.name);
    declared(kind, &script.name, Some(&script.target), manifest, key)
}
