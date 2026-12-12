// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decode the written sites of each verified compiler configuration.

use std::collections::{BTreeMap, BTreeSet};

use crate::modules::Index;
use crate::site::Site;
use archkeel_facts::door::{
    Binding, Configuration, PlatformGap, SourceTarget, UnresolvedCause, Use,
};
use archkeel_facts::envelope::Evidence;
use archkeel_facts::type_shape::Unproven;
use serde::Deserialize;
use serde_json::Value;

#[derive(Default)]
pub(crate) struct Written {
    modules: BTreeMap<String, ModuleBindings>,
    sites: BTreeSet<WrittenSite>,
    unlocated: BTreeSet<(String, String, u64)>,
    gates: BTreeMap<GateKey, Gate>,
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

#[derive(Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub(crate) enum CompilerShape {
    Applied {
        text: String,
        head: Box<Self>,
        args: Vec<Self>,
    },
    Named {
        text: String,
        binding: CompilerBinding,
    },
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
}

#[derive(PartialEq, Eq)]
struct ModuleBindings {
    module: String,
    file: String,
    entries: Vec<(String, String, bool)>,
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
                self.sites.insert(WrittenSite {
                    module: field("from")?,
                    file: field("file")?,
                    line: read("line")?,
                    column: read("col")?,
                    end_line: read("end_line")?,
                    target_kind,
                    used: callback_binding(used, record),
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
                };
                self.gates
                    .entry(key)
                    .and_modify(|known| known.built |= gate.built)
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
    ) -> (
        Vec<(PlatformGap, i64)>,
        Vec<(String, i64, i64, i64, String)>,
    ) {
        let mut seen: BTreeMap<&GateKey, (&Gate, bool)> = BTreeMap::new();
        for gate in all.iter().flat_map(|written| written.gates.iter()) {
            let known = seen.entry(gate.0).or_insert((gate.1, false));
            known.1 |= gate.1.built;
        }
        let (mut platform, mut other) = (Vec::new(), Vec::new());
        for (key, (gate, built)) in seen {
            if built || gate.test {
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
    ) -> (Configuration, bool) {
        let mut output = Configuration {
            name: configuration.to_owned(),
            ..Configuration::default()
        };
        let mut modules = BTreeMap::new();
        let mut complete = !self.unrecognized_record;
        for (key, inventory) in &self.modules {
            if !selected.contains(inventory.file.as_str()) {
                continue;
            }
            let Some(module) = index.compiler_owner(&inventory.module, &inventory.file) else {
                complete = false;
                continue;
            };
            for (name, identity, exposed) in &inventory.entries {
                output.bindings.push(Binding {
                    module: module.clone(),
                    name: name.clone(),
                    identity: identity.clone(),
                    exposed: *exposed,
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

fn indexed_name(value: &Value, names: &[String]) -> Option<String> {
    names.get(usize::try_from(value.as_u64()?).ok()?).cloned()
}

fn read_bindings(value: &Value, names: &[String]) -> Option<Vec<(String, String, bool)>> {
    value
        .as_array()?
        .iter()
        .map(|entry| {
            let [name, identity, exposed] = entry.as_array()?.as_slice() else {
                return None;
            };
            Some((
                indexed_name(name, names)?,
                indexed_name(identity, names)?,
                exposed.as_bool()?,
            ))
        })
        .collect()
}

fn callback_binding(used: Use, record: &Value) -> Use {
    match (used, record.get("bound_callback")) {
        (Use::Unresolved(UnresolvedCause::GenericOrVirtual), Some(Value::Bool(true))) => {
            Use::Unresolved(UnresolvedCause::BoundCallback)
        }
        (used, _) => used,
    }
}

fn read_unresolved(cause: Option<&Value>, names: &[String]) -> Option<Use> {
    let cause = match cause {
        Some(Value::String(cause)) => UnresolvedCause::parse(cause)?,
        Some(cause) => UnresolvedCause::parse(&indexed_name(cause, names)?)?,
        None => UnresolvedCause::Unavailable,
    };
    Some(Use::Unresolved(cause))
}

fn read_optional(value: &Value, names: &[String]) -> Option<Option<String>> {
    if value.is_null() {
        Some(None)
    } else {
        Some(Some(indexed_name(value, names)?))
    }
}

fn read_optional_pair(value: &Value, names: &[String]) -> Option<Option<(String, String)>> {
    if value.is_null() {
        return Some(None);
    }
    let [left, right] = value.as_array()?.as_slice() else {
        return None;
    };
    Some(Some((
        indexed_name(left, names)?,
        indexed_name(right, names)?,
    )))
}

fn read_use(value: &Value, cause: Option<&Value>, names: &[String]) -> Option<Use> {
    if value.is_null() {
        return read_unresolved(cause, names);
    }
    match value.as_array()?.as_slice() {
        [tag, _, module, name, identity, prefix, origin @ ..] if tag.as_u64() == Some(0) => {
            Some(Use::Entry {
                module: indexed_name(module, names)?,
                name: read_optional(name, names)?,
                identity: indexed_name(identity, names)?,
                prefix: prefix.as_bool()?,
                origin: match origin {
                    [] => None,
                    [value] => read_optional_pair(value, names)?,
                    _ => return None,
                },
            })
        }
        [tag, fields @ ..] if tag.as_u64() == Some(1) => read_operation(fields, names),
        [tag, name] if tag.as_u64() == Some(2) => Some(Use::Publication {
            name: indexed_name(name, names)?,
        }),
        [tag, krate, identity, path @ ..] if tag.as_u64() == Some(3) => Some(Use::External {
            krate: indexed_name(krate, names)?,
            identity: indexed_name(identity, names)?,
            macro_path: match path {
                [] => None,
                [path] => Some(indexed_name(path, names)?),
                _ => return None,
            },
        }),
        _ => None,
    }
}

fn read_operation(fields: &[Value], names: &[String]) -> Option<Use> {
    let [_, module, name, owner, callable, external, nominal, facade, implementation, member] =
        fields
    else {
        return None;
    };
    let (module, facade) = if external.as_bool()? {
        (None, None)
    } else {
        // Older producers put the owner's crate root here, which proves no written route.
        let facade = match facade.as_array() {
            Some(values) => {
                let [route] = values.as_slice() else {
                    return None;
                };
                Some(indexed_name(route, names)?)
            }
            None if facade.is_null() || facade.is_u64() => None,
            None => return None,
        };
        (Some(indexed_name(module, names)?), facade)
    };
    Some(Use::Operation {
        module,
        facade,
        name: indexed_name(name, names)?,
        owner: read_optional(owner, names)?,
        callable: indexed_name(callable, names)?,
        member: read_optional(member, names)?,
        nominal: nominal.as_bool()?,
        implementation: read_optional_pair(implementation, names)?.map(|(_, key)| key),
    })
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
        } => Use::Entry {
            module: lookup(module)?,
            name: name.clone(),
            identity: identity.clone(),
            prefix: *prefix,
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
            implementation,
            nominal,
        } => Use::Operation {
            module: match module {
                Some(key) => Some(lookup(key)?),
                None => None,
            },
            facade: facade.as_ref().and_then(lookup),
            name: name.clone(),
            owner: owner.clone(),
            callable: callable.clone(),
            member: member.clone(),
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
#[path = "type_reach_written_tests.rs"]
mod tests;
