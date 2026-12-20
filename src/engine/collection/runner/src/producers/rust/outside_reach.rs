// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The members that reach another member through code that the scan does not read (#2028, #2060, #2105, AD-1097).
//!
//! The scan reads the workspace members only. A member can still run a crate that lies elsewhere, and that crate can
//! run a member. The evidence is Cargo's, not a text search of source:
//!
//! 1. The resolve graph of `cargo metadata`, run from the real workspace root with its `.cargo/config.toml`. A patch (in
//!    the manifest, the config or a workspace above the scan roots), a git source or a path dependency is an edge of the
//!    graph. A chain from a member through a crate that is no member back to a member holds the first member.
//! 2. A local crate outside the members on the way can still read a member through `include!`, `#[path]`, a symlink, a
//!    build script or a procedural macro. A build script or a procedural macro holds always (dep-info lists no
//!    `std::fs` read). For the others the dep-info that `rustc` writes lists each source file that it read: with the
//!    operator's permission to build (AD-1130) the core checks that list; without it the crate is not proven and holds.
//! 3. When Cargo cannot resolve the workspace, only the direct facts of `cargo metadata --no-deps` are left, and each
//!    path, patched or git dependency outside the members holds.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::rustc_facts_command::check_json;

/// The canonical directory of each member (a key of `dirs`) and the package name of each member.
struct Cx<'a> {
    production: bool,
    dirs: &'a BTreeMap<String, BTreeSet<String>>,
    names: &'a BTreeSet<String>,
    build: bool,
}

/// The canonical directory of each member whose edges pass through code that the scan does not read.
pub(crate) fn dependents(
    meta: &Value,
    ids: &BTreeSet<&str>,
    dirs: &BTreeMap<String, BTreeSet<String>>,
    names: &BTreeSet<String>,
    resolved: Option<(&Path, Value)>,
    build: bool,
    production: bool,
) -> BTreeSet<String> {
    let cx = Cx {
        dirs,
        names,
        build,
        production,
    };
    match resolved {
        Some((root, full)) if consistent_members(meta, &full, ids) => by_graph(&full, root, &cx),
        Some(_) => dirs.keys().cloned().collect(),
        None => by_direct_facts(meta, ids, &cx),
    }
}

/// Both Cargo queries must identify the same workspace members and their manifests.
fn consistent_members(meta: &Value, full: &Value, ids: &BTreeSet<&str>) -> bool {
    let Some(members) = full.get("workspace_members").and_then(Value::as_array) else {
        return false;
    };
    let actual: BTreeSet<_> = members.iter().filter_map(Value::as_str).collect();
    if actual != *ids || members.len() != ids.len() {
        return false;
    }
    ids.iter().all(|id| {
        let pkg = |v| {
            let mut m = array(v, "packages").filter(|p| text(p, "id") == Some(id));
            m.next().filter(|_| m.next().is_none())
        };
        let Some((b, a)) = pkg(meta).zip(pkg(full)) else {
            return false;
        };
        ["name", "manifest_path"]
            .iter()
            .all(|k| text(b, k).is_some_and(|v| !v.is_empty() && text(a, k) == Some(v)))
    })
}

fn real_dir(path: &str) -> Option<String> {
    std::fs::canonicalize(path)
        .ok()
        .map(|c| c.to_string_lossy().replace('\\', "/"))
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn array<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// One package of the resolve graph.
struct Pkg {
    name: Option<String>,
    dir: Option<String>,
    /// A path or git package: its source is no registry. It needs proof that it reads no member.
    local: bool,
    /// A procedural macro or a build script, or a feature: the dep-info of the default build does not show what it runs
    /// (`std::fs` in a macro, code under `cfg(feature)`).
    runs_code: bool,
    /// A git package that has the name of a member: it can be a copy of the member.
    git_copy: bool,
    /// The dependencies as declared: each name, and whether it names a path.
    declared: Vec<(String, bool)>,
}

fn inside(file: &str, dir: &str) -> bool {
    file == dir || file.starts_with(&format!("{dir}/"))
}

/// Whether `source` is a remote HTTPS Git dependency pinned to an exact 40-hex commit SHA.
fn is_remote_pinned_git(source: &str) -> bool {
    source
        .strip_prefix("git+https://")
        .and_then(|s| s.rsplit_once('#'))
        .is_some_and(|(u, r)| {
            !u.is_empty()
                && r.len() == 40
                && r.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
}

fn packages(full: &Value, root_dir: Option<&str>, cx: &Cx) -> BTreeMap<String, Pkg> {
    let mut found = BTreeMap::new();
    for package in array(full, "packages") {
        let Some(id) = text(package, "id") else {
            continue;
        };
        let dir =
            text(package, "manifest_path").and_then(|m| real_dir(Path::new(m).parent()?.to_str()?));
        let features = package.get("features").and_then(Value::as_object);
        let runs_code = features.is_some_and(|f| !f.is_empty())
            || array(package, "targets")
                .flat_map(|t| array(t, "kind"))
                .filter_map(Value::as_str)
                .any(|k| k == "proc-macro" || k == "custom-build");
        let declared = array(package, "dependencies")
            .filter(|d| !cx.production || text(d, "kind") != Some("dev"))
            .filter_map(|d| {
                Some((
                    text(d, "name")?.to_owned(),
                    text(d, "path").is_some_and(|p| !p.is_empty()),
                ))
            })
            .collect();
        let (source, name) = (text(package, "source"), text(package, "name"));
        let named = name.is_some_and(|n| cx.names.contains(n));
        let git_copy = named && source.is_some_and(|s| s.starts_with("git+"));
        // AD-4408 / AD-1097: remote HTTPS Git pins outside the workspace act like registry deps,
        // while `walk()` still inspects their dependency graph for downstream local/member edges.
        let remote_pinned_git = !named
            && name.is_some_and(|n| !n.is_empty())
            && source.is_some_and(is_remote_pinned_git)
            && root_dir.zip(dir.as_deref()).is_some_and(|(r, d)| {
                !inside(d, r)
                    && !inside(r, d)
                    && !cx.dirs.keys().any(|m| inside(d, m) || inside(m, d))
            });
        let local = source.is_none_or(|s| s.starts_with("git+") && !remote_pinned_git);
        found.insert(
            id.to_owned(),
            Pkg {
                name: name.map(str::to_owned),
                dir,
                local,
                runs_code,
                git_copy,
                declared,
            },
        );
    }
    found
}

fn production_edge(dep: &Value) -> bool {
    !dep.get("dep_kinds")
        .and_then(Value::as_array)
        .is_some_and(|kinds| {
            !kinds.is_empty() && kinds.iter().all(|kind| text(kind, "kind") == Some("dev"))
        })
}

fn edges(full: &Value, production: bool) -> BTreeMap<&str, Vec<&str>> {
    full.pointer("/resolve/nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|node| {
            let deps = array(node, "deps")
                .filter(|d| !production || production_edge(d))
                .filter_map(|d| text(d, "pkg"))
                .collect();
            (text(node, "id").unwrap_or_default(), deps)
        })
        .collect()
}

/// Every reachable Cargo node and dependency must have an unambiguous resolved identity.
fn reachable_complete<'a>(
    member: &'a str,
    full: &'a Value,
    pkgs: &BTreeMap<String, Pkg>,
    production: bool,
) -> Option<()> {
    let nodes = full.pointer("/resolve/nodes")?.as_array()?;
    let (mut seen, mut pending) = (BTreeSet::new(), vec![member]);
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        let mut matching = nodes.iter().filter(|node| text(node, "id") == Some(id));
        let node = matching.next().filter(|_| matching.next().is_none())?;
        let deps = node.get("deps")?.as_array()?;
        for dep in deps.iter().filter(|d| !production || production_edge(d)) {
            let dep_id = text(dep, "pkg")?;
            pkgs.get(dep_id)?
                .name
                .as_deref()
                .filter(|n| !n.is_empty())?;
            pending.push(dep_id);
        }
    }
    Some(())
}

/// The graph analysis (point 1 and 2 above).
fn by_graph(full: &Value, root: &Path, cx: &Cx) -> BTreeSet<String> {
    let root_dir = root.to_str().and_then(real_dir);
    let pkgs = packages(full, root_dir.as_deref(), cx);
    let graph = edges(full, cx.production);
    // A workspace member that no scan root holds is code outside the scan: it is no member here.
    let scanned = |id: &&str| {
        pkgs.get(*id)
            .and_then(|p| p.dir.as_ref())
            .is_some_and(|d| cx.dirs.contains_key(d))
    };
    let members: BTreeSet<&str> = array(full, "workspace_members")
        .filter_map(Value::as_str)
        .filter(scanned)
        .collect();
    let mut held = BTreeSet::new();
    let mut outside: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for &member in &members {
        let Some(dir) = pkgs.get(member).and_then(|p| p.dir.clone()) else {
            continue;
        };
        let (route, local) = walk(member, &members, &graph, &pkgs);
        let complete = reachable_complete(member, full, &pkgs, cx.production).is_some();
        // The resolved identity must prove that every matching dependency is a scanned member.
        let deps = graph.get(member);
        let patched = pkgs[member].declared.iter().any(|(name, path)| {
            if *path || !cx.names.contains(name) {
                return false;
            }
            if !complete
                || pkgs[member]
                    .declared
                    .iter()
                    .filter(|(o, _)| o == name)
                    .count()
                    != 1
            {
                return true;
            }
            let Some(deps) = deps else {
                return true;
            };
            if deps.iter().any(|id| !pkgs.contains_key(*id)) {
                return true;
            }
            let mut matches = deps
                .iter()
                .filter(|id| pkgs.get(**id).and_then(|p| p.name.as_deref()) == Some(name.as_str()));
            matches.next().is_none_or(|first| {
                !members.contains(*first) || matches.any(|id| !members.contains(*id))
            })
        });
        if !complete || route || patched {
            held.insert(dir);
        }
        outside.insert(member, local);
    }
    let local: BTreeSet<&str> = outside.values().flatten().copied().collect();
    let proven = proven_harmless(&local, &pkgs, root, cx);
    for (&member, needs) in &outside {
        let unproven = needs.iter().any(|id| !proven.contains(id));
        if let (true, Some(dir)) = (unproven, pkgs.get(member).and_then(|p| p.dir.clone())) {
            held.insert(dir);
        }
    }
    held
}

/// Walk the graph from `member` through the packages that are no member. `route`: a member is reached through one.
/// The second value holds the local packages outside the members that the walk passes.
fn walk<'a>(
    member: &'a str,
    members: &BTreeSet<&str>,
    graph: &BTreeMap<&'a str, Vec<&'a str>>,
    pkgs: &'a BTreeMap<String, Pkg>,
) -> (bool, BTreeSet<&'a str>) {
    let (mut route, mut local) = (false, BTreeSet::new());
    let mut seen = BTreeSet::from([member]);
    let mut stack: Vec<_> = graph
        .get(member)
        .into_iter()
        .flatten()
        .map(|d| (*d, false))
        .collect();
    while let Some((id, through)) = stack.pop() {
        if members.contains(id) {
            route |= through;
            continue;
        }
        if !seen.insert(id) {
            continue;
        }
        if pkgs.get(id).is_some_and(|p| p.local) {
            local.insert(id);
        }
        // A git package with the name of a member can be a copy of it: the scan reads the member, not the copy.
        route |= pkgs.get(id).is_some_and(|p| p.git_copy);
        stack.extend(graph.get(id).into_iter().flatten().map(|d| (*d, true)));
    }
    (route, local)
}

/// The local packages outside the members that are proven to read no member: no build script, no procedural macro, and
/// with the permission to build, a dep-info that lists only files of the package itself.
fn proven_harmless<'a>(
    local: &BTreeSet<&'a str>,
    pkgs: &BTreeMap<String, Pkg>,
    root: &Path,
    cx: &Cx,
) -> BTreeSet<&'a str> {
    let plain: Vec<&str> = local
        .iter()
        .copied()
        .filter(|id| pkgs.get(*id).is_some_and(|p| !p.runs_code))
        .collect();
    if !cx.build || plain.is_empty() {
        return BTreeSet::new();
    }
    let target = std::env::temp_dir().join(format!("archkeel-outside-{}", std::process::id()));
    let specs: Vec<String> = plain.iter().map(|id| (*id).to_owned()).collect();
    // `cfg(debug_assertions)` can hide an include: both profiles must show only the files of the package. Other `cfg`
    // axes (a target, a custom flag) are not checked: they stay an open limit of the proof (AD-1097).
    let outputs: Vec<Option<String>> = [false, true]
        .iter()
        .map(|release| check_json(root, &specs, &target.join(release.to_string()), *release))
        .collect();
    let proven = plain
        .iter()
        .copied()
        .filter(|id| {
            outputs.iter().all(|out| {
                out.as_ref()
                    .is_some_and(|o| reads_only_itself(id, o, pkgs, root, cx))
            })
        })
        .collect();
    let _ = std::fs::remove_dir_all(&target);
    proven
}

/// Whether the dep-info of the package in the `cargo check` output lists only files of the package.
fn reads_only_itself(
    id: &str,
    output: &str,
    pkgs: &BTreeMap<String, Pkg>,
    root: &Path,
    cx: &Cx,
) -> bool {
    let Some(own) = pkgs.get(id).and_then(|p| p.dir.as_deref()) else {
        return false;
    };
    let mut seen = false;
    for line in output
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        if text(&line, "reason") != Some("compiler-artifact")
            || text(&line, "package_id") != Some(id)
        {
            continue;
        }
        for file in dep_info(&line, root) {
            seen = true;
            let owned = real_dir(file.to_str().unwrap_or_default())
                .is_some_and(|f| inside(&f, own) && !cx.dirs.keys().any(|m| inside(&f, m)));
            if !owned || has_cfg(&file) {
                return false;
            }
        }
    }
    seen
}

/// Whether a source file has the token `cfg` (an attribute, `cfg!`, `cfg_attr`), or cannot be read. The dep-info shows
/// the one configuration that was built, so a crate with configuration-dependent code is not proven by it: a hit only
/// holds, it never passes.
fn has_cfg(file: &Path) -> bool {
    std::fs::metadata(file).is_ok_and(|m| m.len() > (4 << 20))
        || std::fs::read_to_string(file)
            .ok()
            .is_none_or(|t| t.contains("cfg"))
}

/// The files that the dep-info of one compiler artifact lists, as paths from the workspace root.
fn dep_info(artifact: &Value, root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for name in array(artifact, "filenames").filter_map(Value::as_str) {
        let Some(stem) = Path::new(name).file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let info = Path::new(name)
            .with_file_name(format!("{}.d", stem.strip_prefix("lib").unwrap_or(stem)));
        let Ok(body) = std::fs::read_to_string(info) else {
            return vec![PathBuf::from("\0unreadable")];
        };
        files.extend(listed_files(&body).map(|f| root.join(f)));
    }
    files
}

/// The files that a rustc dep-info lists: the prerequisites of each rule (the text after the colon), whatever their
/// name. The outputs on the left of the colon are no inputs.
fn listed_files(body: &str) -> impl Iterator<Item = String> + '_ {
    body.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(':').map(|(_, right)| right))
        .flat_map(|r| {
            r.replace("\\ ", "\u{1}")
                .split_whitespace()
                .map(|t| t.replace('\u{1}', " "))
                .collect::<Vec<_>>()
        })
}

/// The direct facts of `cargo metadata --no-deps` (point 3): each dependency that leads outside the members holds the
/// member that declares it. A patch cannot be ruled out without the resolve graph, so a registry or git dependency
/// whose name occurs in a manifest or config that has a patch holds as well.
fn by_direct_facts(meta: &Value, ids: &BTreeSet<&str>, cx: &Cx) -> BTreeSet<String> {
    let patched = patch_text(meta);
    let mut found = BTreeSet::new();
    for package in
        array(meta, "packages").filter(|p| ids.contains(text(p, "id").unwrap_or_default()))
    {
        let dir =
            text(package, "manifest_path").and_then(|m| real_dir(Path::new(m).parent()?.to_str()?));
        let outside = |d: &Value| {
            (!cx.production || text(d, "kind") != Some("dev"))
                && leads_outside(d, patched.as_deref(), cx)
        };
        if let Some(dir) =
            dir.filter(|d| cx.dirs.contains_key(d) && array(package, "dependencies").any(outside))
        {
            found.insert(dir);
        }
    }
    found
}

fn leads_outside(dependency: &Value, patched: Option<&str>, cx: &Cx) -> bool {
    let name = text(dependency, "name");
    if let Some(path) = text(dependency, "path") {
        return real_dir(path).is_none_or(|dir| !cx.dirs.contains_key(&dir));
    }
    // A backslash can write a name in an escape, so the text cannot rule a patch out; a git dep stays opaque.
    let named = |t: &str| t.contains('\\') || name.is_some_and(|n| t.contains(n));
    text(dependency, "source").is_some_and(|s| s.starts_with("git+") || patched.is_some_and(named))
}

/// The text of the manifests and configs that can hold a `[patch]` or `[replace]`: the workspace manifest and each
/// `.cargo/config(.toml)` from the workspace root upwards. `None` when none of them can.
fn patch_text(meta: &Value) -> Option<String> {
    let root = Path::new(text(meta, "workspace_root")?);
    let configs = root
        .ancestors()
        .flat_map(|d| [d.join(".cargo/config.toml"), d.join(".cargo/config")]);
    let all: String = std::iter::once(root.join("Cargo.toml"))
        .chain(configs)
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .collect();
    ["patch", "replace", "\\"]
        .iter()
        .any(|k| all.contains(k))
        .then_some(all)
}

#[cfg(test)]
#[path = "../../../tests/unit/outside_reach_tests.rs"]
mod tests;
