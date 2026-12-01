// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind compiler sites to the evidence used by a direction violation.

use archkeel_facts::door::{Binding, Site, Use, WrittenSites};
use archkeel_facts::identity::{stable_id, Part};

use crate::imports::{Import, Published, Resolved};

#[derive(Debug, Default)]
pub(crate) struct DoorInventory {
    pub(crate) complete: bool,
    pub(crate) configurations: Vec<Configuration>,
}

#[derive(Debug)]
pub(crate) struct Configuration {
    pub(crate) bindings: Vec<Binding>,
    pub(crate) sites: Vec<(Use, Vec<Import>)>,
}

impl DoorInventory {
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
            symbols_known: !matches!(site.used, Use::Unresolved),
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
        Use::Unresolved => vec![import(&site.source, None)],
        Use::Publication { name } => vec![import(&site.source, Some(name))],
    }
}
