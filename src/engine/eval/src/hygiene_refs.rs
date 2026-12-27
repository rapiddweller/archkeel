// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Declared references and their optional source evidence (AD-466).
//!
//! Type indices belong to the node that declares them, not to the whole tree.

use archkeel_contract::{
    Component, Contract, DecidedBy, DeclaredTypeKind, PresenceKind, Rule, TargetKind,
};
use archkeel_facts::reason::GapKind;
use archkeel_model::{claims, in_scope, Graph, Model};

/// One reference finding: the code, the pointer, the subject and the claim.
pub(crate) type Finding = (GapKind, String, String, String);
pub(crate) type LocatedFinding = (Option<String>, Finding);

/// The held module references that the walk collects: each pointer and its value.
#[derive(Default)]
struct Held(Vec<(String, String)>);

impl Held {
    fn add(&mut self, pointer: String, text: &str) {
        self.0.push((pointer, text.to_owned()));
    }

    fn list<'a>(&mut self, pointer: &str, values: impl Iterator<Item = &'a str>) {
        for (item, value) in values.enumerate() {
            self.add(format!("{pointer}/{item}"), value);
        }
    }
}

/// Each held module reference of the contract: its pointer and its value (`module_references`
/// with `held`). A `forbidden_dependency` target of another target kind is not held.
fn held(contract: &Contract, sdk: &[String]) -> Vec<(String, String)> {
    let mut found = Held::default();
    for (index, component) in contract.components().iter().enumerate() {
        let at = |field| format!("/components/{index}/{field}");
        found.list(
            &at("exact_modules"),
            component.exact_modules().iter().map(|p| p.as_text()),
        );
        found.list(
            &at("public"),
            component.public().iter().flatten().map(|p| p.as_text()),
        );
        found.list(
            &at("planned"),
            component.planned().iter().flatten().map(|p| p.as_text()),
        );
        for (position, entry) in component.requires().iter().flatten().enumerate() {
            let pointer = format!("/components/{index}/requires/{position}/through");
            found.list(&pointer, entry.through().iter().map(|p| p.as_text()));
            let type_pointer = format!("/components/{index}/requires/{position}/type_bindings");
            found.list(
                &type_pointer,
                entry.type_bindings().iter().map(String::as_str),
            );
        }
    }
    for (index, rule) in crate::selection::binding_positions(contract) {
        rule_references(&mut found, index, rule, sdk);
    }
    if let Some(declarations) = contract.declarations() {
        found.list(
            "/declarations/public_api",
            declarations.public_api().iter().map(|p| p.as_text()),
        );
        for (index, entity) in declarations
            .uml()
            .iter()
            .flat_map(|uml| uml.entities())
            .enumerate()
        {
            if entity.presence() != &PresenceKind::Referenced {
                let pointer = format!("/declarations/uml/entities/{index}/qualified_name");
                found.add(pointer, entity.qualified_name());
            }
        }
    }
    found.0
}

/// The held fields of one rule, by its kind.
fn rule_references(found: &mut Held, index: usize, rule: &Rule, sdk: &[String]) {
    let at = |field: &str| format!("/rules/{index}/{field}");
    match rule {
        Rule::ForbiddenDependency(rule) => {
            found.add(at("source"), rule.source().as_text());
            let target = rule.target().as_text();
            if *rule.target_kind() == TargetKind::Module && !sdk.iter().any(|name| name == target) {
                found.add(at("target"), target);
            }
            found.list(
                &at("allowed_sources"),
                rule.allowed_sources().iter().map(|p| p.as_text()),
            );
        }
        Rule::ExternalDependencyScope(rule) => {
            found.list(
                &at("allowed_sources"),
                rule.allowed_sources().iter().map(|p| p.as_text()),
            );
            found.list(
                &at("exact_sources"),
                rule.exact_sources().iter().map(|p| p.as_text()),
            );
        }
        Rule::SiblingIsolation(rule) => {
            found.list(&at("members"), rule.members().iter().map(|p| p.as_text()))
        }
        Rule::UnusedPublic(rule) => {
            found.add(at("source"), rule.source().as_text());
            for (item, user) in rule.external_users().iter().enumerate() {
                found.add(at(&format!("external_users/{item}/symbol")), user.symbol());
            }
        }
        Rule::InterfaceBoundary(rule) => {
            for (item, grant) in rule.module_object_grants().iter().flatten().enumerate() {
                let at = |field| at(&format!("module_object_grants/{item}/{field}"));
                found.add(at("source_module"), grant.source_module().as_text());
                found.add(at("target_module"), grant.target_module().as_text());
            }
        }
        Rule::ForbiddenConstruct(rule) => found.add(at("source"), rule.source().as_text()),
        Rule::CompleteAssignment(rule) | Rule::CompleteExternalScope(rule) => {
            found.add(at("source"), rule.source().as_text());
        }
        Rule::CompleteRequires(_)
        | Rule::SignatureConformity(_)
        | Rule::Limit(_)
        | Rule::LayerOrder(_)
        | Rule::NoComponentCycles(_)
        | Rule::RootLayout(_) => {}
    }
}

fn indexed_types(
    contract: &Contract,
) -> impl Iterator<Item = (usize, &archkeel_contract::DeclaredTypeSpec)> {
    contract
        .declared_types()
        .chunk_by(|a, b| a.component == b.component)
        .flat_map(|types| types.iter().enumerate())
}

/// A named external reference does not add a local public entry or a dependency grant.
/// The external module name alone cannot establish that the exported symbol exists.
pub(crate) fn external_types(
    contract: &Contract,
    namespaces: &[String],
    model: Option<&Model>,
) -> Vec<LocatedFinding> {
    let mut found = Vec::new();
    let mut external = indexed_types(contract)
        .filter(|(_, ty)| ty.kind == DeclaredTypeKind::External)
        .peekable();
    if external.peek().is_none() {
        return found;
    }
    let graph = model.map(Model::graph);
    let imported = graph.map(Graph::imported_standard_types);
    let roots: std::collections::HashSet<_> = graph
        .into_iter()
        .flat_map(Graph::module_rows)
        .filter_map(|(_, row)| row.name().split('.').next())
        .collect();
    let directories: std::collections::HashMap<_, _> = contract
        .components()
        .iter()
        .filter_map(|c| Some((c.label().as_text(), c.path().as_ref()?)))
        .filter(|(_, dir)| !dir.is_empty())
        .collect();
    for (index, ty) in external {
        let mut report = |kind, subject: &str, message: &str| {
            let directory = directories.get(ty.component.as_str()).copied().cloned();
            let finding = (
                kind,
                format!("/types/{index}/reference"),
                subject.to_owned(),
                format!("Component {}. {message}", ty.component),
            );
            found.push((directory, finding));
        };
        let Some(reference) = ty.binding.as_deref() else {
            report(
                GapKind::SignatureUnmeasured,
                &ty.name,
                "Supply an external module and type.",
            );
            continue;
        };
        let module = reference
            .split_once(':')
            .map_or(reference, |(module, _)| module);
        let root = module.split_once('.').map_or(module, |(root, _)| root);
        let local = roots.contains(root)
            || namespaces
                .iter()
                .any(|ns| !ns.is_empty() && in_scope(module, ns));
        let (kind, message) = if local {
            (
                GapKind::ReferencePublicOwner,
                "A local module needs a binding at its actual owner.",
            )
        } else if imported
            .as_ref()
            .is_some_and(|names| names.contains(&reference))
        {
            continue;
        } else {
            (GapKind::SignatureUnmeasured, "No resolved external symbol evidence. Check the exact class import and the target library version.")
        };
        report(kind, reference, message);
    }
    found
}

/// The held references outside the namespace of the configuration (`reference.namespace`).
pub(crate) fn namespace(
    contract: &Contract,
    namespaces: &[String],
    sdk: &[String],
) -> Vec<Finding> {
    if namespaces.iter().any(String::is_empty) {
        return Vec::new();
    }
    // One namespace for one part; the namespaces of all parts for a system: a reference of any part is inside.
    let named = match namespaces {
        [one] => format!("namespace {one}"),
        many => format!("the namespaces {}", many.join(", ")),
    };
    held(contract, sdk)
        .into_iter()
        .filter(|(_, value)| {
            let module = value.split(':').next().unwrap_or_default();
            !namespaces
                .iter()
                .any(|namespace| in_scope(module, namespace))
        })
        .map(|(pointer, value)| {
            let mut claim = format!("The reference is outside {named}.");
            if let Some((index, data)) = indexed_types(contract)
                .find(|(_, ty)| ty.kind != DeclaredTypeKind::External && ty.binding.as_deref() == Some(value.as_str()))
            {
                claim = format!(
                    "{claim} Check {} /types/{index}/binding ({}). A public binding must name an item owned by this component. For a foreign type, use kind external with reference instead of binding.",
                    data.component, data.name
                );
            }
            (GapKind::ReferenceNamespace, pointer, value, claim)
        })
        .collect()
}

/// Public and planned entries that another component owns or the collector marks private.
pub(crate) fn public(components: &[Component], model: Option<&Model>) -> Vec<Finding> {
    let mut found = Vec::new();
    for (index, component) in components.iter().enumerate() {
        let lists = [
            ("public", component.public()),
            ("planned", component.planned()),
        ];
        for (field, entries) in lists {
            for (item, entry) in entries.iter().flatten().enumerate() {
                let pointer = format!("/components/{index}/{field}/{item}");
                let entry = entry.as_text();
                found.extend(entry_findings(components, index, pointer, entry, model));
            }
        }
    }
    found
}

/// The findings of one entry of the component at `index`.
fn entry_findings(
    components: &[Component],
    index: usize,
    pointer: String,
    entry: &str,
    model: Option<&Model>,
) -> Vec<Finding> {
    let (module, name) = entry.split_once(':').unwrap_or((entry, ""));
    let mut owners = components
        .iter()
        .enumerate()
        .filter(|(_, c)| claims(c, module));
    let sole = matches!((owners.next(), owners.next()), (Some((at, _)), None) if at == index);
    let mut found = Vec::new();
    if !sole {
        let claim = "The public entry's module is not owned by this component.".to_owned();
        found.push((
            GapKind::ReferencePublicOwner,
            pointer.clone(),
            entry.to_owned(),
            claim,
        ));
    }
    if model.is_some_and(|model| {
        model.graph().declaration_visibility(module, name)
            == Some(archkeel_contract::VisibilityKind::Private)
    }) {
        let claim = "The collector reports a private declaration for this public entry.".to_owned();
        found.push((
            GapKind::ReferencePublicUnderscore,
            pointer,
            entry.to_owned(),
            claim,
        ));
    }
    found
}

/// `(?:todo|tbd|placeholder)(?:\b|:)`, case-insensitive, at the start of `text`.
fn placeholder(text: &str) -> Option<usize> {
    ["placeholder", "todo", "tbd"].iter().find_map(|word| {
        let head = text.get(..word.len())?;
        let next = text.get(word.len()..)?.chars().next();
        (head.eq_ignore_ascii_case(word) && next.is_none_or(|c| !(c.is_alphanumeric() || c == '_')))
            .then_some(word.len())
    })
}

/// `(?:The )?\S+ <phrase> \S+\.` as a full, case-insensitive match.
fn repeats(text: &str, phrases: &[&str]) -> bool {
    let plain = |body: &str| {
        let Some(gap) = body.find(space) else {
            return false;
        };
        let (Some(rest), true) = (body.get(gap..).and_then(|r| r.strip_prefix(' ')), gap > 0)
        else {
            return false;
        };
        phrases.iter().any(|phrase| {
            let tail = rest
                .get(..phrase.len())
                .filter(|head| head.eq_ignore_ascii_case(phrase))
                .and_then(|_| rest.get(phrase.len()..))
                .and_then(|tail| tail.strip_prefix(' '));
            tail.is_some_and(|word| word.len() > 1 && word.ends_with('.') && !word.contains(space))
        })
    };
    let prefixed = text
        .get(..4)
        .filter(|head| head.eq_ignore_ascii_case("the "))
        .and_then(|_| text.get(4..));
    plain(text) || prefixed.is_some_and(plain)
}

/// The placeholder and repeated rationales of the rules and the `requires` entries
/// (`rationale_diagnostics`).
pub(crate) fn rationale(contract: &Contract) -> Vec<Finding> {
    let mut found = Vec::new();
    let mut judge = |text: &str, phrases: &[&str], pointer: String, subject: String| {
        let text = text.trim_matches(space);
        if repeats(text, phrases) {
            let claim = "The rationale repeats the rule without explaining why.".to_owned();
            found.push((GapKind::RationaleRepeated, pointer, subject, claim));
        } else if placeholder(text).is_some() {
            let claim = "The rationale is a placeholder.".to_owned();
            found.push((GapKind::RationalePlaceholder, pointer, subject, claim));
        }
    };
    for (index, rule) in crate::selection::binding_positions(contract) {
        let head = archkeel_contract::head_of(rule);
        let pointer = format!("/rules/{index}/rationale");
        judge(
            head.rationale(),
            &["does not depend on"],
            pointer,
            head.id().as_text().to_owned(),
        );
    }
    for (index, component) in contract.components().iter().enumerate() {
        for (position, entry) in component.requires().iter().flatten().enumerate() {
            let pointer = format!("/components/{index}/requires/{position}/rationale");
            let subject = format!(
                "{} -> {}",
                component.label().as_text(),
                entry.component().as_text()
            );
            judge(
                entry.rationale(),
                &["depends on", "requires", "uses", "needs"],
                pointer,
                subject,
            );
        }
    }
    found
}

/// The components that the architect decided without a responsibility that is not a placeholder
/// (`responsibility.missing`).
pub(crate) fn responsibility(contract: &Contract) -> Vec<Finding> {
    // A placeholder value is the whole text: the word, then nothing or one colon.
    let only_placeholder = |value: &str| {
        placeholder(value).is_some_and(|end| matches!(value.get(end..), Some("" | ":")))
    };
    let substantive = |component: &Component| {
        component.responsibilities().iter().any(|value| {
            let value = value.trim_matches(space);
            !value.is_empty() && !only_placeholder(value)
        })
    };
    contract
        .components()
        .iter()
        .enumerate()
        .filter(|(_, c)| *c.decided_by() == Some(DecidedBy::Architect) && !substantive(c))
        .map(|(index, component)| {
            let claim = "The architect-decided component has no substantive responsibility.";
            let pointer = format!("/components/{index}/responsibilities");
            (
                GapKind::ResponsibilityMissing,
                pointer,
                component.label().as_text().to_owned(),
                claim.to_owned(),
            )
        })
        .collect()
}

/// The nodes whose whole subtree holds no scanned module (`reference.directory_unscanned`). A node
/// that only groups child nodes is scanned when one of its children is. A node with no scanned module
/// in its directory or below is stale or points at nothing. The root node owns the rest of the tree and
/// may hold none.
pub(crate) fn unscanned(model: &Model) -> Vec<Finding> {
    let holds = |component: &Component| !component.exact_modules().is_empty();
    let scanned_dirs: Vec<String> = model
        .component_rows()
        .filter(|component| holds(component))
        .filter_map(|component| component.path().as_deref().map(str::to_owned))
        .collect();
    model
        .component_rows()
        .enumerate()
        .filter(|(_, component)| {
            component.path().as_deref().is_some_and(|dir| {
                !dir.is_empty()
                    && !holds(component)
                    && !scanned_dirs.iter().any(|held| {
                        held.strip_prefix(dir)
                            .is_some_and(|rest| rest.starts_with('/'))
                    })
            })
        })
        .map(|(index, component)| {
            (
                GapKind::ReferenceDirectoryUnscanned,
                format!("/components/{index}"),
                component.label().as_text().to_owned(),
                "The scan found no code in this contract folder or below it.".to_owned(),
            )
        })
        .collect()
}

/// Check declared API entries against scanned modules and their stated exports.
pub(crate) fn api_surface(contract: &Contract, graph: &Graph) -> Vec<Finding> {
    let Some(declarations) = contract.declarations() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (index, entry) in declarations.public_api().iter().enumerate() {
        let entry = entry.as_text();
        let (module, name) = entry.split_once(':').unwrap_or((entry, ""));
        let scanned = graph.module_rows().find(|(_, m)| m.name() == module);
        let claim = match scanned {
            None => "The declared public API entry's module has not been scanned.",
            Some((_, m))
                if !name.is_empty()
                    && !m.exports().is_empty()
                    && !m.exports().iter().any(|export| export == name) =>
            {
                "The module states its exports and the promised name is not in them."
            }
            Some(_) => continue,
        };
        found.push((
            GapKind::ApiSurfaceMissing,
            format!("/declarations/public_api/{index}"),
            entry.to_owned(),
            claim.to_owned(),
        ));
    }
    found
}

/// The white space of the reference engine (`str.isspace`).
fn space(character: char) -> bool {
    character.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&character)
}

#[cfg(test)]
#[path = "../tests/unit/hygiene_refs_tests.rs"]
mod tests;
