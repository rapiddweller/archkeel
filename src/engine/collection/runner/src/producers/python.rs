// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Python reports navigation coverage and binds ordered source bytes.
use super::declared::DeclaredLanguage;
use super::interface::{CodeIndex, DetectedProject, DetectionInput, ProjectFiles};
use super::interface::{Files, Producer, Scan, ScannedFile};
use super::project_files::{dir_or_dot, join_rel, IGNORED_DIRS};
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
use toml::{Table, Value};

pub(crate) struct Python;

impl Producer for Python {
    const EVIDENCE: &'static [super::interface::Evidence] = &[
        super::interface::Evidence::Inventory,
        super::interface::Evidence::ModuleLayout,
        super::interface::Evidence::ModuleImports,
        super::interface::Evidence::DependencyGraph,
        super::interface::Evidence::Signatures,
        super::interface::Evidence::Windows,
        super::interface::Evidence::ImportSymbols,
        super::interface::Evidence::Constructs,
        super::interface::Evidence::PublicUses,
        super::interface::Evidence::SymbolPorts,
        super::interface::Evidence::SymbolUml,
    ];
    type Prepared = Files;
    const MANIFESTS: &'static [&'static str] = &["pyproject.toml", "setup.py"];
    const PRIORITY: u8 = 3;
    const ROUTES: bool = true;
    const BUILD: super::interface::Build =
        super::interface::Build::linked(archkeel_python_collector::TEST_FEATURES);
    const TESTS: bool = true;

    fn entry_points(
        root: &Root,
        manifest: Option<&str>,
        files: &[ScannedFile<'_>],
        _: Option<&Resolver>,
    ) -> Option<EntryPoints> {
        let mut found = EntryPoints::default();
        let manifest = manifest.unwrap_or("pyproject.toml");
        match root.path().to_str() {
            Some(text) => match archkeel_python_collector::scripts(text, manifest) {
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
        fs: &Root,
        _: &mut super::interface::Detection,
        DetectionInput {
            base_dir,
            manifest,
            discovery,
        }: DetectionInput<'_>,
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
        let namespace = if packages.len() == 1 && (!discovery || scan_root == dir_or_dot(base_dir))
        {
            packages[0].clone()
        } else {
            String::new()
        };
        Ok(Some(DetectedProject {
            manifest: manifest.to_owned(),
            scan: DeclaredScan {
                language: DeclaredLanguage::Default(Language::Python),
                roots: if !discovery || namespace.is_empty() {
                    vec![scan_root]
                } else {
                    owned_roots.clone()
                },
                namespace,
            },
            owned_roots,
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
        let (reply, navigation) = archkeel_python_collector::typed_reply_with_navigation(
            &request.python()?,
            explorer,
            &inputs.excluded,
            inputs.manifest.as_deref(),
        )?;
        Ok(Observations::new(
            reply,
            CollectionState::Complete,
            navigation,
        ))
    }

    fn check(facts: &Facts, _: Option<Scan<'_>>) -> Result<(), ClaimFailure> {
        archkeel_python_collector::check(facts).map_err(|reason| ClaimFailure::Producer {
            profile: facts.profile,
            reason,
        })
    }

    fn bind(root: &Root, reply: &Reply) -> Result<(), Refusal> {
        crate::python::bound(root, reply).map_err(|why| refused("collector", why))
    }

    fn is_test(file: &str) -> bool {
        archkeel_python_collector::is_test_source(file)
    }

    fn code_index(resolver: &mut Resolver, _: Vec<String>, _: CodeIndex) {
        if let Resolver::Python(settings) = resolver {
            settings.code_index = true;
        }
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
