// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read which classes a value can have from the type report of Pyrefly.
//!
//! The report has one index and, for each module, the type of each expression and the definitions.
//! Only the files of the project are read. A class without a definition here is outside the project.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use serde::de::{DeserializeOwned, IgnoredAny};
use serde::Deserialize;

use archkeel_facts::vocab::MemberKind;
use archkeel_facts::{FactData, Record, SymbolFact};
use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::Expr;
use ruff_text_size::Ranged;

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

#[derive(Deserialize)]
struct ValueType {
    class_names: Option<ClassNames>,
}

impl ValueType {
    /// Each class of the value, or `None` when the value can have another class.
    fn complete(&self) -> Option<Vec<Class>> {
        let names = self.class_names.as_ref()?;
        (names.is_exhaustive && !names.classes.is_empty()).then(|| {
            names
                .classes
                .iter()
                .map(|name| name.class.clone())
                .collect()
        })
    }
}

#[derive(Deserialize)]
struct ClassNames {
    classes: Vec<ClassName>,
    /// Pyrefly omits the field when the value can have another class.
    #[serde(default)]
    is_exhaustive: bool,
}

#[derive(Deserialize)]
struct ClassName {
    class: Class,
}

#[derive(Clone, Deserialize)]
struct Class {
    module_id: u32,
    class_id: u32,
    module_name: String,
    class_name: String,
}

#[derive(Deserialize)]
struct Definitions {
    module_id: u32,
    module_name: String,
    #[serde(default)]
    function_definitions: HashMap<String, Function>,
    #[serde(default)]
    class_definitions: HashMap<String, ClassDefinition>,
}

#[derive(Deserialize)]
struct Function {
    name: String,
    parent: Parent,
    #[serde(default)]
    is_property_getter: bool,
    /// False for a method that no source line writes, for example `get` of a `TypedDict`.
    #[serde(default = "written")]
    is_def_statement: bool,
}

/// Pyrefly omits the field for a written function.
fn written() -> bool {
    true
}

impl Function {
    fn member(self) -> (String, MemberKind) {
        let kind = match self.is_property_getter {
            true => MemberKind::Attribute,
            false => MemberKind::Method,
        };
        (self.name, kind)
    }
}

#[derive(Clone, Copy, Deserialize)]
enum Parent {
    TopLevel,
    Class { class_id: u32 },
    Function {},
}

#[derive(Deserialize)]
struct ClassDefinition {
    class_id: u32,
    name: String,
    parent: Parent,
    mro: Mro,
    #[serde(default)]
    fields: HashMap<String, Field>,
}

#[derive(Deserialize)]
struct Field {
    /// Absent for a field that no source line writes, for example `__match_args__`.
    declaration_kind: Option<IgnoredAny>,
}

#[derive(Deserialize)]
enum Mro {
    Resolved(Vec<Class>),
    Cyclic,
}

struct Declared {
    /// The name of the module, of the classes around the class and of the class.
    path: String,
    /// Each written member. A property is an attribute.
    members: BTreeMap<String, MemberKind>,
    mro: Vec<Class>,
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
    values: HashMap<Anchor<'a>, Option<Vec<Class>>>,
    classes: HashMap<(u32, u32), Declared>,
    /// The modules that the report places outside the project.
    outside: HashSet<u32>,
}

impl<'a> Types<'a> {
    /// Read the report in `directory`. A value without a readable entry has no type.
    pub(super) fn read(
        directory: &Path,
        sources: &Path,
        modules: &'a [Module],
        wanted: &HashSet<Anchor<'a>>,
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
        let mut types = Self::default();
        for row in report.modules.into_values() {
            let module = row.source_path.file.and_then(|file| by_path.get(&file));
            if module.is_none() {
                types.outside.insert(row.module_id);
            }
            if let (Some(module), Some(file)) = (module, row.info_filename) {
                types.define(json(&directory.join("definitions").join(&file))?);
                let found = json(&directory.join("type_of_expressions").join(&file))?;
                types.add(module, found, wanted);
            }
        }
        Ok(types)
    }

    fn add(&mut self, module: &'a Module, found: Expressions, wanted: &HashSet<Anchor<'a>>) {
        for function in found.functions.into_values() {
            let rows = function.locations.iter().filter_map(|(location, index)| {
                let place = place(module, location).filter(|key| wanted.contains(key))?;
                let value = function.type_table.get(*index);
                Some((place, value.and_then(ValueType::complete)))
            });
            self.values.extend(rows);
        }
    }

    fn define(&mut self, found: Definitions) {
        let mut methods: HashMap<u32, Vec<_>> = HashMap::new();
        let functions = found.function_definitions.into_values();
        for function in functions.filter(|function| function.is_def_statement) {
            if let Parent::Class { class_id } = function.parent {
                let row = methods.entry(class_id).or_default();
                row.push(function.member());
            }
        }
        let paths: Vec<_> = found
            .class_definitions
            .values()
            .map(|class| (class.class_id, path(class, &found.class_definitions)))
            .collect();
        let mut rows: HashMap<_, _> = found
            .class_definitions
            .into_values()
            .map(|class| (class.class_id, class))
            .collect();
        for (id, path) in paths {
            let Some(class) = rows.remove(&id) else {
                continue;
            };
            let mut members: BTreeMap<_, _> = methods.remove(&id).into_iter().flatten().collect();
            let fields = class.fields.into_iter();
            let written = fields.filter(|(_, field)| field.declaration_kind.is_some());
            members.extend(written.map(|(name, _)| (name, MemberKind::Attribute)));
            let Mro::Resolved(mro) = class.mro else {
                continue;
            };
            let path = format!("{}.{path}", found.module_name);
            let declared = Declared { path, members, mro };
            self.classes.insert((found.module_id, id), declared);
        }
    }

    /// The members of each class of the project, by the name of the class.
    pub(super) fn into_members(self) -> ClassMembers {
        let classes = self.classes.into_values();
        ClassMembers(classes.map(|class| (class.path, class.members)).collect())
    }

    /// The members with the name `name` of the value at `value`. `None`: its classes are not
    /// completely known.
    pub(super) fn members(&self, value: &Anchor<'a>, name: &str) -> Option<Vec<Member>> {
        let classes = self.values.get(value)?.as_ref()?;
        let members = classes.iter().map(|class| self.member(class, name));
        members.collect()
    }

    /// The member of the first class of the project that declares it, in method resolution order.
    /// `None`: the report has no definition of a class of the project.
    fn member(&self, class: &Class, name: &str) -> Option<Member> {
        let own = self.classes.get(&(class.module_id, class.class_id));
        let order = std::iter::once(class).chain(own.into_iter().flat_map(|own| &own.mro));
        let mut holder = class;
        for candidate in order {
            match self.classes.get(&(candidate.module_id, candidate.class_id)) {
                Some(found) if found.members.contains_key(name) => {
                    return Some(self.of(candidate, name));
                }
                Some(_) => {}
                // A base outside the project can declare the member, but a later base can also.
                None if self.outside.contains(&candidate.module_id) => holder = candidate,
                None => return None,
            }
        }
        Some(self.of(holder, name))
    }

    fn of(&self, class: &Class, name: &str) -> Member {
        let declared = self.classes.get(&(class.module_id, class.class_id));
        let name = match declared {
            Some(declared) => format!("{}.{name}", declared.path),
            None => format!("{}.{}.{name}", class.module_name, class.class_name),
        };
        Member {
            name,
            module: class.module_name.clone(),
            project: declared.is_some(),
        }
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

/// The written members of each class, by the name of the class.
#[derive(Default)]
pub(in crate::survey) struct ClassMembers(HashMap<String, BTreeMap<String, MemberKind>>);

impl ClassMembers {
    /// Add to each class the members of the type report that have no record.
    pub(in crate::survey) fn complete(&self, records: &mut [Record<SymbolFact>]) {
        let known: HashSet<_> = records
            .iter()
            .filter_map(|row| row.payload().fields().qualified_name.map(str::to_owned))
            .collect();
        for record in records {
            let Some(class) = record.class_mut() else {
                continue;
            };
            let Some(members) = self.0.get(&class.qualified_name) else {
                continue;
            };
            let declared = |name: &str| {
                known.contains(&format!("{}.{name}", class.qualified_name))
                    || class
                        .attribute_declarations
                        .iter()
                        .any(|row| row.name == name)
            };
            let of = |wanted| {
                let rows = members.iter().filter(|(_, kind)| **kind == wanted);
                rows.map(|(name, _)| name.clone())
                    .filter(|name| !declared(name))
                    .collect()
            };
            let (attributes, methods) = (of(MemberKind::Attribute), of(MemberKind::Method));
            class.unrecorded_attributes = Some(attributes);
            class.unrecorded_methods = Some(methods);
        }
    }
}

/// The name of a class with the names of the classes around it.
fn path(class: &ClassDefinition, classes: &HashMap<String, ClassDefinition>) -> String {
    let mut names = vec![class.name.as_str()];
    let mut parent = class.parent;
    while let Parent::Class { class_id } = parent {
        let Some(outer) = classes.get(&class_id.to_string()) else {
            break;
        };
        names.push(&outer.name);
        parent = outer.parent;
    }
    // A class in a function has no qualified name that another module can write.
    if matches!(parent, Parent::Function {}) {
        names.push("<locals>");
    }
    names.reverse();
    names.join(".")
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
