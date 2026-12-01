// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind compiler sites to the evidence used by a direction violation.

use std::collections::BTreeMap;

use archkeel_facts::door::{Binding, Site, Use, WrittenSites};
use archkeel_facts::identity::{stable_id, Part};

use crate::imports::{Import, Published, Resolved};

#[derive(Debug, Default)]
pub(crate) struct DoorInventory {
    complete: bool,
    configurations: Vec<Configuration>,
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

    /// Written entries with a matching compiler binding in their configuration.
    pub(crate) fn named_uses(&self) -> Vec<(&Import, &Binding, Option<&str>, bool)> {
        let mut found = Vec::new();
        for (bindings, sites) in self.configurations() {
            let mut bound = BTreeMap::new();
            let mut identities: BTreeMap<&str, Vec<&Binding>> = BTreeMap::new();
            for entry in bindings {
                let identity = entry.identity.as_str();
                identities.entry(identity).or_default().push(entry);
                bound
                    .entry((entry.module.as_str(), entry.name.as_str()))
                    .and_modify(|known: &mut Option<&str>| {
                        *known = known.filter(|old| *old == identity)
                    })
                    .or_insert(Some(identity));
            }
            for (used, imports) in sites {
                let identity = match used {
                    Use::Entry { identity, .. } => identity,
                    Use::Operation {
                        owner: Some(identity),
                        nominal: true,
                        ..
                    } => identity,
                    _ => continue,
                };
                let candidates = identities
                    .get(identity.as_str())
                    .into_iter()
                    .flatten()
                    .filter(|binding| {
                        if bound.get(&(binding.module.as_str(), binding.name.as_str()))
                            != Some(&Some(binding.identity.as_str()))
                        {
                            return false;
                        }
                        match used {
                            Use::Entry {
                                module,
                                name: Some(name),
                                identity,
                                ..
                            } => {
                                binding.module == *module
                                    && binding.name == *name
                                    && binding.identity == *identity
                            }
                            Use::Operation {
                                owner: Some(identity),
                                nominal: true,
                                ..
                            } => binding.identity == *identity,
                            _ => false,
                        }
                    });
                let facade = match used {
                    Use::Operation { facade, .. } => facade.as_deref(),
                    _ => None,
                };
                for binding in candidates {
                    for import in imports {
                        if matches!(used, Use::Operation { module, .. } if module.as_deref() != Some(import.target_module()))
                        {
                            continue;
                        }
                        found.push((
                            import,
                            *binding,
                            facade,
                            matches!(used, Use::Operation { .. }),
                        ));
                    }
                }
            }
        }
        found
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
            configurations,
        }
    }
}

fn imports(site: &Site) -> Vec<Import> {
    let import = |target: &str, name: Option<&str>| {
        let id = stable_id(
            "SITE",
            &[
                Part::Text(&site.source),
                Part::Text(&site.evidence),
                Part::Text(target),
                Part::Text(name.unwrap_or_default()),
            ],
        );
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
            inferred_receiver: false,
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
    fn a_written_user_needs_an_unambiguous_binding_to_the_named_item() {
        let binding = |identity: &str| Binding {
            module: "app.provider".to_owned(),
            name: "read".to_owned(),
            identity: identity.to_owned(),
            exposed: true,
        };
        let mut facts = WrittenSites {
            complete: true,
            configurations: vec![archkeel_facts::door::Configuration {
                bindings: vec![binding("function")],
                sites: vec![Site {
                    source: "app.caller".to_owned(),
                    evidence: "EVD-call".to_owned(),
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
}
