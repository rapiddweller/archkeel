// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The classes and the methods that the definitions of the type report list.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::de::IgnoredAny;
use serde::Deserialize;

use archkeel_facts::vocab::MemberKind;
use archkeel_facts::{FactData, Record, SymbolFact};

/// One member that a read or a write can reach.
#[derive(Clone)]
pub(super) struct Member {
    pub(super) name: String,
    pub(super) module: String,
    /// A class of the project has the member.
    pub(super) project: bool,
}

#[derive(Clone, Deserialize)]
pub(super) struct Class {
    module_id: u32,
    class_id: u32,
    module_name: String,
    class_name: String,
}

/// A function that a call graph names.
#[derive(Clone, Deserialize)]
pub(super) struct FunctionName {
    module_id: u32,
    module_name: String,
    function_id: String,
    pub(super) function_name: String,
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
    /// False when no `def` writes it. Pyrefly omits the field for a written one.
    #[serde(default = "written")]
    is_def_statement: bool,
}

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
    #[serde(default)]
    bases: Vec<IgnoredAny>,
    mro: Mro,
    /// No class statement writes it, for example the class of `namedtuple(...)`.
    #[serde(default)]
    is_synthesized: bool,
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

/// The kinds in a fixed order. The last one wins when a class defines a name more than once.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::survey) enum Kind {
    /// A generated method, or a field that holds a function. The report does not tell which.
    Unwritten,
    Method,
    Property,
    Field,
}

impl Kind {
    fn member(self) -> MemberKind {
        match self {
            Self::Field | Self::Property => MemberKind::Attribute,
            Self::Method | Self::Unwritten => MemberKind::Method,
        }
    }
}

struct Declared {
    /// The name of the module, of the classes around the class and of the class.
    path: String,
    members: HashMap<String, Kind>,
    mro: Vec<Class>,
}

/// What the modules of the project define.
#[derive(Default)]
pub(super) struct Classes {
    declared: BTreeMap<(u32, u32), Declared>,
    /// The class of each written method.
    methods: HashMap<(u32, String), u32>,
    /// The classes with a written base that the report does not list.
    partial: HashSet<(u32, u32)>,
    /// Written `__slots__` omitted by the report (`None` if computed): provider gaps, never members.
    unlisted_slots: HashMap<(u32, u32), Option<HashSet<String>>>,
    /// The modules that the report places outside the project.
    pub(super) outside: HashSet<u32>,
}

impl Classes {
    /// `written` gives the number of the bases in the class statement with this location.
    pub(super) fn define<'b>(
        &mut self,
        found: Definitions,
        written: impl Fn(&str) -> Option<(Option<usize>, Option<&'b Option<HashSet<String>>>)>,
    ) {
        let mut members: HashMap<u32, HashMap<_, _>> = HashMap::new();
        for (id, function) in found.function_definitions {
            let Parent::Class { class_id } = function.parent else {
                continue;
            };
            let kind = if !function.is_def_statement {
                Kind::Unwritten
            } else if function.is_property_getter {
                Kind::Property
            } else {
                Kind::Method
            };
            let row = members.entry(class_id).or_default();
            let known = row.entry(function.name).or_insert(kind);
            *known = kind.max(*known);
            if kind != Kind::Unwritten {
                self.methods.insert((found.module_id, id), class_id);
            }
        }
        let paths: HashMap<_, _> = found
            .class_definitions
            .values()
            .map(|class| (class.class_id, path(class, &found.class_definitions)))
            .collect();
        for class in found.class_definitions.into_values() {
            let id = class.class_id;
            let (Mro::Resolved(mro), Some(path)) = (class.mro, paths.get(&id)) else {
                continue;
            };
            let listed = class.bases.len();
            let (count, slots) = written(&class.name_location).unwrap_or((None, None));
            let synthesized = class.is_synthesized && listed > 0;
            if !count.map_or(synthesized, |c| c == listed) {
                self.partial.insert((found.module_id, id));
            }
            if let Some(slot_set) = slots.filter(|s| s.as_ref().is_none_or(|n| !n.is_empty())) {
                self.unlisted_slots
                    .insert((found.module_id, id), slot_set.clone());
            }
            let mut members = members.remove(&id).unwrap_or_default();
            let fields = class.fields.into_iter();
            let fields = fields.filter(|(_, field)| field.declaration_kind.is_some());
            members.extend(fields.map(|(name, _)| (name, Kind::Field)));
            let path = format!("{}.{path}", found.module_name);
            let declared = Declared { path, members, mro };
            self.declared.insert((found.module_id, id), declared);
        }
    }

    /// The method that a call graph names. `None`: a function without a written class of the
    /// project, for example the function that a field holds.
    pub(super) fn method(&self, called: &FunctionName) -> Option<Member> {
        let outside = self.outside.contains(&called.module_id);
        let owner = if outside {
            called.module_name.clone()
        } else {
            let id = (called.module_id, called.function_id.clone());
            let class = (called.module_id, *self.methods.get(&id)?);
            self.declared.get(&class)?.path.clone()
        };
        Some(Member {
            name: format!("{owner}.{}", called.function_name),
            module: called.module_name.clone(),
            project: !outside,
        })
    }

    /// The first class of the project that declares `name`, in the order of the report, and true.
    /// False: no class declares it, or the call graph names it. `None`: the report has no
    /// definition of a class of the project, a class before that one has a base that the report does
    /// not list, or a class outside the project comes first and can have the member.
    /// `named`: what the call graph names for this class. `up`: the read of `super()`.
    pub(super) fn declared(
        &self,
        (class, name, up): (&Class, &str, bool),
        named: &[Member],
    ) -> Option<(Member, bool)> {
        let own = self.declared.get(&(class.module_id, class.class_id));
        let (mut holder, mut known, mut outside) = (class, true, false);
        let order = std::iter::once(class).chain(own.into_iter().flat_map(|own| &own.mro));
        for (index, candidate) in order.enumerate() {
            let key = (candidate.module_id, candidate.class_id);
            let row = self.declared.get(&key);
            let member = row.and_then(|row| row.members.get(name));
            if let Some(kind) = member.filter(|_| index > 0 || !up) {
                let member = self.of(candidate, name);
                let reached = named.iter().any(|row| row.name == member.name);
                let generated = *kind == Kind::Unwritten && !named.is_empty();
                return (known && (!outside || reached)).then_some((member, !generated));
            }
            let slot_gap = !(index == 0 && up)
                && self
                    .unlisted_slots
                    .get(&key)
                    .is_some_and(|s| s.as_ref().is_none_or(|n| n.contains(name)));
            known &= !self.partial.contains(&key) && !slot_gap;
            if row.is_none() {
                // The base outside can have the member. A later base can also have it.
                holder = Some(candidate).filter(|row| self.outside.contains(&row.module_id))?;
                outside = true;
            }
            let library = |row: &Member| !row.project && row.module == candidate.module_name;
            if row.is_none() && named.iter().any(library) {
                break;
            }
        }
        Some((self.of(if known { holder } else { class }, name), false))
    }

    fn of(&self, class: &Class, name: &str) -> Member {
        let declared = self.declared.get(&(class.module_id, class.class_id));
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

    pub(super) fn into_members(self) -> ClassMembers {
        let mut found = HashMap::<_, HashMap<_, _>>::new();
        for mut class in self.declared.into_values() {
            class.members.retain(|_, kind| *kind != Kind::Unwritten);
            // Two branches of a module can write a class with the same name.
            found.entry(class.path).or_default().extend(class.members);
        }
        ClassMembers(found)
    }
}

/// The written members of each class, by the name of the class.
#[derive(Default)]
pub(in crate::survey) struct ClassMembers(HashMap<String, HashMap<String, Kind>>);

impl ClassMembers {
    /// List in each class the members of the type report that have no record.
    pub(in crate::survey) fn complete(&self, records: &mut [Record<SymbolFact>]) {
        let known: HashSet<_> = records
            .iter()
            .filter_map(|row| row.payload().fields().qualified_name.map(str::to_owned))
            .collect();
        for class in records.iter_mut().filter_map(Record::class_mut) {
            let Some(members) = self.0.get(&class.qualified_name) else {
                continue;
            };
            let recorded = |name: &str| {
                let mut fields = class.attribute_declarations.iter();
                fields.any(|row| row.name == name)
                    || known.contains(&format!("{}.{name}", class.qualified_name))
            };
            let missing: Vec<_> = members.iter().filter(|(name, _)| !recorded(name)).collect();
            for inventory in &mut class.member_inventories {
                let rows = missing
                    .iter()
                    .filter(|(_, kind)| kind.member() == inventory.kind);
                let mut names: Vec<_> = rows.map(|(name, _)| (*name).clone()).collect();
                names.sort_unstable();
                inventory.listed = Some(names);
            }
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
