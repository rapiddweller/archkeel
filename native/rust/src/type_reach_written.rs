// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decode the written sites of each verified compiler configuration.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::door::{Binding, Configuration, Use};
use serde_json::Value;

#[derive(Default)]
pub(crate) struct Written {
    modules: BTreeMap<String, ModuleBindings>,
    sites: BTreeSet<WrittenSite>,
    unlocated: BTreeSet<String>,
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
    used: Use,
}

impl Written {
    pub(crate) fn read(&mut self, kind: &str, record: &Value, names: &[String]) -> Option<()> {
        let text = |value: &Value| names.get(usize::try_from(value.as_u64()?).ok()?).cloned();
        let field = |key| text(record.get(key)?);
        match kind {
            "door_bindings" => {
                let binding = ModuleBindings {
                    module: field("m")?,
                    file: field("file")?,
                    entries: read_bindings(record.get("bindings")?, text)?,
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
                self.sites.insert(WrittenSite {
                    module: field("from")?,
                    file: field("file")?,
                    line: read("line")?,
                    column: read("col")?,
                    end_line: read("end_line")?,
                    used: read_use(record.get("site")?, text)?,
                });
            }
            "door_unlocated" => {
                self.unlocated.insert(field("from")?);
            }
            _ => return None,
        }
        Some(())
    }

    pub(crate) fn resolve(
        &self,
        configuration: &str,
        selected: &BTreeSet<&str>,
        owner: impl Fn(&str, &str) -> Option<String>,
        mut cite: impl FnMut(&str, i64, i64, i64) -> String,
    ) -> (Configuration, bool) {
        let mut output = Configuration {
            name: configuration.to_owned(),
            ..Configuration::default()
        };
        let mut modules = BTreeMap::new();
        let mut complete = !self.modules.is_empty();
        for (key, inventory) in &self.modules {
            if !selected.contains(inventory.file.as_str()) {
                continue;
            }
            let Some(module) = owner(&inventory.module, &inventory.file) else {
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
        complete &= self
            .unlocated
            .iter()
            .all(|source| !modules.contains_key(source.as_str()));

        for site in &self.sites {
            if !selected.contains(site.file.as_str()) {
                continue;
            }
            let Some(source) = modules.get(site.module.as_str()) else {
                complete = false;
                continue;
            };
            let used = bind(&site.used, &modules).unwrap_or(Use::Unresolved);
            let evidence = cite(&site.file, site.line, site.column, site.end_line);
            output.sites.push(archkeel_facts::door::Site {
                source: source.clone(),
                evidence,
                used,
            });
        }
        output.bindings.sort_unstable();
        output.bindings.dedup();
        output.sites.sort_unstable();
        output.sites.dedup();
        (output, complete)
    }
}

fn read_bindings(
    value: &Value,
    text: impl Fn(&Value) -> Option<String>,
) -> Option<Vec<(String, String, bool)>> {
    value
        .as_array()?
        .iter()
        .map(|entry| {
            let [name, identity, exposed] = entry.as_array()?.as_slice() else {
                return None;
            };
            Some((text(name)?, text(identity)?, exposed.as_bool()?))
        })
        .collect()
}

fn read_use(value: &Value, text: impl Fn(&Value) -> Option<String>) -> Option<Use> {
    if value.is_null() {
        return Some(Use::Unresolved);
    }
    let optional = |value: &Value| {
        if value.is_null() {
            Some(None)
        } else {
            Some(Some(text(value)?))
        }
    };
    match value.as_array()?.as_slice() {
        [tag, _, module, name, identity, prefix] if tag.as_u64() == Some(0) => Some(Use::Entry {
            module: text(module)?,
            name: optional(name)?,
            identity: text(identity)?,
            prefix: prefix.as_bool()?,
        }),
        [tag, _, module, name, owner, callable, external, nominal, facade, implementation]
            if tag.as_u64() == Some(1) =>
        {
            let (module, facade) = if external.as_bool()? {
                (None, None)
            } else {
                (Some(text(module)?), Some(text(facade)?))
            };
            let implementation = if implementation.is_null() {
                None
            } else {
                let [_, key] = implementation.as_array()?.as_slice() else {
                    return None;
                };
                Some(text(key)?)
            };
            Some(Use::Operation {
                module,
                facade,
                name: text(name)?,
                owner: optional(owner)?,
                callable: text(callable)?,
                nominal: nominal.as_bool()?,
                implementation,
            })
        }
        [tag, name] if tag.as_u64() == Some(2) => Some(Use::Publication { name: text(name)? }),
        _ => None,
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
        } => Use::Entry {
            module: lookup(module)?,
            name: name.clone(),
            identity: identity.clone(),
            prefix: *prefix,
        },
        Use::Operation {
            module,
            facade,
            name,
            owner,
            callable,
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
            nominal: *nominal,
            implementation: match implementation {
                Some(key) => Some(lookup(key)?),
                None => None,
            },
        },
        Use::Unresolved => Use::Unresolved,
        Use::Publication { name } => Use::Publication { name: name.clone() },
    })
}
