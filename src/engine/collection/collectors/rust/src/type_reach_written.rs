// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decode the written sites of each verified compiler configuration.

use std::collections::{BTreeMap, BTreeSet};

use crate::attrs::gate_needs_test;
use crate::modules::Index;
use crate::site::Site;
use crate::type_reach_macros::MacroCalls;
use archkeel_facts::door::{
    Binding, Configuration, PlatformGap, SourceTarget, UnresolvedCause, Use,
};
use archkeel_facts::envelope::Evidence;
use archkeel_facts::ids::FactId;
use archkeel_facts::type_shape::Unproven;
use serde::Deserialize;
use serde_json::Value;

#[path = "type_reach_site.rs"]
mod site;
use site::{indexed_name, read_use};

#[derive(Default)]
pub(crate) struct Written {
    modules: BTreeMap<String, ModuleBindings>,
    sites: BTreeSet<WrittenSite>,
    unlocated: BTreeSet<(String, String, u64)>,
    gates: BTreeMap<GateKey, Gate>,
    pub(crate) macro_calls: MacroCalls,
    pub(crate) signature_types: Vec<TypeReceipt>,
    pub(crate) unrecognized_record: bool,
}

#[derive(Deserialize, PartialEq, Eq)]
pub(crate) struct TypeReceipt {
    pub(crate) module: String,
    pub(crate) at: TypeLocation,
    #[serde(rename = "type")]
    pub(crate) shape: CompilerShape,
    pub(crate) error_index: Option<u8>,
}

pub(crate) type TypeLocation = (String, i64, i64);

pub(crate) struct Declaration {
    pub(crate) id: FactId,
    pub(crate) type_name: Option<String>,
}

pub(crate) type Definitions = BTreeMap<(String, TypeLocation), Option<Declaration>>;

pub(crate) fn declaration<'a>(
    definitions: &'a Definitions,
    index: &Index<'_>,
    owner: &str,
    at: &TypeLocation,
) -> Result<&'a Declaration, Unproven> {
    index
        .compiler_owner(owner, &at.0)
        .and_then(|module| definitions.get(&(module, at.clone())))
        .ok_or(Unproven::MissingDefinition)?
        .as_ref()
        .ok_or(Unproven::NotSole)
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub(crate) enum CompilerShape {
    Applied {
        text: String,
        head: CompilerName,
        args: Vec<Self>,
    },
    Named(CompilerName),
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct CompilerName {
    pub(crate) text: String,
    pub(crate) binding: CompilerBinding,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(tag = "binding", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum CompilerBinding {
    Source { module: String, at: TypeLocation },
    Imported { target: String },
    Builtin { target: String },
    Unproven { cause: Unproven },
}

/// Where a cfg-gated item is written: file, then the start and end as line and column.
#[derive(PartialEq, Eq, PartialOrd, Ord, Clone)]
struct GateKey {
    file: String,
    line: i64,
    column: i64,
    end_line: i64,
    end_column: i64,
}

/// What the compiler parser found at a gated item, and whether some unit of this configuration built it.
struct Gate {
    platform: bool,
    test: bool,
    cfg: String,
    built: bool,
    members: BTreeSet<Option<String>>,
}

impl Gate {
    fn merge(&mut self, other: &Self) {
        self.built |= other.built;
        if self.cfg != other.cfg {
            self.members.insert(None);
        }
        self.members.extend(other.members.iter().cloned());
    }

    fn outside_production(&self, test_features: &BTreeMap<String, BTreeSet<String>>) -> bool {
        self.members.iter().all(|member| {
            member
                .as_ref()
                .and_then(|dir| test_features.get(dir))
                .is_some_and(|features| gate_needs_test(&self.cfg, features))
        })
    }
}

#[derive(PartialEq, Eq)]
struct ModuleBindings {
    module: String,
    file: String,
    entries: Vec<ModuleEntry>,
}

#[derive(Debug, PartialEq, Eq)]
struct ModuleEntry {
    name: String,
    identity: String,
    exposed: bool,
    original: String,
    reexport: bool,
    publication: Option<(String, TypeLocation)>,
}

fn read_bindings(value: &Value, names: &[String]) -> Option<Vec<ModuleEntry>> {
    value
        .as_array()?
        .iter()
        .map(|entry| {
            let [name, identity, exposed, original, reexport, publication] =
                entry.as_array()?.as_slice()
            else {
                return None;
            };
            let reexport = reexport.as_bool()?;
            if !reexport && !publication.is_null() {
                return None;
            }
            Some(ModuleEntry {
                name: indexed_name(name, names)?,
                identity: indexed_name(identity, names)?,
                exposed: exposed.as_bool()?,
                original: indexed_name(original, names)?,
                reexport,
                publication: serde_json::from_value(publication.clone()).ok()?,
            })
        })
        .collect()
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct WrittenSite {
    module: String,
    file: String,
    line: i64,
    column: i64,
    end_line: i64,
    target_kind: Option<SourceTarget>,
    used: Use,
    callback: Option<archkeel_facts::data::RuntimeSite>,
}

impl Written {
    pub(crate) fn has_modules(&self) -> bool {
        !self.modules.is_empty()
    }

    pub(crate) fn read(
        &mut self,
        kind: &str,
        record: &Value,
        names: &[String],
        target_kind: Option<SourceTarget>,
        member: Option<&str>,
    ) -> Option<()> {
        let field = |key| indexed_name(record.get(key)?, names);
        match kind {
            "door_bindings" => {
                let binding = ModuleBindings {
                    module: field("m")?,
                    file: field("file")?,
                    entries: read_bindings(record.get("bindings")?, names)?,
                };
                let key = field("key")?;
                if self
                    .modules
                    .get(&key)
                    .is_some_and(|earlier| earlier != &binding)
                {
                    return None;
                }
                self.modules.insert(key, binding);
            }
            "door_site" => {
                let read = |key| record.get(key)?.as_i64();
                let used = read_use(record.get("site")?, record.get("cause"), names)?;
                let file = field("file")?;
                let (used, callback) = site::read_callback(used, record, names, &file);
                self.sites.insert(WrittenSite {
                    module: field("from")?,
                    file,
                    line: read("line")?,
                    column: read("col")?,
                    end_line: read("end_line")?,
                    target_kind,
                    used,
                    callback,
                });
            }
            "cfg_gate" => {
                let read = |key| record.get(key)?.as_i64();
                let flag = |key| record.get(key)?.as_bool();
                let key = GateKey {
                    file: field("file")?,
                    line: read("line")?,
                    column: read("col")?,
                    end_line: read("end_line")?,
                    end_column: read("end_col")?,
                };
                let gate = Gate {
                    platform: flag("platform")?,
                    test: flag("test")?,
                    cfg: field("cfg")?,
                    built: flag("built")?,
                    members: BTreeSet::from([member.map(str::to_owned)]),
                };
                self.gates
                    .entry(key)
                    .and_modify(|known| known.merge(&gate))
                    .or_insert(gate);
            }
            "door_unlocated" => {
                self.unlocated.insert((
                    field("from")?,
                    field("owner")?,
                    record.get("ordinal")?.as_u64()?,
                ));
            }
            _ => return None,
        }
        Some(())
    }

    /// Only a compiler-built platform item can settle the syntax scan's host gate.
    pub(crate) fn built_platform(&self) -> impl Iterator<Item = (String, i64, i64)> + '_ {
        self.gates
            .iter()
            .filter(|(_, gate)| gate.built && gate.platform)
            .map(|(key, _)| (key.file.clone(), key.line, key.column))
    }

    /// The gated items that no configuration builds, from the parser of the compiler (AD-2406). Test code is
    /// outside the scope. Platform items are listed. Each other item is a hold: file, first line, first column,
    /// last line and the condition.
    #[allow(clippy::type_complexity)]
    pub(crate) fn unbuilt(
        all: &[Written],
        test_features: &BTreeMap<String, BTreeSet<String>>,
    ) -> (
        Vec<(PlatformGap, i64)>,
        Vec<(String, i64, i64, i64, String)>,
    ) {
        let mut seen: BTreeMap<&GateKey, Vec<&Gate>> = BTreeMap::new();
        for (key, gate) in all.iter().flat_map(|written| &written.gates) {
            seen.entry(key).or_default().push(gate);
        }
        let (mut platform, mut other) = (Vec::new(), Vec::new());
        for (key, gates) in seen {
            let Some(gate) = gates.first() else {
                continue;
            };
            if gates.iter().any(|gate| gate.built)
                || gates
                    .iter()
                    .all(|gate| gate.test || gate.outside_production(test_features))
            {
                continue;
            }
            if gate.platform {
                platform.push((
                    PlatformGap {
                        file: key.file.clone(),
                        line: key.line,
                        cfg: gate.cfg.clone(),
                    },
                    key.column,
                ));
            } else {
                let at = (key.file.clone(), key.line, key.column, key.end_line);
                other.push((at.0, at.1, at.2, at.3, gate.cfg.clone()));
            }
        }
        (platform, other)
    }

    pub(crate) fn resolve(
        &self,
        configuration: &str,
        selected: &BTreeSet<&str>,
        index: &Index<'_>,
        evidence: &mut BTreeMap<String, Evidence>,
        gaps: &mut BTreeMap<String, archkeel_facts::Record<archkeel_facts::GapFact>>,
        definitions: &Definitions,
    ) -> (Configuration, bool) {
        let mut output = Configuration {
            name: configuration.to_owned(),
            ..Configuration::default()
        };
        let mut modules = BTreeMap::new();
        let publication = |entry: &ModuleEntry| {
            let (owner, at) = entry
                .publication
                .as_ref()
                .ok_or(Unproven::MissingDefinition)?;
            declaration(definitions, index, owner, at).map(|item| item.id.clone())
        };
        let mut complete = !self.unrecognized_record;
        for (key, inventory) in &self.modules {
            if !selected.contains(inventory.file.as_str()) {
                continue;
            }
            let Some(module) = index.compiler_owner(&inventory.module, &inventory.file) else {
                complete = false;
                continue;
            };
            for entry in &inventory.entries {
                output.bindings.push(Binding {
                    module: module.clone(),
                    name: entry.name.clone(),
                    identity: entry.identity.clone(),
                    exposed: entry.exposed,
                    original_identity: Some(entry.original.clone()),
                    reexport_definition: entry.reexport.then(|| publication(entry)),
                });
            }
            modules.insert(key.as_str(), module);
        }
        // A site without a span is a measured gap of its module: one row, held only for the rules that
        // read that module. It never makes the whole inventory incomplete.
        for (key, owner, ordinal) in &self.unlocated {
            let Some(inventory) = self.modules.get(key) else {
                complete = false;
                continue;
            };
            if !selected.contains(inventory.file.as_str()) {
                continue;
            }
            let Some(source) = modules.get(key.as_str()) else {
                complete = false;
                continue;
            };
            output.sites.push(archkeel_facts::door::Site {
                source: source.clone(),
                target_kind: None,
                other_crate: false,
                evidence: Site {
                    line: 1,
                    end_line: 1,
                    ..Site::default()
                }
                .cite(&inventory.file, evidence),
                identity: Some(format!("{owner}:{ordinal}")),
                used: Use::Unresolved(UnresolvedCause::UnlocatedSpan),
            });
        }

        for site in &self.sites {
            if !selected.contains(site.file.as_str()) {
                continue;
            }
            let Some(source) = modules.get(site.module.as_str()) else {
                complete = false;
                continue;
            };
            let used = bind(&site.used, &modules)
                .unwrap_or(Use::Unresolved(UnresolvedCause::MissingModuleBinding));
            let evidence = Site {
                line: site.line,
                column: site.column,
                end_line: site.end_line,
                excerpt: String::new(),
            }
            .cite(&site.file, evidence);
            let used = site::observe(used, site.callback.as_ref(), source, &evidence, gaps);
            output.sites.push(archkeel_facts::door::Site {
                source: source.clone(),
                target_kind: site.target_kind,
                other_crate: false,
                evidence,
                identity: None,
                used,
            });
        }
        output.bindings.sort_unstable();
        output.bindings.dedup();
        output.sites.sort_unstable();
        output.sites.dedup();
        (output, complete && !modules.is_empty())
    }
}

fn bind(used: &Use, modules: &BTreeMap<&str, String>) -> Option<Use> {
    let lookup = |key: &String| modules.get(key.as_str()).cloned();
    Some(match used {
        Use::Entry {
            module,
            name,
            identity,
            prefix,
            origin,
            member,
        } => Use::Entry {
            module: lookup(module)?,
            name: name.clone(),
            identity: identity.clone(),
            prefix: *prefix,
            member: member.clone(),
            origin: match origin {
                Some((module, name)) => Some((lookup(module)?, name.clone())),
                None => None,
            },
        },
        Use::Operation {
            module,
            facade,
            name,
            owner,
            callable,
            member,
            field,
            field_public,
            implementation,
            nominal,
        } => Use::Operation {
            module: match module {
                Some(key) => Some(lookup(key)?),
                None => None,
            },
            facade: match facade {
                Some(key) => Some(lookup(key)?),
                None => None,
            },
            name: name.clone(),
            owner: owner.clone(),
            callable: callable.clone(),
            member: member.clone(),
            field: *field,
            field_public: *field_public,
            nominal: *nominal,
            implementation: match implementation {
                Some(key) => Some(lookup(key)?),
                None => None,
            },
        },
        Use::External { .. } | Use::Unresolved(_) | Use::Publication { .. } => used.clone(),
    })
}

#[cfg(test)]
#[path = "../tests/unit/type_reach_written_tests.rs"]
mod tests;
