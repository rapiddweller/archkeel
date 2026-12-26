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
    #[serde(default)]
    function_definitions: HashMap<String, Function>,
    #[serde(default)]
    class_definitions: HashMap<String, ClassDefinition>,
}

#[derive(Deserialize)]
struct Function {
    name: String,
    parent: Parent,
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
    fields: HashMap<String, IgnoredAny>,
}

#[derive(Deserialize)]
enum Mro {
    Resolved(Vec<Class>),
    Cyclic,
}

struct Declared {
    /// The class name with the names of the classes around it.
    path: String,
    members: HashSet<String>,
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
}

/// The classes of the wanted values, and what each class of the project declares.
#[derive(Default)]
pub(super) struct Types<'a> {
    values: HashMap<Anchor<'a>, Option<Vec<Class>>>,
    classes: HashMap<(u32, u32), Declared>,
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
        let mut methods: HashMap<u32, Vec<String>> = HashMap::new();
        for function in found.function_definitions.into_values() {
            if let Parent::Class { class_id } = function.parent {
                methods.entry(class_id).or_default().push(function.name);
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
            let mut members: HashSet<_> = class.fields.into_keys().collect();
            members.extend(methods.remove(&id).into_iter().flatten());
            let mro = match class.mro {
                Mro::Resolved(classes) => classes,
                Mro::Cyclic => Vec::new(),
            };
            let declared = Declared { path, members, mro };
            self.classes.insert((found.module_id, id), declared);
        }
    }

    /// The members with the name `name` of the value at `value`. `None`: its classes are not
    /// completely known.
    pub(super) fn members(&self, value: &Anchor<'a>, name: &str) -> Option<Vec<Member>> {
        let classes = self.values.get(value)?.as_ref()?;
        Some(
            classes
                .iter()
                .map(|class| self.member(class, name))
                .collect(),
        )
    }

    /// The member of the first class of the project that declares it, in method resolution order.
    fn member(&self, class: &Class, name: &str) -> Member {
        let own = self.classes.get(&(class.module_id, class.class_id));
        let order = std::iter::once(class).chain(own.into_iter().flat_map(|own| &own.mro));
        let mut holder = class;
        for candidate in order {
            match self.classes.get(&(candidate.module_id, candidate.class_id)) {
                Some(found) if found.members.contains(name) => {
                    return self.of(candidate, name);
                }
                Some(_) => {}
                // A base outside the project can declare the member, but a later base can also.
                None => holder = candidate,
            }
        }
        self.of(holder, name)
    }

    fn of(&self, class: &Class, name: &str) -> Member {
        let declared = self.classes.get(&(class.module_id, class.class_id));
        let path = declared.map_or(&class.class_name, |declared| &declared.path);
        Member {
            name: format!("{}.{path}.{name}", class.module_name),
            module: class.module_name.clone(),
            project: declared.is_some(),
        }
    }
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
                });
            }
            false
        });
    }
    found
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
