// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The classes of the type report: what each class declares, and the order of its bases.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::de::IgnoredAny;
use serde::Deserialize;

use archkeel_facts::{FactData, Record, SymbolFact};

/// One member that a read or a write can reach.
pub(super) struct Member {
    pub(super) name: String,
    pub(super) module: String,
    /// A class of the project has the member.
    pub(super) project: bool,
}

/// The number of a module and of a class in it.
type Id = (u32, u32);

#[derive(Clone, Deserialize)]
pub(super) struct Class {
    module_id: u32,
    class_id: u32,
    module_name: String,
    class_name: String,
}

impl Class {
    fn id(&self) -> Id {
        (self.module_id, self.class_id)
    }

    fn outside_member(&self, name: &str) -> Member {
        Member {
            name: format!("{}.{}.{name}", self.module_name, self.class_name),
            module: self.module_name.clone(),
            project: false,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Definitions {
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
    name_location: String,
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

#[derive(Default)]
struct Declared {
    /// The name of the module, of the classes around the class and of the class.
    path: String,
    module: String,
    project: bool,
    /// The written fields and properties.
    attributes: BTreeSet<String>,
    methods: HashSet<String>,
    /// The methods that Python adds.
    generated: HashSet<String>,
    mro: Vec<Class>,
    /// Pyrefly does not know a base. Only these classes surely come before it.
    before_unknown: Option<HashSet<Id>>,
}

impl Declared {
    fn has(&self, name: &str) -> bool {
        self.attributes.contains(name) || self.methods.contains(name)
    }

    fn member(&self, name: &str) -> Member {
        Member {
            name: format!("{}.{name}", self.path),
            module: self.module.clone(),
            project: self.project,
        }
    }
}

#[derive(Default)]
pub(super) struct Classes {
    declared: HashMap<Id, Declared>,
    /// The modules that the report places outside the project.
    pub(super) outside: HashSet<u32>,
}

impl Classes {
    /// Add the classes of one module. Return each class with the location of its name.
    pub(super) fn define(&mut self, found: Definitions, project: bool) -> Vec<(Id, String)> {
        let mut rows: HashMap<u32, Declared> = HashMap::new();
        for function in found.function_definitions.into_values() {
            let Parent::Class { class_id } = function.parent else {
                continue;
            };
            let row = rows.entry(class_id).or_default();
            if !function.is_def_statement {
                row.generated.insert(function.name);
            } else if function.is_property_getter {
                row.attributes.insert(function.name);
            } else {
                row.methods.insert(function.name);
            }
        }
        let paths: Vec<_> = found
            .class_definitions
            .values()
            .map(|class| (class.class_id, path(class, &found.class_definitions)))
            .collect();
        for (id, path) in paths {
            let row = rows.entry(id).or_default();
            row.path = format!("{}.{path}", found.module_name);
            row.module.clone_from(&found.module_name);
            row.project = project;
        }
        let mut names = Vec::new();
        for class in found.class_definitions.into_values() {
            let id = (found.module_id, class.class_id);
            let (Mro::Resolved(mro), Some(mut row)) = (class.mro, rows.remove(&class.class_id))
            else {
                continue;
            };
            row.mro = mro;
            let fields = class.fields.into_iter();
            let written = fields.filter(|(_, field)| field.declaration_kind.is_some());
            row.attributes.extend(written.map(|(name, _)| name));
            self.declared.insert(id, row);
            names.push((id, class.name_location));
        }
        names
    }

    /// Keep that Pyrefly does not know a base of the class, and the bases before it.
    pub(super) fn leave_open(&mut self, class: Id, before: &[Class]) {
        let mut sure = HashSet::new();
        for base in before {
            sure.insert(base.id());
            let mro = self.declared.get(&base.id()).into_iter();
            sure.extend(mro.flat_map(|base| &base.mro).map(Class::id));
        }
        if let Some(row) = self.declared.get_mut(&class) {
            row.before_unknown = Some(sure);
        }
    }

    /// The modules of the bases that have no definition yet.
    pub(super) fn missing_modules(&self) -> BTreeSet<u32> {
        let bases = self.declared.values().flat_map(|class| &class.mro);
        bases
            .filter(|base| !self.declared.contains_key(&base.id()))
            .map(|base| base.module_id)
            .collect()
    }

    /// The member `name` of the first class that declares it, in the order of the report.
    /// `of_class`: the value is the class itself. `None`: the report does not decide it.
    pub(super) fn member(&self, class: &Class, name: &str, of_class: bool) -> Option<Member> {
        let outside = |class: &Class| self.outside.contains(&class.module_id);
        let Some(own) = self.declared.get(&class.id()).filter(|own| own.project) else {
            return outside(class).then(|| class.outside_member(name));
        };
        let mut open: Vec<&HashSet<Id>> = Vec::new();
        let (mut library, mut unread, mut generated) = (None, false, false);
        for candidate in std::iter::once(class).chain(&own.mro) {
            let id = candidate.id();
            let row = self.declared.get(&id);
            if row.is_none() && !outside(candidate) {
                return None;
            }
            let Some(row) = row else {
                (library, unread) = (Some(candidate), true);
                continue;
            };
            if row.has(name) {
                let sure = !unread && open.iter().all(|before| before.contains(&id));
                return (sure || !row.project).then(|| row.member(name));
            }
            open.extend(&row.before_unknown);
            generated |= row.generated.contains(name);
            library = library.or((!row.project).then_some(candidate));
        }
        // A metaclass or Python itself can add the member of a class with a base outside.
        let added = library.filter(|_| unread || of_class || generated);
        Some(added.map_or_else(|| own.member(name), |base| base.outside_member(name)))
    }

    pub(super) fn into_members(self) -> ClassMembers {
        let classes = self.declared.into_values().filter(|class| class.project);
        ClassMembers(
            classes
                .map(|class| (class.path, class.attributes))
                .collect(),
        )
    }
}

/// The written fields and properties of each class, by the name of the class.
#[derive(Default)]
pub(in crate::survey) struct ClassMembers(HashMap<String, BTreeSet<String>>);

impl ClassMembers {
    /// Add to each class the attributes of the type report that have no record.
    pub(in crate::survey) fn complete(&self, records: &mut [Record<SymbolFact>]) {
        let known: HashSet<_> = records
            .iter()
            .filter_map(|row| row.payload().fields().qualified_name.map(str::to_owned))
            .collect();
        for record in records {
            let Some(class) = record.class_mut() else {
                continue;
            };
            let Some(attributes) = self.0.get(&class.qualified_name) else {
                continue;
            };
            let declared = |name: &str| {
                known.contains(&format!("{}.{name}", class.qualified_name))
                    || class
                        .attribute_declarations
                        .iter()
                        .any(|row| row.name == name)
            };
            let missing = attributes.iter().filter(|name| !declared(name)).cloned();
            class.unrecorded_attributes = Some(missing.collect());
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
