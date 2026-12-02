// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind compiler sites to the evidence used by a direction violation.

use std::collections::BTreeMap;

use archkeel_facts::door::{Binding, Site, Use, WrittenSites};
use archkeel_facts::identity::{stable_id, Part};

use crate::imports::{Import, Published, Resolved};

#[cfg(test)]
impl super::Graph {
    pub(crate) fn with_written(mut self, sites: &WrittenSites) -> Self {
        self.written_doors = Some(DoorInventory::read(sites));
        self
    }
}

#[derive(Debug, Default)]
pub(crate) struct DoorInventory {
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
    pub(crate) fn complete(&self) -> bool {
        self.complete
    }

    pub(crate) fn platform_coverage(&self) -> &[archkeel_facts::door::PlatformGap] {
        &self.platform_coverage
    }

    pub(crate) fn unavailable(&self) -> Option<archkeel_facts::door::Unavailability> {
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

    pub(super) fn door_imports(&self) -> impl Iterator<Item = &Import> {
        self.sites()
            .filter(|(used, _)| matches!(used, Use::Entry { .. } | Use::Operation { .. }))
            .flat_map(|(_, imports)| imports)
    }

    pub(super) fn configuration_lengths(&self) -> impl Iterator<Item = usize> + '_ {
        self.configurations.iter().map(|config| {
            config
                .sites()
                .filter(|(used, _)| matches!(used, Use::Entry { .. } | Use::Operation { .. }))
                .map(|(_, imports)| imports.len())
                .sum()
        })
    }

    /// Written entries with a matching compiler binding in their configuration.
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

    /// Observed caller and implementation modules of a compiler-selected operation.
    pub(crate) fn selected_pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.sites().filter_map(|(used, imports)| match used {
            Use::Operation {
                implementation: Some(module),
                ..
            } => Some((imports.first()?.source_module(), module.as_str())),
            _ => None,
        })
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

type Bound<'a> = BTreeMap<(&'a str, &'a str), Option<&'a str>>;

/// The bindings of one configuration by `(module, name)`, `None` where the identity differs, and by identity.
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

/// The bound uses of one written site: each unique binding that it names, at each import that it reaches.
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

/// The compiler identity that a written entry or a nominal operation names.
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

/// An operation counts only at the module that owns it.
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
            published: Published::complete(),
            relative: false,
            resolved: Resolved::Local,
            evidence: vec![site.evidence.clone()],
            call_by_name: false,
            unbound_type: false,
            selected_impl: false,
            reexport: false,
        }
    };
    match &site.used {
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
    fn rust_graph_uses_compiler_doors_not_syntax_imports() -> Result<(), Box<dyn std::error::Error>>
    {
        use crate::{Graph, Producer, Settings};

        let mut facts = crate::gap_effects::tests::facts()?;
        let source = facts.files[0].module.as_str().to_owned();
        let target = facts.files[1].module.as_str().to_owned();
        facts.written_sites = Some(WrittenSites {
            complete: true,
            configurations: vec![archkeel_facts::door::Configuration {
                sites: vec![Site {
                    source: source.clone(),
                    evidence: "EVD-compiler".to_owned(),
                    identity: None,
                    used: Use::Operation {
                        module: Some(target.clone()),
                        facade: None,
                        name: "method".to_owned(),
                        owner: None,
                        callable: "method-id".to_owned(),
                        nominal: true,
                        implementation: None,
                    },
                }],
                ..Default::default()
            }],
            ..Default::default()
        });
        let mut analysis = facts.analysis_capabilities();
        analysis.written_sites_required = true;
        let settings = Settings::new("shop".to_owned(), facts.profile.as_str().to_owned(), vec![])
            .with_producer(Producer::Trusted);
        let graph = Graph::from_facts(&facts, analysis, settings, &crate::needs::Needs::default())
            .map_err(|reason| reason.to_string())?;
        assert_eq!(graph.imports().len(), 1);
        assert_eq!(graph.imports()[0].source_module(), source);
        assert_eq!(graph.imports()[0].target_module(), target);
        assert_eq!(graph.imports()[0].evidence(), ["EVD-compiler"]);
        Ok(())
    }

    #[test]
    fn doors_from_different_configurations_do_not_form_a_cycle(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use crate::{Graph, Producer, Settings};

        let mut facts = crate::gap_effects::tests::facts()?;
        let a = "shop.app.orders".to_owned();
        let b = "shop.store.sqlite".to_owned();
        facts.files[0].module = archkeel_facts::ids::ModuleName::new(&a);
        facts.files[0].package = archkeel_facts::ids::PackageName::new("shop.app");
        facts.files[1].module = archkeel_facts::ids::ModuleName::new(&b);
        facts.files[1].package = archkeel_facts::ids::PackageName::new("shop.store");
        let configuration = |from: &str, to: &str| archkeel_facts::door::Configuration {
            sites: vec![Site {
                source: from.to_owned(),
                evidence: "EVD-door".to_owned(),
                identity: None,
                used: Use::Entry {
                    module: to.to_owned(),
                    name: None,
                    identity: "module".to_owned(),
                    prefix: false,
                },
            }],
            ..Default::default()
        };
        facts.written_sites = Some(WrittenSites {
            complete: true,
            configurations: vec![configuration(&a, &b), configuration(&b, &a)],
            ..Default::default()
        });
        let mut analysis = facts.analysis_capabilities();
        analysis.written_sites_required = true;
        let settings = Settings::new("shop".to_owned(), facts.profile.as_str().to_owned(), vec![])
            .with_producer(Producer::Trusted);
        let graph = Graph::from_facts(
            &facts,
            analysis,
            settings.clone(),
            &crate::needs::Needs::default(),
        )
        .map_err(|reason| reason.to_string())?;
        assert!(
            graph.cycles().is_empty(),
            "neither configuration has a cycle"
        );
        let contract = crate::gap_effects::tests::contract()?;
        let model = crate::Model::of(&contract, graph).map_err(|refused| refused.1.to_string())?;
        assert!(crate::cycles_of_components(&model).is_empty());
        facts.written_sites = Some(WrittenSites {
            complete: true,
            configurations: vec![archkeel_facts::door::Configuration {
                sites: vec![
                    configuration(&a, &b).sites[0].clone(),
                    configuration(&b, &a).sites[0].clone(),
                ],
                ..Default::default()
            }],
            ..Default::default()
        });
        let graph = Graph::from_facts(&facts, analysis, settings, &crate::needs::Needs::default())
            .map_err(|reason| reason.to_string())?;
        assert!(graph
            .cycles()
            .iter()
            .any(|cycle| cycle.level() == crate::Level::Module));
        let model = crate::Model::of(&contract, graph).map_err(|refused| refused.1.to_string())?;
        assert_eq!(crate::cycles_of_components(&model).len(), 1);
        Ok(())
    }

    #[test]
    fn unlocated_sites_with_the_same_evidence_keep_distinct_ids() {
        let site = |identity: &str| Site {
            source: "app.caller".to_owned(),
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
                    evidence: "EVD-call".to_owned(),
                    identity: None,
                    used: Use::Entry {
                        module: "app.provider".to_owned(),
                        name: Some("read".to_owned()),
                        identity: "function".to_owned(),
                        prefix: false,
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
        use std::io::Read;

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
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(format!(
            "{root}/tests/golden/typescript/h-typescript.json.gz"
        ))?)
        .read_to_string(&mut text)?;
        let mut reply: Value = serde_json::from_str(&text)?;
        reply["facts"]["adapter"]["version"] = json!("0");
        reply["facts"]["adapter"]["code_digest"] = json!("0".repeat(64));
        reply["facts"]["runtime"] = json!({"name": "rust", "version": "1.97.0",
            "required": ">=1.97", "requirement_state": "declared"});
        reply["facts"]["source"]["git_head"] = json!("a");
        reply["facts"]["source"]["dirty"] = json!(false);
        reply["facts"]["provider_bindings"] = json!([]);
        reply["facts"]["validation"] = serde_json::from_str(include_str!(
            "../../../../tests/golden/typescript/validation.json"
        ))?;
        let facts: archkeel_facts::envelope::Facts =
            serde_json::from_value(reply["facts"].clone())?;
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
            let model = Model::of(&contract, graph).map_err(|refused| refused.1.to_string())?;
            let rule = contract
                .rules()
                .iter()
                .find(|rule| matches!(rule, Rule::CompleteRequires(_)))
                .ok_or("the requires rule")?;
            Ok(crate::written_doors::written_receipt(&model, rule).is_ok())
        };
        let site = |used| Site {
            source: "shop.app.orders".to_owned(),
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
