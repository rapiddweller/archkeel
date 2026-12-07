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

/// True when `name` is `namespace` or lies below it, at a dot.
fn in_namespace(name: &str, namespace: &str) -> bool {
    !namespace.is_empty()
        && name
            .strip_prefix(namespace)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// The part that owns a module selector: the longest namespace that holds it.
fn part_of_name(name: &str, parts: &[Part]) -> Option<usize> {
    (0..parts.len())
        .filter(|at| in_namespace(name, &parts[*at].namespace))
        .max_by_key(|at| parts[*at].namespace.len())
}

/// The part that owns a path glob: the deepest part directory that holds its literal prefix.
fn part_of_glob(glob: &str, parts: &[Part]) -> Option<usize> {
    let literal = glob.split(['*', '?', '[']).next().unwrap_or_default();
    (0..parts.len())
        .filter(|at| {
            let dir = &parts[*at].dir;
            dir.is_empty()
                || literal == dir
                || literal
                    .strip_prefix(dir.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|at| parts[*at].dir.len())
}

/// The subjects of a rule, each as the part that owns it or the text that no part owns.
fn owners<'a>(names: impl Iterator<Item = &'a str>, parts: &[Part]) -> Result<Vec<usize>, String> {
    names
        .map(|name| {
            part_of_name(name, parts)
                .ok_or_else(|| format!("{name} lies in the namespace of no part"))
        })
        .collect()
}

fn texts(selectors: &[Selector]) -> impl Iterator<Item = &str> {
    selectors.iter().map(Selector::as_text)
}

/// The one function that decides where a rule is judged.
pub(crate) fn place(rule: &Rule, parts: &[Part]) -> Placement {
    let found: Result<Vec<usize>, String> = match rule {
        Rule::ForbiddenDependency(rule) => owners(
            [rule.source().as_text(), rule.target().as_text()].into_iter(),
            parts,
        ),
        Rule::ForbiddenConstruct(rule) => owners(std::iter::once(rule.source().as_text()), parts),
        Rule::CompleteAssignment(rule) | Rule::CompleteExternalScope(rule) => {
            owners(std::iter::once(rule.source().as_text()), parts)
        }
        Rule::UnusedPublic(rule) => owners(std::iter::once(rule.source().as_text()), parts),
        Rule::RootLayout(rule) => owners(std::iter::once(rule.root().as_text()), parts),
        Rule::SiblingIsolation(rule) => owners(texts(rule.members()), parts),
        Rule::ExternalDependencyScope(rule) => owners(
            texts(rule.allowed_sources()).chain(texts(rule.exact_sources())),
            parts,
        ),
        Rule::FileSize(rule) => rule
            .source()
            .include()
            .iter()
            .map(|glob| {
                part_of_glob(glob, parts)
                    .ok_or_else(|| format!("{glob} lies in the directory of no part"))
            })
            .collect(),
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

/// The contract of the part `index`: its components (a nested part keeps its own), and the rules placed at it or
/// on the joined frame. A rule of another part is judged by that part's scan; a rule no part can take refuses.
///
/// # Errors
/// A rule with no place, named by its id and the subject that no part owns.
pub(crate) fn restrict(
    tree: &ContractTree,
    parts: &[Part],
    index: usize,
) -> Result<Contract, String> {
    if let Some((rule, why)) =
        tree.flat_contract()
            .rules()
            .iter()
            .find_map(|rule| match place(rule, parts) {
                Placement::Refused(why) => Some((rule, why)),
                _ => None,
            })
    {
        return Err(format!(
            "the rule {} has no place: {why}",
            head_of(rule).id().as_text()
        ));
    }
    Ok(tree.for_part(
        |component| {
            component
                .path()
                .as_deref()
                .is_some_and(|dir| owner_of_dir(dir, parts) == Some(index))
        },
        |rule| match place(rule, parts) {
            Placement::Joined => true,
            Placement::Part(at) => at == index,
            Placement::Refused(_) => false,
        },
    ))
}

#[cfg(test)]
#[path = "part_tests.rs"]
mod tests;
