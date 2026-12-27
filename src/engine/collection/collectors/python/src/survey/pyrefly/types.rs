// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read which classes a value can have from the type report of Pyrefly.
//!
//! The report has one index and, for each module, the type of each expression and the definitions.
//! Only the files of the project are read. A class without a definition here is outside the project.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use serde::de::{DeserializeOwned, IgnoredAny};
use serde::Deserialize;

use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt};
use ruff_text_size::Ranged;

use super::classes::{Class, ClassMembers, Classes};
use super::scip::Anchor;
use crate::module::Module;
use crate::survey::declared::found::place as anchor_of;

const FORMAT: u32 = 1;
const LIMIT: u64 = 256 * 1024 * 1024;

#[derive(Deserialize)]
struct Report {
    format_version: u32,
    modules: HashMap<String, ReportModule>,
}

#[derive(Deserialize)]
struct ReportModule {
    module_id: u32,
    source_path: SourcePath,
    info_filename: Option<PathBuf>,
}

#[derive(Deserialize)]
struct SourcePath {
    #[serde(rename = "FileSystem")]
    file: Option<PathBuf>,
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
    fn complete(self) -> Option<Vec<ClassName>> {
        let names = self.class_names?;
        (names.is_exhaustive && !names.classes.is_empty()).then_some(names.classes)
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
    /// Not empty when the value is the class, not an instance.
    #[serde(default)]
    modifiers: Vec<IgnoredAny>,
}

/// One member that a read or a write can reach.
pub(super) struct Member {
    pub(super) name: String,
    pub(super) module: String,
    /// A class of the project has the member.
    pub(super) project: bool,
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
    pub(super) name: String,
    /// The value is `super()`. The type report gives no class for it, but the link is exact.
    pub(super) of_super: bool,
}

/// The classes of the wanted values, and what each class of the project declares.
#[derive(Default)]
pub(super) struct Types<'a> {
    values: HashMap<Anchor<'a>, Option<Vec<ClassName>>>,
    classes: Classes,
}

impl<'a> Types<'a> {
    /// Read the report in `directory`. A value without a readable entry has no type. `linked` holds
    /// the names that have a target.
    pub(super) fn read(
        directory: &Path,
        sources: &Path,
        modules: &'a [Module],
        (wanted, linked): (&HashSet<Anchor<'a>>, &HashSet<Anchor<'a>>),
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
        let bases = written_bases(modules);
        let mut wanted = wanted.clone();
        wanted.extend(
            bases
                .iter()
                .flat_map(|class| &class.bases)
                .flatten()
                .map(|base| base.value),
        );
        let mut types = Self::default();
        let mut outside = HashMap::new();
        let mut names = HashMap::new();
        for row in report.modules.into_values() {
            let module = row.source_path.file.and_then(|file| by_path.get(&file));
            let Some(module) = module else {
                outside.insert(row.module_id, row.info_filename);
                continue;
            };
            if let Some(file) = row.info_filename {
                let found = json(&directory.join("definitions").join(&file))?;
                let found = types.classes.define(found, true).into_iter();
                names.extend(found.filter_map(|(id, at)| Some((place(module, &at)?, id))));
                let found = json(&directory.join("type_of_expressions").join(&file))?;
                types.add(module, found, &wanted);
            }
        }
        for class in bases {
            let Some(id) = names.get(&class.name) else {
                continue;
            };
            let bases = class.bases.iter();
            let known: Vec<_> = bases
                .map_while(|base| types.base(base.as_ref()?, linked))
                .collect();
            if known.len() < class.bases.len() {
                types.classes.leave_open(*id, &known.concat());
            }
        }
        for module in types.classes.missing_modules() {
            let file = outside.remove(&module);
            types.classes.outside.insert(module);
            if let Some(file) = file.flatten() {
                types
                    .classes
                    .define(json(&directory.join("definitions").join(file))?, false);
            }
        }
        types.classes.outside.extend(outside.into_keys());
        Ok(types)
    }

    fn add(&mut self, module: &'a Module, found: Expressions, wanted: &HashSet<Anchor<'a>>) {
        for function in found.functions.into_values() {
            let rows = function.locations.iter().filter_map(|(location, index)| {
                let place = place(module, location).filter(|key| wanted.contains(key))?;
                let value = function.type_table.get(*index).cloned();
                Some((place, value.and_then(ValueType::complete)))
            });
            self.values.extend(rows);
        }
    }

    /// The classes of a written base. `None`: Pyrefly does not know the base. A form such as
    /// `Generic` has a target, but no class.
    fn base(&self, base: &Base<'a>, linked: &HashSet<Anchor<'a>>) -> Option<Vec<Class>> {
        let Some(classes) = self.values.get(&base.value) else {
            return linked.contains(&base.name).then(Vec::new);
        };
        let classes = classes.as_ref()?.iter();
        Some(classes.map(|name| name.class.clone()).collect())
    }

    /// The members of each class of the project, by the name of the class.
    pub(super) fn into_members(self) -> ClassMembers {
        self.classes.into_members()
    }

    /// The members with the name `name` of the value at `value`. `None`: its classes are not
    /// completely known.
    pub(super) fn members(&self, value: &Anchor<'a>, name: &str) -> Option<Vec<Member>> {
        let classes = self.values.get(value)?.as_ref()?;
        let members = classes.iter().map(|row| {
            self.classes
                .member(&row.class, name, !row.modifiers.is_empty())
        });
        members.collect()
    }
}

/// A base of a class statement that is a name, without its type arguments.
struct Base<'a> {
    value: Anchor<'a>,
    name: Anchor<'a>,
}

struct WrittenBases<'a> {
    /// The name of the class.
    name: Anchor<'a>,
    /// `None`: another expression.
    bases: Vec<Option<Base<'a>>>,
}

fn written_bases(modules: &[Module]) -> Vec<WrittenBases<'_>> {
    struct Found<'a>(&'a str, Vec<WrittenBases<'a>>);
    impl<'a> Visitor<'a> for Found<'a> {
        fn visit_stmt(&mut self, stmt: &'a Stmt) {
            if let Stmt::ClassDef(class) = stmt {
                self.1.push(WrittenBases {
                    name: anchor_of(self.0, class.name.range()),
                    bases: class
                        .bases()
                        .iter()
                        .map(|base| base_of(self.0, base))
                        .collect(),
                });
            }
            visitor::walk_stmt(self, stmt);
        }
    }
    let mut found = Found("", Vec::new());
    for module in modules {
        found.0 = &module.rel;
        found.visit_body(&module.tree.body);
    }
    found.1
}

fn base_of<'a>(file: &'a str, base: &Expr) -> Option<Base<'a>> {
    let name = match base {
        Expr::Subscript(generic) => return base_of(file, &generic.value),
        Expr::Name(name) => name.range(),
        Expr::Attribute(attr) => attr.attr.range(),
        _ => return None,
    };
    Some(Base {
        value: anchor_of(file, base.range()),
        name: anchor_of(file, name),
    })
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
        any_over_body(&module.tree.body, |expr| {
            if let Expr::Attribute(node) = expr {
                found.push(MemberSite {
                    member: anchor_of(&module.rel, node.attr.range()),
                    value: anchor_of(&module.rel, node.value.range()),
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
