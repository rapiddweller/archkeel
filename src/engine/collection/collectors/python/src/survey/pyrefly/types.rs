// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read which members an access reaches from the type report of Pyrefly.
//!
//! The report has one index and, for each module, the types, the called methods and the definitions.
//! Only the files of the project are read. A class without a definition here is outside the project.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::Deserialize;

use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::Expr;
use ruff_text_size::Ranged;

use super::bases::WrittenBases;
use super::classes::{Class, ClassMembers, Classes, FunctionName, Member};
use super::scip::Anchor;
use crate::module::Module;
use crate::survey::declared::found::place as anchor_of;

const FORMAT: u32 = 1;
const LIMIT: u64 = 256 * 1024 * 1024;

#[derive(Deserialize)]
struct Report {
    format_version: u32,
    modules: BTreeMap<String, ReportModule>,
}

#[derive(Deserialize)]
struct ReportModule {
    module_id: u32,
    /// The path by its kind. The path of a library file is not a path of the project.
    source_path: BTreeMap<String, PathBuf>,
    info_filename: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Expressions {
    functions: HashMap<String, FunctionTypes>,
}

#[derive(Deserialize)]
struct FunctionTypes {
    type_table: Vec<ValueType>,
    /// The number of a type by `line:column-line:column`, with byte columns that start at 1.
    locations: HashMap<String, usize>,
}

#[derive(Clone, Deserialize)]
struct ValueType {
    class_names: Option<ClassNames>,
}

impl ValueType {
    /// Each class of the value, or `None` when the value can have another class.
    fn complete(self) -> Option<Vec<Class>> {
        let names = self.class_names?;
        (names.is_exhaustive && !names.classes.is_empty())
            .then(|| names.classes.into_iter().map(|row| row.class).collect())
    }
}

#[derive(Clone, Deserialize)]
struct ClassNames {
    classes: Vec<ClassName>,
    /// Pyrefly omits the field when the value can have another class.
    #[serde(default)]
    is_exhaustive: bool,
}

#[derive(Clone, Deserialize)]
struct ClassName {
    class: Class,
}

#[derive(Deserialize)]
struct CallGraphs {
    /// Each access of a function by its location. Other rows add a suffix to the location.
    call_graphs: HashMap<String, HashMap<String, Access>>,
}

#[derive(Deserialize)]
struct Access {
    #[serde(rename = "Call")]
    call: Option<Callees>,
    #[serde(rename = "AttributeAccess")]
    attribute: Option<Attribute>,
}

#[derive(Default, Deserialize)]
struct Callees {
    #[serde(default)]
    call_targets: Vec<CallTarget>,
}

#[derive(Deserialize)]
struct Attribute {
    #[serde(default)]
    if_called: Callees,
    #[serde(default)]
    property_getters: Vec<CallTarget>,
    #[serde(default)]
    property_setters: Vec<CallTarget>,
}

#[derive(Deserialize)]
struct CallTarget {
    target: Callee,
    /// The class that starts the search of the method. For `super()`, the class around the code.
    receiver_class: Option<Class>,
}

#[derive(Deserialize)]
enum Callee {
    Function(FunctionName),
    /// The method and the methods of the subclasses that replace it.
    Overrides(FunctionName),
    FormatString,
}

impl Access {
    fn functions(self) -> impl Iterator<Item = (FunctionName, Option<Class>)> {
        let read = self.attribute.into_iter().flat_map(|read| {
            let properties = read.property_getters.into_iter();
            let properties = properties.chain(read.property_setters);
            properties.chain(read.if_called.call_targets)
        });
        let called = self.call.into_iter().flat_map(|call| call.call_targets);
        called.chain(read).filter_map(|row| match row.target {
            Callee::Function(name) | Callee::Overrides(name) => Some((name, row.receiver_class)),
            Callee::FormatString => None,
        })
    }
}

/// What Pyrefly names at the site of a call or an attribute.
#[derive(Default)]
pub(super) struct Target {
    /// The named targets. A call without one goes to code outside the project.
    pub(super) names: Vec<String>,
    /// A scanned target is in another module than the site.
    pub(super) foreign: bool,
    /// The member that the code writes. The classes of its value are not completely known.
    pub(super) open_member: Option<String>,
}

impl Target {
    /// The member of each class of a value. `caller` is the module of a call.
    pub(super) fn of(members: &[Member], caller: Option<&str>) -> Self {
        let mut project = members.iter().filter(|member| member.project);
        // A call to code outside the project has no target.
        if caller.is_some() && project.clone().next().is_none() {
            return Self::default();
        }
        let mut names: Vec<_> = members.iter().map(|member| member.name.clone()).collect();
        names.sort_unstable();
        names.dedup();
        Self {
            names,
            foreign: project.any(|member| Some(member.module.as_str()) != caller),
            open_member: None,
        }
    }
}

/// A written member and the value that has it.
pub(super) struct MemberSite<'a> {
    pub(super) member: Anchor<'a>,
    pub(super) value: Anchor<'a>,
    /// The value and the member name.
    pub(super) read: Anchor<'a>,
    /// The call of the member with its arguments.
    call: Option<Anchor<'a>>,
    pub(super) name: String,
    /// The value is `super()`. The type report gives no class for it, but it names the method.
    pub(super) of_super: bool,
}

/// The classes of the wanted values, and what each class of the project declares.
#[derive(Default)]
pub(super) struct Types<'a> {
    values: HashMap<Anchor<'a>, Option<Vec<Class>>>,
    /// The methods that Pyrefly names at each access.
    methods: HashMap<Anchor<'a>, Vec<(FunctionName, Option<Class>)>>,
    classes: Classes,
}

impl<'a> Types<'a> {
    /// Read the report in `directory`. A value without a readable entry has no type.
    pub(super) fn read(
        (directory, sources): (&Path, &Path),
        modules: &'a [Module],
        sites: &[MemberSite<'a>],
        bases: &WrittenBases<'a>,
    ) -> Result<Self, String> {
        let report: Report = json(&directory.join("pyrefly.pysa.json"))?;
        if report.format_version != FORMAT {
            return Err(format!(
                "Pyrefly type report format {}",
                report.format_version
            ));
        }
        let by_path: HashMap<_, _> = modules
            .iter()
            .map(|module| (sources.join(&module.rel), module))
            .collect();
        let values = sites.iter().map(|site| site.value).collect();
        let accesses = sites.iter().flat_map(|site| [Some(site.read), site.call]);
        let accesses = accesses.flatten().collect();
        let mut types = Self::default();
        for row in report.modules.into_values() {
            let path = row.source_path.into_values().next();
            let path = path.ok_or("Pyrefly type report: a module has no path")?;
            let module = by_path.get(&path);
            if module.is_none() {
                types.classes.outside.insert(row.module_id);
            }
            let (Some(module), Some(file)) = (module, row.info_filename) else {
                continue;
            };
            let part = |name: &str| directory.join(name).join(&file);
            let written = |at: &str| {
                place(module, at)
                    .map(|key| (bases.counts.get(&key).copied(), bases.slots.get(&key)))
            };
            types.classes.define(json(&part("definitions"))?, written);
            types.add_values(module, json(&part("type_of_expressions"))?, &values);
            types.add_methods(module, json(&part("call_graphs"))?, &accesses);
        }
        Ok(types)
    }

    fn add_values(&mut self, module: &'a Module, found: Expressions, wanted: &HashSet<Anchor<'a>>) {
        for function in found.functions.into_values() {
            let rows = function.locations.iter().filter_map(|(location, index)| {
                let place = place(module, location).filter(|key| wanted.contains(key))?;
                let value = function.type_table.get(*index).cloned();
                Some((place, value.and_then(ValueType::complete)))
            });
            self.values.extend(rows);
        }
    }

    fn add_methods(&mut self, module: &'a Module, found: CallGraphs, wanted: &HashSet<Anchor<'a>>) {
        for (location, access) in found.call_graphs.into_values().flatten() {
            if let Some(key) = place(module, &location).filter(|key| wanted.contains(key)) {
                let named = self.methods.entry(key).or_default();
                named.extend(access.functions());
            }
        }
    }

    /// The members of each class of the project, by the name of the class.
    pub(super) fn into_members(self) -> ClassMembers {
        self.classes.into_members()
    }

    /// The members that an access reaches. `None`: the report does not name each of them.
    pub(super) fn members(&self, site: &MemberSite<'a>) -> Option<Vec<Member>> {
        let read = self.methods.get(&site.read);
        // Pyrefly writes an entry for each call, also when it does not know the target.
        let call = match &site.call {
            Some(call) => Some(self.methods.get(call)?),
            None => None,
        };
        let named = read.into_iter().chain(call).flatten();
        let named = named.filter(|(function, _)| function.function_name == site.name);
        let mut found: Vec<_> = named
            .clone()
            .filter_map(|(function, _)| self.classes.method(function))
            .collect();
        if site.of_super {
            for (_, class) in named {
                let search = (class.as_ref()?, site.name.as_str(), true);
                self.classes.declared(search, &found)?;
            }
            return Some(found).filter(|found| !found.is_empty());
        }
        let no_method = found.is_empty();
        let classes = self.values.get(&site.value)?.as_ref()?;
        // The call graph does not tell which one of several classes has the method that it names.
        let named = if classes.len() == 1 {
            found.clone()
        } else {
            Vec::new()
        };
        for class in classes {
            // A call graph does not name a field, also when another class has a method.
            let search = (class, site.name.as_str(), false);
            let (member, declared) = self.classes.declared(search, &named)?;
            if declared || no_method {
                found.push(member);
            } else if member.project && classes.len() > 1 {
                return None;
            }
        }
        Some(found)
    }
}

fn is_super(value: &Expr) -> bool {
    let Expr::Call(call) = value else {
        return false;
    };
    matches!(&*call.func, Expr::Name(name) if name.id.as_str() == "super")
}

pub(super) fn member_sites(modules: &[Module]) -> Vec<MemberSite<'_>> {
    let mut found = Vec::new();
    for module in modules {
        let mut calls = HashMap::new();
        any_over_body(&module.tree.body, |expr| {
            if let Expr::Call(node) = expr {
                let call = anchor_of(&module.rel, node.range());
                calls.insert(node.func.range(), call);
            }
            if let Expr::Attribute(node) = expr {
                found.push(MemberSite {
                    member: anchor_of(&module.rel, node.attr.range()),
                    value: anchor_of(&module.rel, node.value.range()),
                    read: anchor_of(&module.rel, node.range()),
                    call: calls.get(&node.range()).copied(),
                    name: node.attr.to_string(),
                    of_super: is_super(&node.value),
                });
            }
            false
        });
    }
    found
}

fn place<'a>(module: &'a Module, location: &str) -> Option<Anchor<'a>> {
    let (start, end) = location.split_once('-')?;
    let offset = |position: &str| {
        let (line, column) = position.split_once(':')?;
        let (_, start) = module.line(line.parse::<usize>().ok()?.checked_sub(1)?)?;
        Some(start + column.parse::<usize>().ok()?.checked_sub(1)?)
    };
    Some((module.rel.as_str(), offset(start)?, offset(end)?))
}

fn json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let shown = path.file_name().unwrap_or_default().to_string_lossy();
    let failed = |why: String| format!("Pyrefly type report {shown}: {why}");
    let file = File::open(path).map_err(|why| failed(why.to_string()))?;
    if file
        .metadata()
        .map_err(|why| failed(why.to_string()))?
        .len()
        > LIMIT
    {
        return Err(failed("larger than 256 MiB".to_owned()));
    }
    serde_json::from_reader(BufReader::new(file)).map_err(|why| failed(why.to_string()))
}

#[cfg(test)]
#[path = "../../../tests/unit/survey/pyrefly_types_tests.rs"]
mod tests;
