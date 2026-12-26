// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind compiler sites to the evidence used by a direction violation.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

use archkeel_facts::door::{Binding, Site, UnresolvedCause, Use, WrittenSites};
use archkeel_facts::envelope::Facts;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::{ImportFact, Section};

use super::publications::{Configuration, Publications};
use crate::imports::{Import, Published, Resolved};

#[cfg(test)]
impl super::Graph {
    /// The derived table, also when Model refused it.
    pub(crate) fn raw_symbols(&self) -> Option<&crate::symbols::Symbols> {
        self.symbols.as_ref()
    }

    pub(crate) fn with_written(mut self, sites: &WrittenSites) -> Self {
        self.written_doors = Some(DoorInventory::read(sites));
        self
    }
}

/// Compiler configurations and their written sites.
#[derive(Debug, Default)]
pub struct DoorInventory {
    pub(crate) publications: Publications,
    complete: bool,
    unavailable: Option<archkeel_facts::door::Unavailability>,
    configurations: Vec<Configuration>,
    platform_coverage: Vec<archkeel_facts::door::PlatformGap>,
}

impl Configuration {
    fn possible_reexport_names<'a>(&'a self, name: &str) -> Vec<(&'a Import, &'a str)> {
        let mut found = Vec::new();
        for (used, imports) in &self.sites {
            let Use::Entry {
                identity,
                origin: Some(_),
                ..
            } = used
            else {
                continue;
            };
            for binding in DoorInventory::bindings(&self.bindings, identity)
                .iter()
                .filter(|binding| binding.exposed && binding.name == name)
            {
                found.extend(
                    imports
                        .iter()
                        .map(|import| (import, binding.module.as_str())),
                );
            }
        }
        found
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

    pub(crate) fn project(&self, facts: &Facts, output: &mut Vec<Import>) -> Vec<Range<usize>> {
        let packages: HashMap<&str, &str> = facts
            .files
            .iter()
            .map(|file| (file.module.as_str(), file.package.as_str()))
            .collect();
        let reexports = ReexportIndex::of(facts);
        let for_graph =
            |mut import: Import, is_entry: bool, publications: &HashSet<(&str, &str)>| {
                if let Some(package) = packages.get(import.source_module()) {
                    import.source_package = (*package).to_owned();
                }
                if let Some(package) = packages.get(import.target_module()) {
                    import.target_package = (*package).to_owned();
                }
                if is_entry && reexports.marks_reexport(&import, publications) {
                    import.reexport = true;
                }
                import
            };
        self.configurations
            .iter()
            .map(|config| {
                let publications = publication_sites(config);
                let start = output.len();
                output.extend(
                    config
                        .sites()
                        .filter(|(used, _)| is_door(used))
                        .flat_map(|(used, imports)| {
                            let is_entry = matches!(used, Use::Entry { .. });
                            imports
                                .iter()
                                .cloned()
                                .map(move |import| (import, is_entry))
                        })
                        .map(|(import, is_entry)| for_graph(import, is_entry, &publications)),
                );
                start..output.len()
            })
            .collect()
    }

    pub(crate) fn named_uses(&self) -> Vec<(&Import, &Binding, Option<&str>, bool)> {
        self.configurations()
            .flat_map(|(bindings, sites)| {
                let unique = Self::unique_binding(bindings);
                sites
                    .flat_map(|(used, imports)| site_uses(used, imports, bindings, &unique))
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
    pub fn possible_reexport_names(&self, name: &str) -> Vec<(&Import, &str)> {
        self.configurations
            .iter()
            .flat_map(|config| config.possible_reexport_names(name))
            .collect()
    }

    pub(crate) fn read(facts: &WrittenSites) -> Self {
        // An older or mixed observation at the same site keeps the binding open in either order.
        let open: HashSet<_> = facts
            .configurations
            .iter()
            .flat_map(|config| &config.sites)
            .filter(|site| site.used == Use::Unresolved(UnresolvedCause::GenericOrVirtual))
            .map(|site| (&site.source, &site.evidence, &site.identity))
            .collect();
        let use_at = |site: &Site| {
            if matches!(
                site.used,
                Use::Unresolved(
                    UnresolvedCause::BoundCallback
                        | UnresolvedCause::WindowedCallback
                        | UnresolvedCause::WindowedField
                )
            ) && open.contains(&(&site.source, &site.evidence, &site.identity))
            {
                Use::Unresolved(UnresolvedCause::GenericOrVirtual)
            } else {
                site.used.clone()
            }
        };
        let configurations: Vec<_> = facts
            .configurations
            .iter()
            .map(|config| {
                let sites = config
                    .sites
                    .iter()
                    .map(|site| (use_at(site), imports(site)))
                    .collect();
                let mut bindings = config.bindings.clone();
                bindings.sort_by(|a, b| a.identity.cmp(&b.identity));
                Configuration {
                    name: config.name.clone(),
                    bindings,
                    sites,
                }
            })
            .collect();
        let complete = facts.complete;
        let unavailable = facts.unavailable;
        Self {
            publications: Publications::read(&configurations, complete && unavailable.is_none()),
            complete,
            unavailable,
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

/// Deterministic lookup of re-export sites from `Section::Imports` (`ImportFact::Reexport`) and
/// `facts.evidence`. When a line or span also contains a non-reexport import for the same pair,
/// the match fails closed so a semantic dependency is never mistaken for a facade re-export.
struct ReexportIndex<'a> {
    evidence_loc: HashMap<&'a str, (&'a str, i64)>,
    reexport_evds: HashSet<(&'a str, &'a str)>,
    non_reexport_evds: HashSet<(&'a str, &'a str)>,
    reexport_lines: HashSet<(&'a str, &'a str, &'a str, i64)>,
    non_reexport_lines: HashSet<(&'a str, &'a str, &'a str, i64)>,
}

impl<'a> ReexportIndex<'a> {
    fn of(facts: &'a Facts) -> Self {
        let mut evidence_span: HashMap<&'a str, (&'a str, i64, i64)> = HashMap::new();
        let mut evidence_loc: HashMap<&'a str, (&'a str, i64)> = HashMap::new();
        for evd in &facts.evidence {
            evidence_span.insert(
                evd.id.as_str(),
                (evd.file.as_str(), evd.line, evd.end_line.max(evd.line)),
            );
            evidence_loc.insert(evd.id.as_str(), (evd.file.as_str(), evd.line));
        }
        let mut index = Self {
            evidence_loc,
            reexport_evds: HashSet::new(),
            non_reexport_evds: HashSet::new(),
            reexport_lines: HashSet::new(),
            non_reexport_lines: HashSet::new(),
        };
        let records = facts.sections.iter().flat_map(|section| match section {
            Section::Imports(records) => records.as_slice(),
            _ => &[],
        });
        for record in records {
            index.record(record, &evidence_span);
        }
        index
    }

    fn record(
        &mut self,
        record: &'a archkeel_facts::Record<ImportFact>,
        evidence_span: &HashMap<&'a str, (&'a str, i64, i64)>,
    ) {
        let data = record.payload().data();
        let is_reexport = matches!(record.payload(), ImportFact::Reexport(_)) || data.reexport;
        let source = data.source_module.as_str();
        let target = data.target_module.as_str();
        let (evds, lines) = if is_reexport {
            (&mut self.reexport_evds, &mut self.reexport_lines)
        } else {
            (&mut self.non_reexport_evds, &mut self.non_reexport_lines)
        };
        for evd_id in &record.evidence_ids {
            let id = evd_id.as_str();
            evds.insert((source, id));
            if let Some(&(file, start, end)) = evidence_span.get(id) {
                lines.extend((start..=end).map(|line| (source, target, file, line)));
            }
        }
    }

    fn marks_reexport(&self, import: &Import, publications: &HashSet<(&str, &str)>) -> bool {
        let Some(evd_id) = import.evidence.first().map(String::as_str) else {
            return false;
        };
        let source = import.source_module();
        let target = import.target_module();
        if publications.contains(&(source, evd_id)) {
            return true;
        }
        if self.reexport_evds.contains(&(source, evd_id))
            && !self.non_reexport_evds.contains(&(source, evd_id))
        {
            return true;
        }
        self.evidence_loc.get(evd_id).is_some_and(|&(file, line)| {
            let key = (source, target, file, line);
            self.reexport_lines.contains(&key) && !self.non_reexport_lines.contains(&key)
        })
    }
}

fn publication_sites(config: &Configuration) -> HashSet<(&str, &str)> {
    config
        .sites()
        .filter(|(used, _)| matches!(used, Use::Publication { .. }))
        .flat_map(|(_, imports)| imports.iter())
        .filter_map(|import| Some((import.source_module(), import.evidence.first()?.as_str())))
        .collect()
}

impl DoorInventory {
    pub(crate) fn unique_binding(bindings: &[Binding]) -> impl Fn(&Binding) -> bool + '_ {
        let mut bound = BTreeMap::new();
        for entry in bindings {
            let identity = entry.identity.as_str();
            bound
                .entry((entry.module.as_str(), entry.name.as_str()))
                .and_modify(|known: &mut Option<&str>| {
                    *known = known.filter(|old| *old == identity)
                })
                .or_insert(Some(identity));
        }
        move |binding| {
            bound.get(&(binding.module.as_str(), binding.name.as_str()))
                == Some(&Some(binding.identity.as_str()))
        }
    }

    pub(crate) fn bindings<'m>(bound: &'m [Binding], identity: &str) -> &'m [Binding] {
        let start = bound.partition_point(|entry| entry.identity.as_str() < identity);
        let end = bound.partition_point(|entry| entry.identity.as_str() <= identity);
        bound.get(start..end).unwrap_or_default()
    }
}

type Found<'a> = (&'a Import, &'a Binding, Option<&'a str>, bool);

fn site_uses<'a>(
    used: &'a Use,
    imports: &'a [Import],
    bound: &'a [Binding],
    unique: &impl Fn(&Binding) -> bool,
) -> Vec<Found<'a>> {
    let Some(identity) = used_identity(used) else {
        return Vec::new();
    };
    let facade = match used {
        Use::Operation { facade, .. } => facade.as_deref(),
        _ => None,
    };
    let operation = matches!(used, Use::Operation { .. });
    DoorInventory::bindings(bound, identity)
        .iter()
        .filter(|binding| unique(binding) && names_binding(used, binding))
        .flat_map(|binding| {
            imports
                .iter()
                .filter(|import| reaches(used, import))
                .map(move |import| (import, binding, facade, operation))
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

fn names_binding(used: &Use, binding: &Binding) -> bool {
    match used {
        Use::Entry {
            module,
            name: Some(name),
            ..
        } => binding.module == *module && binding.name == *name,
        Use::Operation { .. } => true,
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
            origin_part: None,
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
            naming: crate::imports::Naming::one_form(),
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
#[path = "../../tests/unit/graph/written_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/unit/graph/platform_coverage_tests.rs"]
mod platform_coverage_tests;
