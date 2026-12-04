// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind compiler sites to the evidence used by a direction violation.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use archkeel_facts::door::{Binding, Site, Use, WrittenSites};
use archkeel_facts::envelope::FileFact;
use archkeel_facts::identity::{stable_id, Part};

use crate::imports::{Import, Published, Resolved};

#[cfg(test)]
impl super::Graph {
    pub(crate) fn with_written(mut self, sites: &WrittenSites) -> Self {
        self.written_doors = Some(DoorInventory::read(sites));
        self
    }
}

/// Compiler configurations and their written sites.
#[derive(Debug, Default)]
pub struct DoorInventory {
    complete: bool,
    unavailable: Option<archkeel_facts::door::Unavailability>,
    configurations: Vec<Configuration>,
    platform_coverage: Vec<archkeel_facts::door::PlatformGap>,
}

#[derive(Debug)]
struct Configuration {
    bindings: Vec<Binding>,
    sites: Vec<(Use, Vec<Import>)>,
}

impl Configuration {
    fn sites(&self) -> impl Iterator<Item = (&Use, &[Import])> {
        self.sites
            .iter()
            .map(|(used, imports)| (used, imports.as_slice()))
    }
}

impl DoorInventory {
    /// The compiler reported a complete inventory.
    pub fn complete(&self) -> bool {
        self.complete
    }

    pub(crate) fn platform_coverage(&self) -> &[archkeel_facts::door::PlatformGap] {
        &self.platform_coverage
    }

    /// The producer's reason for an unavailable inventory, when stated.
    pub fn unavailable(&self) -> Option<archkeel_facts::door::Unavailability> {
        self.unavailable
    }

    pub(crate) fn configurations(
        &self,
    ) -> impl Iterator<Item = (&[Binding], impl Iterator<Item = (&Use, &[Import])>)> {
        self.configurations
            .iter()
            .map(|config| (config.bindings.as_slice(), config.sites()))
    }

    pub(crate) fn sites(&self) -> impl Iterator<Item = (&Use, &[Import])> {
        self.configurations().flat_map(|(_, sites)| sites)
    }

    pub(super) fn project(
        &self,
        files: &[FileFact],
        output: &mut Vec<Import>,
    ) -> Vec<Range<usize>> {
        let packages: HashMap<&str, &str> = files
            .iter()
            .map(|file| (file.module.as_str(), file.package.as_str()))
            .collect();
        let for_graph = |mut import: Import| {
            if let Some(package) = packages.get(import.source_module()) {
                import.source_package = (*package).to_owned();
            }
            if let Some(package) = packages.get(import.target_module()) {
                import.target_package = (*package).to_owned();
            }
            import
        };
        self.configurations()
            .map(|(_, sites)| {
                let start = output.len();
                output.extend(
                    sites
                        .filter(|(used, _)| is_door(used))
                        .flat_map(|(_, imports)| imports.iter().cloned())
                        .map(for_graph),
                );
                start..output.len()
            })
            .collect()
    }

    pub(crate) fn named_uses(&self) -> Vec<(&Import, &Binding, Option<&str>, bool)> {
        self.configurations()
            .flat_map(|(bindings, sites)| {
                let (bound, identities) = index_bindings(bindings);
                sites
                    .flat_map(|(used, imports)| site_uses(used, imports, &bound, &identities))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The source and target of each observed written site.
    pub fn selected_pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.sites().filter_map(|(used, imports)| match used {
            Use::Operation {
                implementation: Some(module),
                ..
            } => Some((imports.first()?.source_module(), module.as_str())),
            _ => None,
        })
    }

    /// The imports that use a re-export, with the original module and name.
    pub fn reexport_users(&self) -> impl Iterator<Item = (&Import, &str, &str)> {
        self.sites().filter_map(|(used, imports)| match used {
            Use::Entry {
                origin: Some((module, name)),
                ..
            } => Some((imports.first()?, module.as_str(), name.as_str())),
            _ => None,
        })
    }

    /// Bindings with the same compiler identity as a written re-export use.
    pub(crate) fn possible_reexport_names(&self, name: &str) -> Vec<(&Import, &str)> {
        let mut found = Vec::new();
        for config in &self.configurations {
            for (used, imports) in &config.sites {
                let Use::Entry {
                    identity,
                    origin: Some(_),
                    ..
                } = used
                else {
                    continue;
                };
                for binding in &config.bindings {
                    if binding.exposed && binding.name == name && binding.identity == *identity {
                        found.extend(
                            imports
                                .iter()
                                .map(|import| (import, binding.module.as_str())),
                        );
                    }
                }
            }
        }
        found
    }

    pub(super) fn read(facts: &WrittenSites) -> Self {
        let configurations = facts
            .configurations
            .iter()
            .map(|config| {
                let sites = config
                    .sites
                    .iter()
                    .map(|site| (site.used.clone(), imports(site)))
                    .collect();
                Configuration {
                    bindings: config.bindings.clone(),
                    sites,
                }
            })
            .collect();
        Self {
            complete: facts.complete,
            unavailable: facts.unavailable,
            configurations,
            platform_coverage: facts.platform_coverage.clone(),
        }
    }
}

fn is_door(used: &Use) -> bool {
    matches!(
        used,
        Use::Entry { .. } | Use::Operation { .. } | Use::External { .. }
    )
}

type Bound<'a> = BTreeMap<(&'a str, &'a str), Option<&'a str>>;

fn index_bindings(bindings: &[Binding]) -> (Bound<'_>, BTreeMap<&str, Vec<&Binding>>) {
    let mut bound = Bound::new();
    let mut identities: BTreeMap<&str, Vec<&Binding>> = BTreeMap::new();
    for entry in bindings {
        let identity = entry.identity.as_str();
        identities.entry(identity).or_default().push(entry);
        bound
            .entry((entry.module.as_str(), entry.name.as_str()))
            .and_modify(|known| *known = known.filter(|old| *old == identity))
            .or_insert(Some(identity));
    }
    (bound, identities)
}

type Found<'a> = (&'a Import, &'a Binding, Option<&'a str>, bool);

fn site_uses<'a>(
    used: &'a Use,
    imports: &'a [Import],
    bound: &Bound<'_>,
    identities: &BTreeMap<&str, Vec<&'a Binding>>,
) -> Vec<Found<'a>> {
    let Some(identity) = used_identity(used) else {
        return Vec::new();
    };
    let facade = match used {
        Use::Operation { facade, .. } => facade.as_deref(),
        _ => None,
    };
    let operation = matches!(used, Use::Operation { .. });
    let bindings = identities.get(identity.as_str()).into_iter().flatten();
    bindings
        .filter(|binding| is_unique(bound, binding) && names_binding(used, binding))
        .flat_map(|binding| {
            imports
                .iter()
                .filter(|import| reaches(used, import))
                .map(move |import| (import, *binding, facade, operation))
        })
        .collect()
}

fn used_identity(used: &Use) -> Option<&String> {
    match used {
        Use::Entry { identity, .. } => Some(identity),
        Use::Operation {
            owner: Some(identity),
            nominal: true,
            ..
        } => Some(identity),
        _ => None,
    }
}

fn is_unique(bound: &Bound<'_>, binding: &Binding) -> bool {
    bound.get(&(binding.module.as_str(), binding.name.as_str()))
        == Some(&Some(binding.identity.as_str()))
}

fn names_binding(used: &Use, binding: &Binding) -> bool {
    match used {
        Use::Entry {
            module,
            name: Some(name),
            identity,
            ..
        } => binding.module == *module && binding.name == *name && binding.identity == *identity,
        Use::Operation {
            owner: Some(identity),
            nominal: true,
            ..
        } => binding.identity == *identity,
        _ => false,
    }
}

fn reaches(used: &Use, import: &Import) -> bool {
    match used {
        Use::Operation { module, .. } => module.as_deref() == Some(import.target_module()),
        _ => true,
    }
}

fn imports(site: &Site) -> Vec<Import> {
    let import = |target: &str, name: Option<&str>| {
        let mut parts = vec![
            Part::Text(&site.source),
            Part::Text(&site.evidence),
            Part::Text(target),
            Part::Text(name.unwrap_or_default()),
        ];
        if let Some(identity) = &site.identity {
            parts.push(Part::Text(identity));
        }
        let resolved = match &site.used {
            Use::External {
                krate, identity, ..
            } => {
                parts.push(Part::Text(identity));
                Resolved::External(krate.clone())
            }
            _ => Resolved::Local,
        };
        let id = stable_id("SITE", &parts);
        Import {
            id: id.as_str().to_owned(),
            declared: false,
            source_module: site.source.clone(),
            target_module: target.to_owned(),
            source_package: site.source.clone(),
            target_package: target.to_owned(),
            under_type_checking: false,
            symbol: name.map(str::to_owned),
            symbols_known: !matches!(site.used, Use::Unresolved(_)),
            inferred_receiver: matches!(site.used, Use::Operation { .. }),
            call_form: false,
            published: Published {
                chain: match &site.used {
                    Use::Entry {
                        origin: Some((module, name)),
                        ..
                    } => vec![format!("{module}.{name}")],
                    _ => Vec::new(),
                },
                ..Published::complete(site.other_crate)
            },
            relative: false,
            resolved,
            evidence: vec![site.evidence.clone()],
            call_by_name: false,
            unbound_type: false,
            selected_impl: false,
            reexport: false,
        }
    };
    match &site.used {
        Use::External { krate, .. } => vec![import(krate, None)],
        Use::Entry { module, name, .. } => vec![import(module, name.as_deref())],
        Use::Operation {
            module,
            name,
            implementation,
            nominal,
            ..
        } => {
            let nominal = module
                .as_ref()
                .filter(|_| *nominal)
                .map(|module| import(module, Some(name)));
            let physical = implementation
                .as_ref()
                .filter(|physical| Some(*physical) != module.as_ref())
                .map(|module| import(module, None));
            nominal.into_iter().chain(physical).collect()
        }
        Use::Unresolved(_) => vec![import(&site.source, None)],
        Use::Publication { name } => vec![import(&site.source, Some(name))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reexport_keeps_its_compiler_origin() {
        let site = Site {
            source: "app.consumer".to_owned(),
            target_kind: None,
            other_crate: true,
            evidence: "EVD-alias".to_owned(),
            identity: None,
            used: Use::Entry {
                module: "app.provider".to_owned(),
                name: Some("Lang".to_owned()),
                identity: "profile".to_owned(),
                prefix: false,
                origin: Some(("app.provider.vocab".to_owned(), "Profile".to_owned())),
            },
        };
        assert_eq!(
            imports(&site)[0].reexport_chain(),
            ["app.provider.vocab.Profile"]
        );
    }

    #[test]
    fn unlocated_sites_with_the_same_evidence_keep_distinct_ids() {
        let site = |identity: &str| Site {
            source: "app.caller".to_owned(),
            target_kind: None,
            other_crate: false,
            evidence: "EVD-module".to_owned(),
            identity: Some(identity.to_owned()),
            used: Use::Unresolved(archkeel_facts::door::UnresolvedCause::UnlocatedSpan),
        };
        let first = imports(&site("owner:1"));
        let second = imports(&site("owner:2"));
        assert_ne!(first[0].id(), second[0].id());
        assert_eq!(first[0].id(), imports(&site("owner:1"))[0].id());
    }

    #[test]
    fn a_written_user_needs_an_unambiguous_binding_to_the_named_item() {
        let binding = |identity: &str| Binding {
            module: "app.provider".to_owned(),
            name: "read".to_owned(),
            identity: identity.to_owned(),
            exposed: true,
        };
        let mut facts = WrittenSites {
            platform_coverage: Vec::new(),
            unavailable: None,
            complete: true,
            configurations: vec![archkeel_facts::door::Configuration {
                bindings: vec![binding("function")],
                sites: vec![Site {
                    source: "app.caller".to_owned(),
                    target_kind: None,
                    other_crate: false,
                    evidence: "EVD-call".to_owned(),
                    identity: None,
                    used: Use::Entry {
                        module: "app.provider".to_owned(),
                        name: Some("read".to_owned()),
                        identity: "function".to_owned(),
                        prefix: false,
                        origin: None,
                    },
                }],
                ..archkeel_facts::door::Configuration::default()
            }],
        };
        assert_eq!(DoorInventory::read(&facts).named_uses().len(), 1);
        facts.configurations[0].bindings.push(binding("type_alias"));
        assert_eq!(DoorInventory::read(&facts).named_uses().len(), 0);
    }

    #[test]
    fn a_written_operation_uses_its_compiler_owner() {
        let facts = WrittenSites {
            platform_coverage: Vec::new(),
            unavailable: None,
            complete: true,
            configurations: vec![archkeel_facts::door::Configuration {
                bindings: vec![Binding {
                    module: "app.provider".to_owned(),
                    name: "Value".to_owned(),
                    identity: "type".to_owned(),
                    exposed: true,
                }],
                sites: vec![Site {
                    source: "app.caller".to_owned(),
                    target_kind: None,
                    other_crate: false,
                    evidence: "EVD-field".to_owned(),
                    identity: None,
                    used: Use::Operation {
                        module: Some("app.provider".to_owned()),
                        facade: Some("app.provider".to_owned()),
                        name: "Value".to_owned(),
                        owner: Some("type".to_owned()),
                        callable: "field".to_owned(),
                        nominal: true,
                        implementation: None,
                    },
                }],
                ..archkeel_facts::door::Configuration::default()
            }],
        };
        assert_eq!(DoorInventory::read(&facts).named_uses().len(), 1);
    }

    /// A body without compiler type facts leaves the rules over its module UNKNOWN (AD-2260 rule 12).
    #[test]
    fn a_no_typeck_row_keeps_the_receipt_of_its_module_open(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use archkeel_contract::{Contract, ParsedContract, Rule};
        use archkeel_facts::door::UnresolvedCause;
        use serde_json::{json, Value};

        use crate::{Graph, Model, Producer, Settings};

        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let mut value: Value = serde_json::from_slice(&std::fs::read(format!(
            "{root}/fixtures/F-architecture/architecture-contract.json"
        ))?)?;
        for component in value["components"].as_array_mut().ok_or("components")? {
            component
                .as_object_mut()
                .ok_or("component")?
                .remove("inside");
        }
        value["schema_version"] = json!("3.21.0");
        value["rules"].as_array_mut().ok_or("rules")?.push(json!({
            "id": "REQUIRES", "kind": "complete_requires", "rationale": "r",
            "provenance": ["p"], "decided_by": "architect"}));
        let ParsedContract::Complete(contract): ParsedContract =
            archkeel_contract::parse(value.to_string().as_bytes())?
        else {
            return Err("a partial contract".into());
        };
        let contract: Contract = contract;
        let facts = crate::edges::tests::golden().ok_or("golden reply")?.facts;
        let receipt = |sites: Vec<Site>| -> Result<bool, Box<dyn std::error::Error>> {
            let settings =
                Settings::new("shop".to_owned(), facts.profile.as_str().to_owned(), vec![])
                    .with_producer(Producer::Trusted);
            let mut graph = Graph::recorded(&facts, settings).map_err(|r| r.to_string())?;
            graph.written_doors = Some(DoorInventory::read(&WrittenSites {
                platform_coverage: Vec::new(),
                unavailable: None,
                complete: true,
                configurations: vec![archkeel_facts::door::Configuration {
                    sites,
                    ..archkeel_facts::door::Configuration::default()
                }],
            }));
            let model =
                Model::of(&contract, graph, None).map_err(|refused| refused.1.to_string())?;
            let rule = contract
                .rules()
                .iter()
                .find_map(|rule| match rule {
                    Rule::CompleteRequires(rule) => Some(rule),
                    _ => None,
                })
                .ok_or("the requires rule")?;
            Ok(crate::crossings(&model, rule)
                .iter()
                .all(|site| site.permission.is_some()))
        };
        let site = |used| Site {
            source: "shop.app.orders".to_owned(),
            target_kind: None,
            other_crate: false,
            evidence: "EVD-body".to_owned(),
            identity: None,
            used,
        };
        assert!(!receipt(vec![site(Use::Unresolved(
            UnresolvedCause::NoTypeck
        ))])?);
        assert!(receipt(vec![])?);
        Ok(())
    }
}
