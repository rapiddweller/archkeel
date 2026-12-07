// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The parts of a system and the place of each rule (AD-3405, D1 and D2).
//!
//! A part is a component of the contract tree whose directory holds an `archkeel.toml`: the tree says which
//! directory is the component, and that directory holds the measurement configuration. A part judges the rules
//! of its own namespace. A rule with no namespace of its own, or one that crosses a part boundary, is judged
//! once on the joined frame. A rule that no part and no joined frame can take is refused by name.

use archkeel_contract::policy::{ContractTree, ReadFailure, TreeReader};
use archkeel_contract::{head_of, Contract, Rule, Selector};

/// One part: the id of its component, its directory and the namespace of its scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Part {
    pub(crate) id: String,
    pub(crate) dir: String,
    pub(crate) namespace: String,
}

/// Where a rule is judged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    /// By the part with this index: every subject lies in its namespace or directory.
    Part(usize),
    /// On the joined frame: no subject of its own, or subjects in more than one part.
    Joined,
    /// By nobody: the reason names the subject that no part owns.
    Refused(String),
}

/// True when `name` is `namespace` or lies below it, at a dot. An empty namespace is valid (a Python package that
/// the scan names without a prefix) and holds every module.
fn in_namespace(name: &str, namespace: &str) -> bool {
    namespace.is_empty()
        || name
            .strip_prefix(namespace)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// Every part that a module selector reaches: the part that owns the selector (the longest namespace that holds
/// it) and every part whose namespace lies below the selector (a selector holds its descendants).
fn parts_of_name(name: &str, parts: &[Part]) -> Vec<usize> {
    let owner = (0..parts.len())
        .filter(|at| in_namespace(name, &parts[*at].namespace))
        .max_by_key(|at| parts[*at].namespace.len());
    let below = (0..parts.len()).filter(|at| {
        let namespace = &parts[*at].namespace;
        !namespace.is_empty() && in_namespace(namespace, name)
    });
    let mut reached: Vec<usize> = owner.into_iter().chain(below).collect();
    reached.sort_unstable();
    reached.dedup();
    reached
}

/// True when `segment` (a glob segment: `*`, `?` and `[`) matches the whole `text`.
fn segment_matches(segment: &str, text: &str) -> bool {
    match segment.split_once('*') {
        None if segment.contains(['?', '[']) => segment.len() == text.len(),
        None => segment == text,
        Some((head, tail)) => {
            text.len() >= head.len() + tail.trim_start_matches('*').len()
                && text.starts_with(head)
                && (tail.is_empty()
                    || tail.starts_with('*')
                    || text.ends_with(tail.trim_start_matches('*')))
        }
    }
}

/// Whether `glob` can match a file below the directory `dir`: the segments of the glob are walked against the
/// segments of the directory. `**` can reach anything below; a glob that ends at or above the directory cannot.
fn glob_reaches(glob: &str, dir: &str) -> bool {
    let (glob, dir): (Vec<&str>, Vec<&str>) = (
        glob.split('/').filter(|part| !part.is_empty()).collect(),
        dir.split('/').filter(|part| !part.is_empty()).collect(),
    );
    for (at, wanted) in dir.iter().enumerate() {
        match glob.get(at) {
            None => return false,
            Some(&"**") => return true,
            Some(segment) if segment_matches(segment, wanted) => {}
            Some(_) => return false,
        }
    }
    glob.len() > dir.len()
}

/// The literal directory of a glob: the segments before the first wildcard segment.
fn literal_dir(glob: &str) -> String {
    glob.split('/')
        .take_while(|part| !part.contains(['*', '?', '[']))
        .collect::<Vec<_>>()
        .join("/")
}

/// All the parts that a path glob can match files in. A part whose own nested part holds the whole glob does
/// not count: those files belong to the nested part. The parts are matched against their directories, never
/// by the literal prefix alone: `native/**/*.rs` also reaches the nested part under `native`.
fn parts_of_glob(glob: &str, parts: &[Part]) -> Vec<usize> {
    let literal = literal_dir(glob);
    let confined = |dir: &str| {
        literal == dir
            || literal
                .strip_prefix(dir)
                .is_some_and(|rest| rest.starts_with('/'))
    };
    (0..parts.len())
        .filter(|at| {
            glob_reaches(glob, &parts[*at].dir)
                || (confined(&parts[*at].dir) && !glob.contains(['*', '?', '[']))
        })
        .filter(|at| {
            let dir = &parts[*at].dir;
            !parts.iter().any(|inner| {
                inner.dir != *dir
                    && inner.dir.starts_with(&format!("{dir}/"))
                    && confined(&inner.dir)
            })
        })
        .collect()
}

/// The parts that the subjects reach, or the subject that no part owns.
fn owners<'a>(names: impl Iterator<Item = &'a str>, parts: &[Part]) -> Result<Vec<usize>, String> {
    let mut reached = Vec::new();
    for name in names {
        let found = parts_of_name(name, parts);
        if found.is_empty() {
            return Err(format!("{name} lies in the namespace of no part"));
        }
        reached.extend(found);
    }
    reached.sort_unstable();
    reached.dedup();
    Ok(reached)
}

fn texts(selectors: &[Selector]) -> impl Iterator<Item = &str> {
    selectors.iter().map(Selector::as_text)
}

/// The one function that decides where a rule is judged. `declared_externals` is true when the contract declares
/// any external dependency scope: the completeness check reads those declarations.
pub(crate) fn place(rule: &Rule, parts: &[Part], declared_externals: bool) -> Placement {
    let found: Result<Vec<usize>, String> = match rule {
        Rule::ForbiddenDependency(rule) => owners(
            [rule.source().as_text(), rule.target().as_text()].into_iter(),
            parts,
        ),
        Rule::ForbiddenConstruct(rule) => owners(std::iter::once(rule.source().as_text()), parts),
        // The completeness check builds its list of declared dependencies from the rules that it can see: a part
        // that does not hold every declaration would call an authorized import undeclared.
        Rule::CompleteExternalScope(_) if declared_externals => return Placement::Joined,
        Rule::CompleteAssignment(rule) | Rule::CompleteExternalScope(rule) => {
            owners(std::iter::once(rule.source().as_text()), parts)
        }
        Rule::UnusedPublic(rule) => owners(std::iter::once(rule.source().as_text()), parts),
        Rule::RootLayout(rule) => owners(std::iter::once(rule.root().as_text()), parts),
        Rule::SiblingIsolation(rule) => owners(texts(rule.members()), parts),
        // The rule checks the imports of EVERY selected module, not only those of its allowed sources: an import
        // outside the allowed part must stay under the rule. It is never the rule of the allowed part alone.
        Rule::ExternalDependencyScope(_) => return Placement::Joined,
        Rule::FileSize(rule) => {
            let mut owned = Vec::new();
            for glob in rule.source().include() {
                let reached = parts_of_glob(glob, parts);
                if reached.is_empty() {
                    return Placement::Refused(format!("{glob} lies in the directory of no part"));
                }
                owned.extend(reached);
            }
            // A glob that reaches more than one part makes the rule joined, never a rule of one part.
            owned.sort_unstable();
            owned.dedup();
            return match owned.as_slice() {
                [only] => Placement::Part(*only),
                _ => Placement::Joined,
            };
        }
        // A rule over the components of the tree: no subject of its own.
        Rule::CompleteRequires(_)
        | Rule::NoComponentCycles(_)
        | Rule::LayerOrder(_)
        | Rule::InterfaceBoundary(_) => return Placement::Joined,
    };
    match found {
        Err(why) => Placement::Refused(why),
        Ok(owned) if owned.is_empty() => Placement::Refused("the rule names no subject".to_owned()),
        Ok(owned) => {
            let first = owned[0];
            if owned.iter().all(|at| *at == first) {
                Placement::Part(first)
            } else {
                Placement::Joined
            }
        }
    }
}

/// The file name of the measurement configuration of a part.
const CONFIG_FILE: &str = "archkeel.toml";

/// The parts of the tree: each component whose directory holds an `archkeel.toml`. A component with no such
/// file is not a part: a scan that is not at its directory does not reach it.
///
/// # Errors
/// A configuration that cannot be read, or that has no `[scan] namespace`.
pub(crate) fn parts_of(tree: &ContractTree, reader: &impl TreeReader) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    for component in tree.flat_contract().components() {
        let Some(dir) = component.path().as_deref().filter(|dir| !dir.is_empty()) else {
            continue;
        };
        let file = format!("{dir}/{CONFIG_FILE}");
        match reader.read(&file) {
            Ok(None) | Err(ReadFailure::Escape) => {}
            Ok(Some(bytes)) => parts.push(Part {
                id: component.id().as_text().to_owned(),
                dir: dir.to_owned(),
                namespace: archkeel_collect::scan_namespace(&bytes)
                    .map_err(|error| format!("{file}: {error}"))?,
            }),
            Err(failure) => return Err(format!("{file} cannot be read: {failure:?}")),
        }
    }
    Ok(parts)
}

/// The part of a configuration that lies in `dir`: its index among `parts`.
///
/// # Errors
/// No component of the tree holds the directory, or its component has no configuration of its own.
pub(crate) fn part_at(parts: &[Part], dir: &str) -> Result<usize, String> {
    parts.iter().position(|part| part.dir == dir).ok_or_else(|| {
        format!(
            "the configuration in {dir} belongs to no part: no component of the contract tree has this directory \
             and an {CONFIG_FILE}"
        )
    })
}

/// The deepest part that holds a directory: a nested part takes its own directory out of the part around it.
fn owner_of_dir(dir: &str, parts: &[Part]) -> Option<usize> {
    (0..parts.len())
        .filter(|at| {
            let part = &parts[*at].dir;
            dir == part
                || dir
                    .strip_prefix(part.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|at| parts[*at].dir.len())
}

/// What a part judges, and what it states it does not judge.
pub(crate) struct Restricted {
    /// The components of the part and the rules that it judges.
    pub(crate) contract: Contract,
    /// The rules that this part does not judge, each with the reason: they are UNKNOWN in its frame, never PASS
    /// or FAIL from local evidence (a joined rule is judged once on the system frame; a rule that needs the whole
    /// component cannot be judged while a nested part holds a directory of it).
    pub(crate) withheld: Vec<(String, String)>,
    /// What the frame must say about the domain: the directories of nested parts that are not scanned here.
    pub(crate) notes: Vec<(&'static str, String)>,
}

/// True for the kinds that judge the whole content of a directory, not only the modules of a namespace.
fn needs_whole_directory(rule: &Rule) -> bool {
    matches!(
        rule,
        Rule::RootLayout(_) | Rule::FileSize(_) | Rule::CompleteAssignment(_)
    )
}

/// The contract of the part `index`: its components (a nested part keeps its own) and the rules placed at it. A
/// rule of another part is judged by that part's scan. A joined rule, and a rule that needs the whole component
/// of a part with a nested part, are withheld by name. A rule no part can take refuses.
///
/// # Errors
/// A rule with no place, named by its id and the subject that no part owns.
pub(crate) fn restrict(
    tree: &ContractTree,
    parts: &[Part],
    index: usize,
) -> Result<Restricted, String> {
    let flat = tree.flat_contract();
    let declared = flat
        .rules()
        .iter()
        .any(|rule| matches!(rule, Rule::ExternalDependencyScope(_)));
    if let Some((rule, why)) =
        flat.rules()
            .iter()
            .find_map(|rule| match place(rule, parts, declared) {
                Placement::Refused(why) => Some((rule, why)),
                _ => None,
            })
    {
        return Err(format!(
            "the rule {} has no place: {why}",
            head_of(rule).id().as_text()
        ));
    }
    let own = &parts[index].dir;
    let nested: Vec<&Part> = parts
        .iter()
        .filter(|inner| inner.dir.starts_with(&format!("{own}/")))
        .collect();
    let mut withheld = Vec::new();
    for rule in flat.rules() {
        let id = head_of(rule).id().as_text().to_owned();
        match place(rule, parts, declared) {
            Placement::Joined => withheld.push((
                id,
                "this rule is judged on the system frame, not by this part".to_owned(),
            )),
            Placement::Part(at)
                if at == index && !nested.is_empty() && needs_whole_directory(rule) =>
            {
                let held: Vec<String> = nested
                    .iter()
                    .map(|inner| {
                        format!(
                            "the component's subtree {} is in part {}",
                            inner.dir, inner.id
                        )
                    })
                    .collect();
                withheld.push((id, held.join("; ")));
            }
            _ => {}
        }
    }
    let notes = if nested.is_empty() {
        Vec::new()
    } else {
        let text: Vec<String> = nested
            .iter()
            .map(|inner| {
                format!(
                    "domain excludes {}, owned by part {}, not scanned here",
                    inner.dir, inner.id
                )
            })
            .collect();
        vec![("part.excludes", text.join("; "))]
    };
    let judged = |rule: &Rule| {
        let id = head_of(rule).id().as_text();
        matches!(place(rule, parts, declared), Placement::Part(at) if at == index)
            && !withheld.iter().any(|(held, _)| held == id)
    };
    let contract = tree.for_part(
        |component| {
            component
                .path()
                .as_deref()
                .is_some_and(|dir| owner_of_dir(dir, parts) == Some(index))
        },
        judged,
    );
    Ok(Restricted {
        contract,
        withheld,
        notes,
    })
}

#[cfg(test)]
#[path = "part_tests.rs"]
mod tests;
