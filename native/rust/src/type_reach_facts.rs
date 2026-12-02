// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The facts of one configuration, with the ids of each file resolved to text (AD-1047).

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub(crate) struct ImplFacts {
    pub(crate) module: String,
    pub(crate) run: bool,
}

/// A call of `PartialEq::eq` in module `from` that the compiler resolved to the `eq` of an impl in module `to`
/// (AD-1136). The modules are rustc paths here; the reach model maps them to scan modules.
///
/// A plain value, as the others of this module are: a derive would add a trait impl here, and a gap to each module
/// that reaches it (AD-806).
pub(crate) struct SelectedFacts {
    pub(crate) from: String,
    pub(crate) to: String,
    /// The compiler path of the selected `eq`.
    pub(crate) imp: String,
    pub(crate) file: String,
    /// The file that holds the selected `eq`.
    pub(crate) impl_file: String,
    pub(crate) receiver_publication: Option<String>,
    pub(crate) line: i64,
    pub(crate) column: i64,
    /// The compiler's nominal definition and the written path of a bound operand.
    pub(crate) operand: Option<Operand>,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Operand {
    pub(crate) module: String,
    pub(crate) name: String,
    pub(crate) file: String,
    pub(crate) path: Vec<String>,
}

fn operand(record: &Value, names: &[String]) -> Option<Operand> {
    let fields = record.get("operand")?.as_array()?;
    let get = |value: &Value| names.get(usize::try_from(value.as_u64()?).ok()?).cloned();
    let [module, name, file, path @ ..] = fields.as_slice() else {
        return None;
    };
    Some(Operand {
        module: get(module)?,
        name: get(name)?,
        file: get(file)?,
        path: path.iter().map(get).collect::<Option<_>>()?,
    })
}

pub(crate) type Names = BTreeSet<String>;

/// The files of one compiler module in this configuration and Cargo binary target.
#[derive(Default)]
pub(crate) struct BinaryFiles {
    pub(crate) all: Names,
    /// `Some` records a production fact even when that fact has no binding file.
    pub(crate) product: Option<Names>,
}

/// The facts of one configuration, with the ids of each file resolved to text and all units unioned.
pub struct Facts {
    pub(crate) written: crate::type_reach_written::Written,
    pub(crate) configuration: Option<String>,
    pub(crate) mods: Names,
    pub(crate) binary_files: BTreeMap<String, BinaryFiles>,
    pub(crate) binary_bodies: Names,
    pub(crate) fns: BTreeMap<String, (String, Option<String>)>,
    pub(crate) impls: Vec<ImplFacts>,
    /// The selected impls of the non-test units.
    selected: Vec<SelectedFacts>,
}

fn blank<T: Default>() -> T {
    T::default()
}

fn one(v: &Value, key: &str, names: &[String]) -> Option<String> {
    let id = v.get(key)?.as_u64()?;
    names.get(usize::try_from(id).ok()?).cloned()
}

impl Facts {
    pub(crate) fn selected(&self) -> impl Iterator<Item = &SelectedFacts> {
        self.selected.iter()
    }

    /// No facts.
    pub fn empty() -> Facts {
        Facts {
            written: blank(),
            configuration: None,
            mods: blank(),
            binary_files: blank(),
            binary_bodies: blank(),
            fns: blank(),
            impls: blank(),
            selected: blank(),
        }
    }

    /// Read only the units of the verified configuration. A merged test unit has no records.
    pub fn load_dir(dir: &Path, units: &[String]) -> Option<Facts> {
        let mut facts = Facts::empty();
        for unit in units {
            let path = dir.join(format!("{unit}.jsonl"));
            facts.absorb(&std::fs::read_to_string(path).ok()?)?;
        }
        Some(facts)
    }

    pub(crate) fn absorb(&mut self, text: &str) -> Option<()> {
        let lines: Vec<&str> = text.lines().collect();
        let build: Value = serde_json::from_str(lines.first()?).ok()?;
        let test_unit = build.get("test")?.as_bool()?;
        let table: Value = serde_json::from_str(lines.get(1)?).ok()?;
        // A test unit that was merged into its library file has `merged` here and no records.
        if table.get("k")?.as_str()? == "merged" {
            return Some(());
        }
        let names: Vec<String> = table
            .get("v")?
            .as_array()?
            .iter()
            .filter_map(|s| s.as_str().map(str::to_string))
            .collect();
        for line in lines.get(2..)? {
            let v: Value = serde_json::from_str(line).ok()?;
            let test = test_unit || v.get("test").map_or(Some(false), Value::as_bool)?;
            if v.get("k")?.as_str()? == "sel" {
                Facts::record_selected(self, selected(&v, &names)?, test);
                continue;
            }
            if v.get("k")?.as_str()? == "call" {
                self.call(&v, &names, test)?;
                continue;
            }
            self.record(&v, &names, test)?;
        }
        Some(())
    }

    /// One resolved method call. A workspace callee is a selected edge of its caller (AD-1185).
    fn call(&mut self, v: &Value, names: &[String], test_unit: bool) -> Option<()> {
        let number = |key: &str| v.get(key)?.as_i64();
        let (file, line, column) = (one(v, "file", names)?, number("line")?, number("col")?);
        let to = one(v, "to", names);
        let edge = (!test_unit).then(|| (to, one(v, "callee_file", names)));
        if let Some((Some(to), Some(impl_file))) = edge {
            Facts::record_selected(
                self,
                SelectedFacts {
                    from: one(v, "from", names)?,
                    to,
                    imp: one(v, "callee", names)?,
                    file: file.clone(),
                    impl_file,
                    receiver_publication: one(v, "receiver_publication", names),
                    line,
                    column,
                    operand: operand(v, names),
                },
                false,
            );
        }
        Some(())
    }

    fn record_selected(&mut self, site: SelectedFacts, test: bool) {
        if test {
            return;
        }
        Facts::observe_binary(self, &site.from, None, false);
        Facts::observe_binary(self, &site.to, None, false);
        self.selected.push(site);
    }

    fn observe_binary(&mut self, module: &str, file: Option<String>, test: bool) {
        if !module.contains('\0') {
            return;
        }
        let binding = self.binary_files.entry(module.to_owned()).or_default();
        if !test {
            binding
                .product
                .get_or_insert_with(Names::new)
                .extend(file.iter().cloned());
        }
        binding.all.extend(file);
    }

    /// The facts of the code and of the generic flow: modules, functions, calls, casts, hidden types.
    fn record(&mut self, v: &Value, names: &[String], test_unit: bool) -> Option<()> {
        let kind = v.get("k")?.as_str()?;
        let one = |k: &str| one(v, k, names);
        match kind {
            "door_site" | "door_bindings" | "door_unlocated" | "cfg_gate" if !test_unit => {
                self.written.read(kind, v, names)?;
            }
            "door_site" | "door_bindings" | "door_unlocated" | "cfg_gate" => {}
            "mod" => {
                let module = one("m")?;
                Facts::observe_binary(self, &module, None, test_unit);
                if !test_unit && v.get("binary_body").and_then(Value::as_bool) == Some(true) {
                    self.binary_bodies.insert(module.clone());
                }
                self.mods.insert(module);
            }
            "binary_module" => {
                Facts::observe_binary(self, &one("m")?, Some(one("file")?), test_unit);
            }
            "fn" => {
                let module = one("m")?;
                Facts::observe_binary(self, &module, None, test_unit);
                self.fns.insert(one("f")?, (module, one("implements")));
            }
            "impl" => {
                let module = one("m")?;
                let run = v.get("run").and_then(Value::as_bool).unwrap_or(true);
                if run {
                    Facts::observe_binary(self, &module, None, test_unit);
                }
                self.impls.push(ImplFacts { module, run });
            }
            _ => {}
        }
        Some(())
    }
}

fn selected(v: &Value, names: &[String]) -> Option<SelectedFacts> {
    let number = |key: &str| v.get(key)?.as_i64();
    Some(SelectedFacts {
        from: one(v, "from", names)?,
        to: one(v, "to", names)?,
        imp: one(v, "impl", names)?,
        file: one(v, "file", names)?,
        impl_file: one(v, "impl_file", names)?,
        receiver_publication: None,
        line: number("line")?,
        column: number("col")?,
        operand: operand(v, names),
    })
}
