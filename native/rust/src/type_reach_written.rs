// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decode the written sites of each verified compiler configuration.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::door::{Binding, Configuration, PlatformGap, UnresolvedCause, Use};
use serde_json::Value;

#[derive(Default)]
pub(crate) struct Written {
    modules: BTreeMap<String, ModuleBindings>,
    sites: BTreeSet<WrittenSite>,
    unlocated: BTreeSet<(String, String, u64)>,
    gates: BTreeMap<GateKey, Gate>,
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
    used: Use,
}

impl Written {
    pub(crate) fn has_modules(&self) -> bool {
        !self.modules.is_empty()
    }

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
                    used: read_use(record.get("site")?, record.get("cause"), text)?,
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

    /// The gated items that no configuration builds, from the parser of the compiler (AD-2406). Test code is
    /// outside the scope. Platform items are listed. Each other item is a hold: file, first line, first column,
    /// last line and the condition.
    #[allow(clippy::type_complexity)]
    pub(crate) fn unbuilt(
        all: &[Written],
    ) -> (Vec<PlatformGap>, Vec<(String, i64, i64, i64, String)>) {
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
                platform.push(PlatformGap {
                    file: key.file.clone(),
                    line: key.line,
                    cfg: gate.cfg.clone(),
                });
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
        owner: impl Fn(&str, &str) -> Option<String>,
        mut cite: impl FnMut(&str, i64, i64, i64) -> String,
    ) -> (Configuration, bool) {
        let mut output = Configuration {
            name: configuration.to_owned(),
            ..Configuration::default()
        };
        let mut modules = BTreeMap::new();
        let mut complete = self.has_modules();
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
                evidence: cite(&inventory.file, 1, 0, 1),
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
            let evidence = cite(&site.file, site.line, site.column, site.end_line);
            output.sites.push(archkeel_facts::door::Site {
                source: source.clone(),
                evidence,
                identity: None,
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

fn read_unresolved(cause: Option<&Value>, text: &impl Fn(&Value) -> Option<String>) -> Option<Use> {
    let cause = match cause {
        Some(Value::String(cause)) => UnresolvedCause::parse(cause)?,
        Some(cause) => UnresolvedCause::parse(&text(cause)?)?,
        None => UnresolvedCause::Unavailable,
    };
    Some(Use::Unresolved(cause))
}

fn read_optional(
    value: &Value,
    text: &impl Fn(&Value) -> Option<String>,
) -> Option<Option<String>> {
    if value.is_null() {
        Some(None)
    } else {
        Some(Some(text(value)?))
    }
}

fn read_optional_pair(
    value: &Value,
    text: &impl Fn(&Value) -> Option<String>,
) -> Option<Option<(String, String)>> {
    if value.is_null() {
        return Some(None);
    }
    let [left, right] = value.as_array()?.as_slice() else {
        return None;
    };
    Some(Some((text(left)?, text(right)?)))
}

fn read_use(
    value: &Value,
    cause: Option<&Value>,
    text: impl Fn(&Value) -> Option<String>,
) -> Option<Use> {
    if value.is_null() {
        return read_unresolved(cause, &text);
    }
    match value.as_array()?.as_slice() {
        [tag, _, module, name, identity, prefix, origin @ ..] if tag.as_u64() == Some(0) => {
            Some(Use::Entry {
                module: text(module)?,
                name: read_optional(name, &text)?,
                identity: text(identity)?,
                prefix: prefix.as_bool()?,
                origin: match origin {
                    [] => None,
                    [value] => read_optional_pair(value, &text)?,
                    _ => return None,
                },
            })
        }
        [tag, fields @ ..] if tag.as_u64() == Some(1) => read_operation(fields, &text),
        [tag, name] if tag.as_u64() == Some(2) => Some(Use::Publication { name: text(name)? }),
        [tag, krate, identity, path @ ..] if tag.as_u64() == Some(3) => Some(Use::External {
            krate: text(krate)?,
            identity: text(identity)?,
            macro_path: match path {
                [] => None,
                [path] => Some(text(path)?),
                _ => return None,
            },
        }),
        _ => None,
    }
}

fn read_operation(fields: &[Value], text: &impl Fn(&Value) -> Option<String>) -> Option<Use> {
    let [_, module, name, owner, callable, external, nominal, facade, implementation] = fields
    else {
        return None;
    };
    let (module, facade) = if external.as_bool()? {
        (None, None)
    } else {
        (Some(text(module)?), Some(text(facade)?))
    };
    Some(Use::Operation {
        module,
        facade,
        name: text(name)?,
        owner: read_optional(owner, text)?,
        callable: text(callable)?,
        nominal: nominal.as_bool()?,
        implementation: read_optional_pair(implementation, text)?.map(|(_, key)| key),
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
            origin: origin
                .as_ref()
                .and_then(|(module, name)| Some((lookup(module)?, name.clone()))),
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
        Use::External { .. } | Use::Unresolved(_) | Use::Publication { .. } => used.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unresolved_site_keeps_its_typed_cause() {
        let names = vec!["module-key".into(), "module".into(), "file.rs".into()];
        let mut written = Written::default();
        written
            .read(
                "door_bindings",
                &json!({"key": 0, "m": 1, "file": 2, "bindings": []}),
                &names,
            )
            .unwrap();
        written
            .read(
                "door_site",
                &json!({"from": 0, "file": 2, "line": 2, "col": 4,
                    "end_line": 2, "site": null, "cause": "generic_or_virtual"}),
                &names,
            )
            .unwrap();
        let (configuration, complete) = written.resolve(
            "default",
            &BTreeSet::from(["file.rs"]),
            |_, _| Some("app.module".into()),
            |_, _, _, _| "evidence".into(),
        );
        assert!(complete);
        assert_eq!(
            configuration.sites[0].used,
            Use::Unresolved(UnresolvedCause::GenericOrVirtual)
        );
        assert_eq!(
            serde_json::from_str::<Use>(
                &serde_json::to_string(&configuration.sites[0].used).unwrap()
            )
            .unwrap(),
            configuration.sites[0].used
        );
    }

    #[test]
    fn unlocated_sites_are_separate_rows_and_not_a_whole_hold() {
        let names = vec![
            "key-a".into(),
            "app.a".into(),
            "a.rs".into(),
            "key-b".into(),
            "app.b".into(),
            "b.rs".into(),
        ];
        let mut written = Written::default();
        for (key, module, file) in [(0, 1, 2), (3, 4, 5)] {
            let record = json!({"key": key, "m": module, "file": file, "bindings": []});
            written.read("door_bindings", &record, &names).unwrap();
        }
        written
            .read(
                "door_unlocated",
                &json!({"from": 0, "owner": 0, "ordinal": 1}),
                &names,
            )
            .unwrap();
        written
            .read(
                "door_unlocated",
                &json!({"from": 0, "owner": 0, "ordinal": 2}),
                &names,
            )
            .unwrap();
        let (configuration, complete) = written.resolve(
            "default",
            &BTreeSet::from(["a.rs", "b.rs"]),
            |module, _| Some(module.to_owned()),
            |file, _, _, _| file.to_owned(),
        );
        assert!(
            complete,
            "one unlocated site must not hold the whole inventory"
        );
        assert_eq!(
            configuration.sites.len(),
            2,
            "two rows for the unlocated sites"
        );
        let (row, other) = (&configuration.sites[0], &configuration.sites[1]);
        assert_eq!(row.source, "app.a");
        assert_eq!(row.used, Use::Unresolved(UnresolvedCause::UnlocatedSpan));
        assert_eq!(other.used, Use::Unresolved(UnresolvedCause::UnlocatedSpan));
        assert_ne!(row.identity, other.identity);
    }

    #[test]
    fn old_or_unknown_causes_do_not_become_a_proved_site() {
        assert_eq!(
            read_use(&Value::Null, None, |_| None),
            Some(Use::Unresolved(UnresolvedCause::Unavailable))
        );
        assert_eq!(
            read_use(&Value::Null, Some(&json!("not_a_cause")), |_| None),
            None
        );
        assert_eq!(
            read_use(&Value::Null, Some(&json!(0)), |_| Some(
                "generic_or_virtual".into()
            )),
            Some(Use::Unresolved(UnresolvedCause::GenericOrVirtual))
        );
    }
}
