// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Build the rust-analyzer crate graph from the manifests that the collector read, without Cargo.

use std::collections::BTreeMap;

use archkeel_source::SourceTree;
use ra_ap_cfg::CfgOptions;
use ra_ap_hir::ChangeWithProcMacros;
use ra_ap_ide::{AnalysisHost, Edition};
use ra_ap_ide_db::base_db::{
    CrateDisplayName, CrateGraphBuilder, CrateName, CrateOrigin, CrateWorkspaceData,
    DependencyBuilder, Env, FileSet, LangCrateOrigin, SourceRoot, TargetKind, VfsPath,
};
use ra_ap_ide_db::FileId;
use ra_ap_intern::Symbol;
use ra_ap_paths::AbsPathBuf;
use serde::{Deserialize, Serialize};

use crate::tree::Module;
use crate::workspace::{Crate, Workspace};

/// The standard library crates that the graph stitches from `rust-src`, each with its
/// dependencies. Cargo is not asked: a missing crate leaves its calls unresolved.
const SYSROOT: [(&str, LangCrateOrigin, &[&str]); 3] = [
    ("core", LangCrateOrigin::Core, &[]),
    ("alloc", LangCrateOrigin::Alloc, &["core"]),
    ("std", LangCrateOrigin::Std, &["core", "alloc"]),
];

/// The input of the analyzer: the scanned files and the crate list of the walk. It is plain data,
/// so the collector can hand it to the worker process that runs rust-analyzer.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Plan {
    root: String,
    library: Option<String>,
    files: Vec<(String, String)>,
    crates: Vec<PlanCrate>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct PlanCrate {
    ident: String,
    package: String,
    /// The crate name under which the other targets of the package see its library.
    own: String,
    edition: archkeel_facts::cargo::CargoEdition,
    features: Vec<String>,
    proc_macro: bool,
    roots: Vec<PlanRoot>,
    /// Each dependency on a scanned member: the crate name in this crate and the index of the
    /// member that `Workspace::dependency` selected, in `Plan::crates`.
    dependencies: Vec<(String, usize)>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct PlanRoot {
    rel: String,
    test: bool,
    library: bool,
}

/// The loaded analysis and the text of each scanned file, by its `FileId`.
pub(super) struct Loaded {
    pub(super) host: AnalysisHost,
    pub(super) local: Vec<(String, FileId)>,
    pub(super) library: bool,
}

struct Files {
    change: ChangeWithProcMacros,
    next: u32,
}

impl Files {
    fn add(&mut self, set: &mut FileSet, path: String, text: String) -> FileId {
        let id = FileId::from_raw(self.next);
        self.next += 1;
        set.insert(id, VfsPath::new_virtual_path(path));
        self.change.change_file(id, Some(text));
        id
    }
}

/// The plan of the module files of the walk, literal `include!` files, and workspace crates.
pub(super) fn plan(
    workspace: &Workspace,
    modules: &[Module],
    mut scanned: BTreeMap<String, Result<String, String>>,
    source: &mut SourceTree,
    (root, library): (&str, Option<&str>),
    limitations: &mut Vec<String>,
) -> Result<Plan, String> {
    use archkeel_source::paths::{dirname, join};
    let mut includes = std::collections::BTreeSet::new();
    for module in modules {
        for path in &module.scan.includes {
            let rel = path
                .as_ref()
                .and_then(|path| crate::paths::normalize(&join(dirname(&module.rel), path)))
                .ok_or_else(|| format!("Cannot locate include! in {}", module.rel))?;
            includes.insert(rel);
        }
    }
    for rel in includes {
        match scanned.get(&rel) {
            Some(Ok(_)) => {}
            Some(Err(reason)) => return Err(reason.clone()),
            None => {
                let text = crate::source::read_text(source, &rel)?;
                scanned.insert(rel, Ok(text));
            }
        }
    }
    let mut files = Vec::with_capacity(scanned.len());
    for (rel, result) in scanned {
        match result {
            Ok(text) => files.push((rel, text)),
            Err(reason) => limitations.push(reason),
        }
    }
    let crates = workspace
        .crates
        .iter()
        .map(|krate| plan_crate(krate, workspace, limitations))
        .collect();
    Ok(Plan {
        root: root.to_owned(),
        library: library.map(str::to_owned),
        files,
        crates,
    })
}

fn plan_crate(krate: &Crate, workspace: &Workspace, limitations: &mut Vec<String>) -> PlanCrate {
    let manifest = &krate.manifest;
    PlanCrate {
        ident: krate.ident.clone(),
        package: manifest.package.clone(),
        own: crate::workspace::ident(manifest.lib_name.as_deref().unwrap_or(&manifest.package)),
        edition: manifest.edition.clone(),
        features: manifest.features.iter().cloned().collect(),
        proc_macro: manifest.proc_macro,
        roots: krate
            .roots
            .iter()
            .map(|root| PlanRoot {
                rel: root.rel.clone(),
                test: root.test,
                library: krate.primary.as_ref() == Some(root) && krate.library,
            })
            .collect(),
        dependencies: manifest
            .dependencies
            .keys()
            .filter_map(|written| match workspace.dependency(krate, written) {
                Ok(member) => member.map(|index| (written.clone(), index)),
                Err(reason) => {
                    limitations.push(reason);
                    None
                }
            })
            .collect(),
    }
}

/// Load the files of the plan and, when given, `core`, `alloc` and `std` from its library.
pub(super) fn load(plan: &Plan) -> Result<Loaded, String> {
    let root = AbsPathBuf::try_from(plan.root.as_str())
        .map_err(|_| "rust-analyzer needs an absolute scan root".to_owned())?;
    let mut files = Files {
        change: ChangeWithProcMacros::default(),
        next: 0,
    };
    let mut set = FileSet::default();
    let mut local = Vec::new();
    let mut ids = BTreeMap::new();
    for (rel, text) in &plan.files {
        let id = files.add(&mut set, format!("/{rel}"), text.clone());
        ids.insert(rel.as_str(), id);
        local.push((rel.clone(), id));
    }
    let mut roots = vec![SourceRoot::new_local(set)];
    let mut graph = CrateGraphBuilder::default();
    let ws = triomphe::Arc::new(CrateWorkspaceData {
        target: Err("no target layout without a build".into()),
        toolchain: None,
    });
    let cwd = triomphe::Arc::new(root);
    let cfg = host_cfg();
    let sysroot = plan
        .library
        .as_deref()
        .map(|path| stitch(&mut files, &mut roots, &mut graph, (path, &cfg, &cwd, &ws)))
        .unwrap_or_default();
    let library = !sysroot.is_empty();
    let mut crates = BTreeMap::new();
    for (index, krate) in plan.crates.iter().enumerate() {
        for root_file in &krate.roots {
            let Some(&file) = ids.get(root_file.rel.as_str()) else {
                continue;
            };
            let id = graph.add_crate_root(
                file,
                edition(krate)?,
                Some(CrateDisplayName::from_canonical_name(&krate.ident)),
                None,
                crate_cfg(&cfg, krate),
                None,
                Env::default(),
                CrateOrigin::Local {
                    repo: None,
                    name: Some(Symbol::intern(&krate.package)),
                },
                Vec::new(),
                if root_file.library {
                    TargetKind::Lib {
                        is_proc_macro: krate.proc_macro,
                    }
                } else if root_file.test {
                    TargetKind::Test
                } else {
                    TargetKind::Bin
                },
                cwd.clone(),
                ws.clone(),
            );
            for (name, dep) in &sysroot {
                let prelude = matches!(name.as_str(), "core" | "std");
                let link = DependencyBuilder::with_prelude(crate_name(name), *dep, prelude, true);
                let _ = graph.add_dep(id, link);
            }
            crates.insert((index, root_file.rel.clone()), (id, root_file.library));
        }
    }
    link_workspace(&plan.crates, &crates, &mut graph);
    let Files { mut change, .. } = files;
    change.set_roots(roots);
    change.set_crate_graph(graph);
    let mut host = AnalysisHost::default();
    host.apply_change(change);
    Ok(Loaded {
        host,
        local,
        library,
    })
}

type Crates = BTreeMap<(usize, String), (ra_ap_ide_db::base_db::CrateBuilderId, bool)>;

/// Each target sees the library of its package and the libraries of its workspace dependencies,
/// by the index of the selected member: two crates with one name stay two crates.
fn link_workspace(plan: &[PlanCrate], crates: &Crates, graph: &mut CrateGraphBuilder) {
    let libraries: BTreeMap<usize, _> = crates
        .iter()
        .filter(|(_, (_, library))| *library)
        .map(|((index, _), (id, _))| (*index, *id))
        .collect();
    for ((index, _), (id, library)) in crates {
        let krate = &plan[*index];
        if !library {
            if let Some(own) = libraries.get(index) {
                let _ = graph.add_dep(*id, DependencyBuilder::new(crate_name(&krate.own), *own));
            }
        }
        for (name, member) in &krate.dependencies {
            if let Some(target) = libraries.get(member).filter(|t| *t != id) {
                // A cycle is a manifest error: the analyzer loads the crates without the edge.
                let _ = graph.add_dep(*id, DependencyBuilder::new(crate_name(name), *target));
            }
        }
    }
}

/// Add each `.rs` file of one standard-library crate and return its root, `None` without it.
fn sysroot_files(
    tree: &mut SourceTree,
    files: &mut Files,
    set: &mut FileSet,
    name: &str,
) -> Option<FileId> {
    let lib = format!("{name}/src/lib.rs");
    let mut root_file = None;
    let mut pending = vec![format!("{name}/src")];
    while let Some(dir) = pending.pop() {
        let (names, dirs) = tree.entries(&dir);
        pending.extend(dirs.into_iter().map(|child| format!("{dir}/{child}")));
        for rel in names
            .into_iter()
            .filter(|file| file.ends_with(".rs"))
            .map(|file| format!("{dir}/{file}"))
        {
            let Some(text) = tree.read(&rel).and_then(|raw| String::from_utf8(raw).ok()) else {
                continue;
            };
            let id = files.add(set, format!("/@sysroot/{rel}"), text);
            if rel == lib {
                root_file = Some(id);
            }
        }
    }
    root_file
}

fn stitch(
    files: &mut Files,
    roots: &mut Vec<SourceRoot>,
    graph: &mut CrateGraphBuilder,
    (library, cfg, cwd, ws): (
        &str,
        &CfgOptions,
        &triomphe::Arc<AbsPathBuf>,
        &triomphe::Arc<CrateWorkspaceData>,
    ),
) -> Vec<(String, ra_ap_ide_db::base_db::CrateBuilderId)> {
    let mut tree = SourceTree::new(library);
    let mut set = FileSet::default();
    let mut stitched: Vec<(String, ra_ap_ide_db::base_db::CrateBuilderId)> = Vec::new();
    for (name, origin, deps) in SYSROOT {
        let Some(file) = sysroot_files(&mut tree, files, &mut set, name) else {
            // The files queued so far need a source root, or the analysis host panics.
            roots.push(SourceRoot::new_library(set));
            return Vec::new();
        };
        let id = graph.add_crate_root(
            file,
            Edition::Edition2024,
            Some(CrateDisplayName::from_canonical_name(name)),
            None,
            cfg.clone(),
            None,
            Env::default(),
            CrateOrigin::Lang(origin),
            Vec::new(),
            TargetKind::Lib {
                is_proc_macro: false,
            },
            cwd.clone(),
            ws.clone(),
        );
        for dep in deps {
            if let Some((_, target)) = stitched.iter().find(|(known, _)| known == dep) {
                let link = DependencyBuilder::with_prelude(crate_name(dep), *target, true, true);
                let _ = graph.add_dep(id, link);
            }
        }
        stitched.push((name.to_owned(), id));
    }
    roots.push(SourceRoot::new_library(set));
    stitched
}

fn crate_name(name: &str) -> CrateName {
    CrateName::normalize_dashes(name)
}

fn edition(krate: &PlanCrate) -> Result<Edition, String> {
    use archkeel_facts::cargo::CargoEdition as Rust;
    match &krate.edition {
        Rust::Rust2015 => Ok(Edition::Edition2015),
        Rust::Rust2018 => Ok(Edition::Edition2018),
        Rust::Rust2021 => Ok(Edition::Edition2021),
        Rust::Rust2024 => Ok(Edition::Edition2024),
        Rust::Unknown(_) => Err(format!("Unknown Rust edition for {}", krate.package)),
    }
}

/// Navigation reads all declared features and test code, as an editor does. Only the host
/// target is active: code for another platform stays unresolved.
fn crate_cfg(host: &CfgOptions, krate: &PlanCrate) -> CfgOptions {
    let mut cfg = host.clone();
    cfg.insert_atom(Symbol::intern("test"));
    for feature in &krate.features {
        cfg.insert_key_value(Symbol::intern("feature"), Symbol::intern(feature));
    }
    cfg
}

fn host_cfg() -> CfgOptions {
    let mut cfg = CfgOptions::default();
    let family = if cfg!(windows) { "windows" } else { "unix" };
    cfg.insert_atom(Symbol::intern(family));
    cfg.insert_atom(Symbol::intern("debug_assertions"));
    // Missing target capabilities activate fallback definitions in the project.
    for width in [
        #[cfg(target_has_atomic = "8")]
        "8",
        #[cfg(target_has_atomic = "16")]
        "16",
        #[cfg(target_has_atomic = "32")]
        "32",
        #[cfg(target_has_atomic = "64")]
        "64",
        #[cfg(target_has_atomic = "128")]
        "128",
        #[cfg(target_has_atomic = "ptr")]
        "ptr",
    ] {
        cfg.insert_key_value(Symbol::intern("target_has_atomic"), Symbol::intern(width));
    }
    for (key, value) in [
        ("target_family", family),
        ("target_os", std::env::consts::OS),
        ("target_arch", std::env::consts::ARCH),
        (
            "target_pointer_width",
            if cfg!(target_pointer_width = "64") {
                "64"
            } else {
                "32"
            },
        ),
        (
            "target_endian",
            if cfg!(target_endian = "little") {
                "little"
            } else {
                "big"
            },
        ),
        ("panic", "unwind"),
    ] {
        cfg.insert_key_value(Symbol::intern(key), Symbol::intern(value));
    }
    cfg
}
