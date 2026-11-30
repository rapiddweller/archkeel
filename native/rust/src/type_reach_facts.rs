// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The facts of one configuration, with the ids of each file resolved to text (AD-1047).

use crate::type_reach_format::Formatting;
use archkeel_facts::data::DispatchSite;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub(crate) struct ImplFacts {
    pub(crate) module: String,
    pub(crate) tr: Option<String>,
    pub(crate) adts: Vec<String>,
    pub(crate) assoc: Vec<String>,
    /// The `dyn` traits of the associated types.
    pub(crate) assoc_dyns: Vec<String>,
    pub(crate) run: bool,
    pub(crate) test: bool,
    pub(crate) site: Option<DispatchSite>,
}

/// A call of `PartialEq::eq` in module `from` that the compiler resolved to the `eq` of an impl in module `to`
/// (AD-1136). The modules are rustc paths here; the reach model maps them to scan modules.
///
/// A plain value, as the others of this module are: a derive would add a trait impl here, and a gap to each module
/// that reaches it (AD-806).
#[derive(Clone)]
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

/// A method call `x.m()` whose callee the compiler resolved (AD-1185): the place of `m(..)`, and the file that holds
/// the callee when it is workspace code. The file decides, not a module name: a mapping of names can be wrong
/// (a binary target has other module names). A plain value, like `SelectedFacts`.
pub(crate) struct CallFacts {
    pub(crate) callee_file: Option<String>,
    /// The call is in a unit of test code: it can only veto.
    pub(crate) test: bool,
    /// The files that the type arguments of the call can run (their types, closures and impls).
    pub(crate) touch: Vec<String>,
    /// An argument is not fully known: nothing is proven for the call.
    pub(crate) open: bool,
    pub(crate) file: String,
    pub(crate) line: i64,
    pub(crate) column: i64,
    /// The invocation position and exact compiler callee for a linked macro argument.
    pub(crate) macro_receipt: Option<((i64, i64), String)>,
}

/// What a module, an opaque type or a coroutine holds: ADTs, `dyn` traits and opaque types.
pub(crate) struct Held {
    pub(crate) adts: Names,
    pub(crate) dyns: Names,
    pub(crate) opaques: Names,
}

pub(crate) type Names = BTreeSet<String>;

impl Held {
    pub(crate) fn new() -> Held {
        Held {
            adts: Names::new(),
            dyns: Names::new(),
            opaques: Names::new(),
        }
    }
}
/// For each scan module: its rustc modules, its generic functions and the indexes of its impls.
pub(crate) type Parts = BTreeMap<String, (Vec<String>, Vec<String>, Vec<usize>)>;

/// The files of one compiler module in this configuration and Cargo binary target.
#[derive(Default)]
pub(crate) struct BinaryFiles {
    pub(crate) all: Names,
    /// `Some` records a production fact even when that fact has no binding file.
    pub(crate) product: Option<Names>,
}

/// The read receipts of production units, indexed by the Cargo target root.
pub(crate) struct ArtifactSources {
    roots: BTreeMap<String, BTreeMap<String, Names>>,
    read: Names,
    unread: bool,
}

impl ArtifactSources {
    fn absorb(&mut self, build: &Value, test_unit: bool) {
        if test_unit {
            return;
        }
        let Some((root, children)) = build.get("artifact_sources").and_then(artifact_receipt)
        else {
            self.unread = true;
            return;
        };
        let files = build.get("files").and_then(Value::as_array);
        let paths = files
            .into_iter()
            .flatten()
            .filter_map(|row| row.get(0)?.as_str());
        if !paths.clone().any(|path| path == root) {
            self.unread = true;
            return;
        }
        self.read.extend(paths.map(str::to_owned));
        let modules = self.roots.entry(root.to_owned()).or_default();
        for (name, path) in children {
            modules
                .entry(name.to_owned())
                .or_default()
                .insert(path.to_owned());
        }
    }

    pub(crate) fn includes(&self, root: &str, name: &str, file: &str) -> bool {
        self.read.contains(file)
            && self
                .roots
                .get(root)
                .and_then(|modules| modules.get(name))
                .is_some_and(|paths| paths.contains(file))
    }

    pub(crate) fn excludes(&self, root: &str, name: &str, file: &str) -> bool {
        !self.unread
            && !self.read.contains(file)
            && self
                .roots
                .get(root)
                .is_some_and(|modules| !modules.contains_key(name))
    }
}

type ArtifactReceipt<'a> = (&'a str, Vec<(&'a str, &'a str)>);

fn artifact_receipt(value: &Value) -> Option<ArtifactReceipt<'_>> {
    let [root, modules] = value.as_array()?.as_slice() else {
        return None;
    };
    let children = modules
        .as_array()?
        .iter()
        .map(|module| {
            let [name, file] = module.as_array()?.as_slice() else {
                return None;
            };
            Some((name.as_str()?, file.as_str()?))
        })
        .collect::<Option<_>>()?;
    Some((root.as_str()?, children))
}

/// The facts of one configuration, with the ids of each file resolved to text and all units unioned.
pub struct Facts {
    pub(crate) configuration: Option<String>,
    pub(crate) formatting: Formatting,
    pub(crate) artifact_sources: ArtifactSources,
    pub(crate) inactive_sources: Names,
    pub(crate) mods: BTreeMap<String, Held>,
    pub(crate) binary_files: BTreeMap<String, BinaryFiles>,
    pub(crate) binary_bodies: Names,
    pub(crate) fns: BTreeMap<String, (String, Option<String>)>,
    /// Type arguments (ADTs, `dyn` traits) that a call outside a generic function passes to a function.
    pub(crate) seeds: BTreeMap<String, (Names, Names)>,
    /// The flag: a type argument holds a parameter of the caller, so its instances flow too.
    pub(crate) edges: BTreeMap<(String, String), (Names, Names, bool)>,
    /// The `dyn` traits whose implementers the impls of the workspace do not list, each with the traits that a
    /// type needs to be one: auto traits (none), and each blanket impl in any crate.
    pub(crate) open: Vec<(String, Names)>,
    /// Opaque types (coroutines) of the sources of the casts to each `dyn` trait.
    pub(crate) coerce_opaque: BTreeMap<String, Names>,
    /// The supertraits of each `dyn` trait: a value can be upcast to them in code that no body shows.
    pub(crate) supers: BTreeMap<String, Names>,
    /// The modules, and the ADTs, whose types hold a raw pointer to `()` or `c_void`.
    pub(crate) erased: (Names, Names),
    /// The ADTs and `dyn` traits that a cast hid behind another type.
    pub(crate) lost: (Names, Names),
    /// For an ADT that holds an erased pointer (and `<ptr>`): the types that calls outside the workspace with it
    /// in their signature took in type arguments.
    pub(crate) via: BTreeMap<String, (Names, Names)>,
    pub(crate) coerce: BTreeMap<String, (Names, Names, Names)>,
    pub(crate) hidden: BTreeMap<String, Held>,
    pub(crate) adts: BTreeMap<String, (Names, Names)>,
    /// The `dyn` traits in the fields of ADTs of other crates (no `m` in their record). Only code that runs
    /// there can coerce a value to them, and that code gets its values from the workspace through calls.
    pub(crate) foreign_dyn: BTreeMap<String, Names>,
    pub(crate) impls: Vec<ImplFacts>,
    /// The selected impls of the non-test units.
    pub(crate) selected: Vec<SelectedFacts>,
    /// The resolved method calls of the non-test units.
    pub(crate) calls: Vec<CallFacts>,
}

fn blank<T: Default>() -> T {
    T::default()
}

fn one(v: &Value, key: &str, names: &[String]) -> Option<String> {
    let id = v.get(key)?.as_u64()?;
    names.get(usize::try_from(id).ok()?).cloned()
}

fn many(v: &Value, key: &str, names: &[String]) -> Names {
    let all = v.get(key).and_then(Value::as_array);
    let ids = all.into_iter().flatten().filter_map(Value::as_u64);
    ids.filter_map(|id| names.get(usize::try_from(id).ok()?).cloned())
        .collect()
}

impl Facts {
    /// No facts.
    pub fn empty() -> Facts {
        Facts {
            configuration: None,
            formatting: Formatting::default(),
            artifact_sources: ArtifactSources {
                roots: blank(),
                read: blank(),
                unread: false,
            },
            inactive_sources: blank(),
            mods: blank(),
            binary_files: blank(),
            binary_bodies: blank(),
            fns: blank(),
            seeds: blank(),
            edges: blank(),
            open: blank(),
            coerce_opaque: blank(),
            supers: blank(),
            erased: blank(),
            lost: blank(),
            via: blank(),
            foreign_dyn: blank(),
            coerce: blank(),
            hidden: blank(),
            adts: blank(),
            impls: blank(),
            selected: blank(),
            calls: blank(),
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

    /// One `adt` record. A record without `m` (`local` false) is an ADT of another crate.
    fn adt(&mut self, name: String, (fields, dyns): (Names, Names), local: bool) {
        let held = if local {
            &mut self.adts.entry(name.clone()).or_default().1
        } else {
            self.foreign_dyn.entry(name.clone()).or_default()
        };
        held.extend(dyns);
        self.adts.entry(name).or_default().0.extend(fields);
    }

    pub(crate) fn absorb(&mut self, text: &str) -> Option<()> {
        let lines: Vec<&str> = text.lines().collect();
        let build: Value = serde_json::from_str(lines.first()?).ok()?;
        let test_unit = build.get("test")?.as_bool()?;
        ArtifactSources::absorb(&mut self.artifact_sources, &build, test_unit);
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

    /// One resolved method call. A workspace callee is also a selected edge of its caller (AD-1185).
    fn call(&mut self, v: &Value, names: &[String], test_unit: bool) -> Option<()> {
        // A call of test code decides no edge, but it can veto: the same place can run another callee (AD-1185).
        let number = |key: &str| v.get(key)?.as_i64();
        let (file, line, column) = (one(v, "file", names)?, number("line")?, number("col")?);
        let macro_receipt = match v.get("macro_site") {
            None => None,
            Some(site) => {
                let [line, col] = site.as_array()?.as_slice() else {
                    return None;
                };
                Some(((line.as_i64()?, col.as_i64()?), one(v, "callee", names)?))
            }
        };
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
        self.calls.push(CallFacts {
            callee_file: one(v, "callee_file", names),
            test: test_unit,
            touch: many(v, "touch", names).into_iter().collect(),
            // `open` names the first type that made an argument unknown, or is `null`.
            open: v.get("open").is_none_or(|why| !why.is_null()),
            file,
            line,
            column,
            macro_receipt,
        });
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
        let (one, many) = (|k: &str| one(v, k, names), |k: &str| many(v, k, names));
        match kind {
            "fmt_arg" | "fmt_field" | "fmt_origin" => {
                self.formatting.record(kind, v, one, many("receivers"))?;
            }
            "mod" => {
                let module = one("m")?;
                Facts::observe_binary(self, &module, None, test_unit);
                if !test_unit && v.get("binary_body").and_then(Value::as_bool) == Some(true) {
                    self.binary_bodies.insert(module.clone());
                }
                let dyns = many("dyn");
                let dyn_in = many("dyn_in");
                if !dyns.is_empty() || !dyn_in.is_empty() {
                    self.formatting
                        .root(&module, one("fmt_unit"), dyns.iter().chain(&dyn_in));
                }
                let entry = self.mods.entry(module.clone()).or_insert_with(Held::new);
                entry.adts.extend(many("mentions"));
                entry.dyns.extend(dyns.into_iter().chain(dyn_in));
                entry.opaques.extend(many("opaque"));
                self.erased.0.extend(erased_flag(v).then_some(module));
            }
            "binary_module" => {
                Facts::observe_binary(self, &one("m")?, Some(one("file")?), test_unit);
            }
            "fn" => {
                let module = one("m")?;
                Facts::observe_binary(self, &module, None, test_unit);
                self.fns.insert(one("f")?, (module, one("implements")));
            }
            "seed" => {
                let s = self.seeds.entry(one("to")?).or_default();
                s.0.extend(many("args"));
                s.1.extend(many("dyn"));
            }
            "edge" => {
                let e = self.edges.entry((one("from")?, one("to")?)).or_default();
                e.0.extend(many("args"));
                e.1.extend(many("dyn"));
                e.2 |= v.get("param").and_then(Value::as_bool).unwrap_or(true);
            }
            "coerce" => {
                let c = self.coerce.entry(one("tr")?).or_default();
                c.0.extend(many("src"));
                c.1.extend(many("src_dyn"));
                c.2.extend(many("param_in"));
                self.coerce_opaque
                    .entry(one("tr")?)
                    .or_default()
                    .extend(many("src_opaque"));
            }
            "opaque" => {
                let h = self.hidden.entry(one("d")?).or_insert_with(Held::new);
                h.adts.extend(many("hidden"));
                h.dyns.extend(many("dyn"));
                h.opaques.extend(many("opaque"));
            }
            _ => return self.item(v, names, test_unit),
        }
        Some(())
    }

    /// The facts of types and traits: ADTs, impls, supertraits, open traits, hidden pointers.
    fn item(&mut self, v: &Value, names: &[String], test_unit: bool) -> Option<()> {
        let (one, many) = (|k: &str| one(v, k, names), |k: &str| many(v, k, names));
        match v.get("k")?.as_str()? {
            "adt" => {
                let name = one("d")?;
                let hidden = erased_flag(v);
                self.erased.1.extend(hidden.then(|| name.clone()));
                self.adt(name, (many("fields"), many("dyn")), v.get("m").is_some());
            }
            "impl" => {
                let module = one("m")?;
                let run = v.get("run").and_then(Value::as_bool).unwrap_or(true);
                if run {
                    Facts::observe_binary(self, &module, None, test_unit);
                }
                self.impls.push(ImplFacts {
                    module,
                    tr: one("trait"),
                    adts: many("self_adts").into_iter().collect(),
                    assoc: many("assoc").into_iter().collect(),
                    assoc_dyns: many("assoc_dyn").into_iter().collect(),
                    run,
                    test: test_unit,
                    site: one("file").map(|file| DispatchSite {
                        file,
                        line: v.get("line").and_then(Value::as_i64),
                    }),
                });
            }
            "super" => {
                let sups = self.supers.entry(one("tr")?).or_default();
                sups.extend(many("sup"));
            }
            "via" => {
                let e = self.via.entry(one("e")?).or_default();
                e.0.extend(many("adts"));
                e.1.extend(many("dyn"));
            }
            "lost" => {
                self.lost.0.extend(many("adts"));
                self.lost.1.extend(many("dyn"));
            }
            "open" => self.open.push((one("tr")?, many("needs"))),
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

/// The record says that its types hold a raw pointer to `()` or `c_void`.
fn erased_flag(record: &Value) -> bool {
    record.get("erased").and_then(Value::as_bool) == Some(true)
}
