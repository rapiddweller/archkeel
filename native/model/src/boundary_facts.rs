// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The symbol records that `boundary_types` reads (AD-550): the callables with the shape of each
//! written type, the classes, and the one plain import that binds a name of a module.
//!
//! The table names no language. A record that the collector does not write is absent, and an
//! absent record is a named gap of the rule, never an empty answer. A name has a definition when
//! the collector wrote the record of its one binder, or a route when one plain import binds it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use archkeel_facts::data::ImportData;
use archkeel_facts::envelope::{
    Evidence, Facts, ScalarBinding, ScalarCandidate, ScalarEvidenceV1, ScalarObstacle,
};
use archkeel_facts::standard::{StandardFacts, Wrapped};
use archkeel_facts::type_shape::{Binding, TypeShape};
use archkeel_facts::vocab::{ClassKind, MethodKind};
use archkeel_facts::{FactData, ImportFact, Record, Section, SymbolFact};

/// One parameter of a callable: its name as the record writes it and its written type.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Slot {
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) shape: Option<TypeShape>,
}

/// A function or a method with a record.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Callable {
    pub(crate) name: String,
    pub(crate) method: Option<MethodKind>,
    pub(crate) slots: Vec<Slot>,
    /// `None` when the collector wrote no shape for this callable.
    pub(crate) returns: Option<TypeShape>,
    pub(crate) evidence: Vec<String>,
}

/// A class with a record.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Class {
    pub(crate) kind: Option<ClassKind>,
    /// The target of each base, as the collector proves it.
    pub(crate) bases: Vec<String>,
    /// Each name that the body binds, or `None` when the body is withheld.
    pub(crate) members: Option<Vec<String>>,
    /// The names that the class declares as attributes.
    pub(crate) attributes: HashSet<String>,
    /// The qualified names of the methods that have a record.
    pub(crate) methods: Vec<String>,
    pub(crate) evidence: Vec<String>,
}

/// What a qualified name is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Entry {
    Callable(Callable),
    Class(Class),
    /// A constant, an alias or another named value: no callable and no class.
    Value,
}

/// The entry that one symbol record gives.
fn entry_of(fact: &SymbolFact, evidence: Vec<String>) -> Entry {
    match fact {
        SymbolFact::Function(data) | SymbolFact::Method(data) => Entry::Callable(Callable {
            name: data.name.clone(),
            method: data.method_kind,
            slots: data
                .parameters
                .iter()
                .map(|item| Slot {
                    name: item.name.clone(),
                    kind: item.kind.clone(),
                    shape: item.shape.clone(),
                })
                .collect(),
            returns: data.returns_shape.clone(),
            evidence,
        }),
        SymbolFact::Class(data) => Entry::Class(Class {
            kind: data.class_kind,
            bases: data
                .base_declarations
                .iter()
                .flat_map(|base| base.targets.clone())
                .collect(),
            members: data.class_members.clone(),
            attributes: data
                .attribute_declarations
                .iter()
                .map(|item| item.name.clone())
                .collect(),
            methods: Vec::new(),
            evidence,
        }),
        _ => Entry::Value,
    }
}

/// The one plain import that binds a name of a module.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Route {
    target_module: String,
    symbol: Option<String>,
}

impl Route {
    fn from_import(data: &ImportData) -> Result<Self, RouteBlock> {
        if let Some(blocked) = RouteBlock::import(data, data.source_binding_unique == Some(true)) {
            return Err(blocked);
        }
        Ok(Self {
            target_module: data.target_module.as_str().to_owned(),
            symbol: data.symbol.clone().filter(|symbol| !symbol.is_empty()),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ObservedImport {
    route: Result<Route, RouteBlock>,
    sites: Vec<String>,
    scalar: Option<ScalarHop>,
}

impl ObservedImport {
    fn mark_multiple(&mut self, site: impl FnOnce() -> Option<String>, scalar: Option<ScalarHop>) {
        self.route = Err(RouteBlock::MultipleImports);
        if self.sites.len() < 2 {
            self.sites.extend(site());
        }
        self.scalar = self.scalar.take().or(scalar);
        if let Some(hop) = &mut self.scalar {
            hop.blocked = Some(RouteBlock::MultipleImports);
        }
    }
}

/// An observed `from` hop before the old module withholding filter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ScalarHop {
    pub(crate) module: String,
    pub(crate) symbol: String,
    pub(crate) blocked: Option<RouteBlock>,
    pub(crate) local: bool,
}

impl ScalarHop {
    fn of(record: &Record<ImportFact>, evidence: Option<&ScalarEvidenceV1>) -> Option<Self> {
        let evidence = evidence?;
        let data = record.data.data();
        let symbol = data.symbol.as_ref().filter(|s| !s.is_empty())?;
        let sole = evidence.sole_imports.get(&record.id);
        Some(Self {
            module: data.target_module.as_str().to_owned(),
            symbol: symbol.clone(),
            blocked: RouteBlock::import(data, sole.is_some()),
            local: sole == Some(&true),
        })
    }
}

/// What stopped the route, based on the import records or the walk limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RouteBlock {
    SourceBindingNotUnique,
    MultipleImports,
    NonModuleImport,
    TypeCheckingImport,
    HopLimit,
}

impl RouteBlock {
    fn import(data: &ImportData, sole: bool) -> Option<Self> {
        if data.under_type_checking {
            Some(Self::TypeCheckingImport)
        } else if !data.module_level_import {
            Some(Self::NonModuleImport)
        } else if !sole {
            Some(Self::SourceBindingNotUnique)
        } else {
            None
        }
    }
}

/// The records of one reply that the rule reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BoundaryFacts {
    entries: HashMap<String, Entry>,
    imports: HashMap<(String, String), ObservedImport>,
    scalar: Option<ScalarIndex>,
    /// What the collector states about the standard library (AD-782): read only under the premise.
    standard: StandardFacts,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ScalarIndex {
    candidates: HashMap<(String, String), ScalarCandidate>,
    obstacles: Vec<(ScalarObstacle, String)>,
    module_getattr: std::collections::BTreeMap<String, String>,
    gap_sites: HashMap<String, String>,
}

impl ScalarIndex {
    fn record(&mut self, candidate: &ScalarCandidate) {
        let key = (candidate.module.clone(), candidate.name.clone());
        self.candidates
            .entry(key)
            .and_modify(|stored| {
                if candidate.site < stored.site {
                    *stored = candidate.clone();
                }
                stored.binding = Some(ScalarBinding::NotSole);
            })
            .or_insert_with(|| candidate.clone());
    }

    fn of(scalar: &ScalarEvidenceV1, facts: &Facts) -> Self {
        let evidence: HashMap<_, _> = facts.evidence.iter().map(|site| (&site.id, site)).collect();
        let gap_sites = facts.coverage.gaps.iter().map(|gap| {
            let site = gap
                .evidence_ids
                .iter()
                .find_map(|id| evidence.get(id))
                .map_or_else(
                    || gap.title.clone(),
                    |site| format!("{}:{}", site.file, site.line),
                );
            (gap.id.as_str().to_owned(), site)
        });
        let mut index = Self {
            candidates: HashMap::new(),
            obstacles: scalar.obstacles.clone(),
            module_getattr: scalar.module_getattr.clone(),
            gap_sites: gap_sites.collect(),
        };
        for candidate in &scalar.candidates {
            index.record(candidate);
        }
        index
    }
}

/// What the collector states about one name of the standard library (AD-782).
pub(crate) enum Standard<'a> {
    /// A type that it names: it counts under the premise `standard_library_unchanged`.
    Type,
    /// A type that code of the repository may change, with the reason.
    Changed(&'a str),
}

/// What a name resolves to.
pub(crate) enum Origin<'a> {
    /// The record of the definition, with its qualified name.
    Defined(&'a str, &'a Entry),
    /// A whole module: a name of an `import m`.
    Module,
    /// The last name the walk reached, with any observed block and its import sites.
    Missing {
        module: String,
        qualified: String,
        blocked: Option<(RouteBlock, &'a [String])>,
    },
}

impl BoundaryFacts {
    /// The table of the symbol and import records of a reply.
    pub(crate) fn derive(facts: &Facts, live: bool) -> Self {
        let scalar = facts.scalar_evidence.as_ref().filter(|_| live);
        let mut table = BoundaryFacts {
            standard: facts.standard.clone().unwrap_or_default(),
            scalar: scalar.map(|scalar| ScalarIndex::of(scalar, facts)),
            ..BoundaryFacts::default()
        };
        for section in &facts.sections {
            match section {
                Section::Symbols(records) => table.symbols(records),
                Section::Imports(records) => table.imports(records, &facts.evidence, scalar),
                _ => {}
            }
        }
        table
    }

    fn symbols(&mut self, records: &[Record<SymbolFact>]) {
        let mut methods: HashMap<String, Vec<String>> = HashMap::new();
        for record in records {
            let name = record.data.fields().qualified_name.unwrap_or_default();
            let evidence = record
                .evidence_ids
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect();
            if let SymbolFact::Method(data) = &record.data {
                let parent = data.parent.clone().unwrap_or_default();
                methods.entry(parent).or_default().push(name.to_owned());
            }
            self.entries
                .insert(name.to_owned(), entry_of(&record.data, evidence));
        }
        for (class, mut found) in methods {
            if let Some(Entry::Class(entry)) = self.entries.get_mut(&class) {
                found.sort();
                entry.methods = found;
            }
        }
    }

    fn imports(
        &mut self,
        records: &[Record<ImportFact>],
        evidence: &[Evidence],
        scalar: Option<&ScalarEvidenceV1>,
    ) {
        use std::collections::hash_map::Entry::{Occupied, Vacant};

        let by_id: HashMap<_, _> = evidence.iter().map(|site| (&site.id, site)).collect();
        let mut seen = HashMap::new();
        for record in records {
            let data = record.data.data();
            let Some(binding) = &data.binding else {
                continue;
            };
            let key = (data.source_module.as_str().to_owned(), binding.clone());
            let site = || {
                record
                    .evidence_ids
                    .iter()
                    .find_map(|id| by_id.get(id))
                    .map(|site| format!("{}:{}", site.file, site.line))
            };
            let scalar = ScalarHop::of(record, scalar);
            match seen.entry(key) {
                Occupied(mut entry) => ObservedImport::mark_multiple(entry.get_mut(), site, scalar),
                Vacant(entry) => {
                    entry.insert(ObservedImport {
                        route: Route::from_import(data),
                        sites: site().into_iter().collect(),
                        scalar,
                    });
                }
            }
        }
        self.imports = seen;
    }

    pub(crate) fn scalar_hop(&self, module: &str, name: &str) -> Option<(&ScalarHop, &[String])> {
        let import = self.imports.get(&(module.to_owned(), name.to_owned()))?;
        Some((import.scalar.as_ref()?, import.sites.as_slice()))
    }

    pub(crate) fn scalar_candidate(&self, module: &str, name: &str) -> Option<&ScalarCandidate> {
        self.scalar
            .as_ref()?
            .candidates
            .get(&(module.to_owned(), name.to_owned()))
    }

    pub(crate) fn scalar_module_getattr(&self, module: &str) -> Option<&str> {
        self.scalar
            .as_ref()?
            .module_getattr
            .get(module)
            .map(String::as_str)
    }

    pub(crate) fn scalar_obstacles(&self) -> Option<&[(ScalarObstacle, String)]> {
        Some(self.scalar.as_ref()?.obstacles.as_slice())
    }

    pub(crate) fn scalar_gap_site(&self, id: &str) -> Option<&str> {
        self.scalar.as_ref()?.gap_sites.get(id).map(String::as_str)
    }

    pub(crate) fn canonical_protocol(&self, target: &str) -> bool {
        self.standard.protocol_unchanged
            && matches!(self.entry(target), Some(Entry::Class(class))
        if class.kind == Some(ClassKind::Protocol)
            && class.bases == ["typing.Protocol"]
            && class.members.as_ref().is_some_and(|members| !IntoIterator::into_iter(Vec::as_slice(members)).any(|name| name == "_is_protocol")))
            && target
                .rsplit_once('.')
                .is_some_and(|(module, _)| self.standard.protocol_members.contains_key(module))
    }

    pub(crate) fn protocol_member(&self, shape: &TypeShape, protocol: &str) -> Option<bool> {
        match shape {
            TypeShape::Named {
                binding: Binding::Defined { target } | Binding::Imported { target },
                ..
            } => match self.origin_of(target) {
                Origin::Defined(name, Entry::Class(_)) => Some(name == protocol),
                _ => None,
            },
            TypeShape::Unannotated {}
            | TypeShape::Nothing {}
            | TypeShape::Primitive { .. }
            | TypeShape::Dynamic { .. } => Some(false),
            _ => None,
        }
    }

    pub(crate) fn annotation_text(shape: &TypeShape) -> String {
        TypeShape::text(shape).to_owned()
    }

    pub(crate) fn standard(&self) -> &StandardFacts {
        &self.standard
    }

    /// The entry of a qualified name.
    pub(crate) fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries.get(name)
    }

    /// What `name` of `module` is: a definition, or the origin that the one plain import binds,
    /// followed through at most eight hops. `Missing` names the module that holds no record.
    pub(crate) fn origin<'a>(&'a self, module: &str, name: &str) -> Origin<'a> {
        let (mut module, mut name) = (module.to_owned(), name.to_owned());
        let mut last_sites: &[String] = &[];
        for _ in 0..8 {
            let qualified = format!("{module}.{name}");
            if let Some((key, entry)) = self.entries.get_key_value(&qualified) {
                return Origin::Defined(key.as_str(), entry);
            }
            let Some(import) = self.imports.get(&(module.clone(), name.clone())) else {
                return Origin::Missing {
                    module,
                    qualified,
                    blocked: None,
                };
            };
            let route = match &import.route {
                Ok(route) => route,
                Err(cause) => {
                    return Origin::Missing {
                        module,
                        qualified,
                        blocked: Some((*cause, &import.sites)),
                    };
                }
            };
            match &route.symbol {
                Some(symbol) => (module, name) = (route.target_module.clone(), symbol.clone()),
                None => return Origin::Module,
            }
            last_sites = &import.sites;
        }
        let qualified = format!("{module}.{name}");
        Origin::Missing {
            module,
            qualified,
            blocked: Some((RouteBlock::HopLimit, last_sites)),
        }
    }

    /// The origin of a qualified name `module.name`.
    pub(crate) fn origin_of<'a>(&'a self, qualified: &str) -> Origin<'a> {
        match qualified.rsplit_once('.') {
            Some((module, name)) => self.origin(module, name),
            None => Origin::Missing {
                module: String::new(),
                qualified: qualified.to_owned(),
                blocked: None,
            },
        }
    }
}

/// What the collector states about the standard library name `qualified`, if anything (AD-782).
pub(crate) fn standard_of<'a>(facts: &'a BoundaryFacts, qualified: &str) -> Option<Standard<'a>> {
    let stated = &facts.standard;
    if let Some(reason) = BTreeMap::get(&stated.changed, qualified) {
        return Some(Standard::Changed(reason));
    }
    BTreeSet::contains(&stated.types, qualified).then_some(Standard::Type)
}

/// The form that a decorated definition of the scan exposes, when the collector models it.
pub(crate) fn wrapped_of<'a>(facts: &'a BoundaryFacts, qualified: &str) -> Option<&'a Wrapped> {
    BTreeMap::get(&facts.standard.wrapped, qualified)
}

/// The slots of a wrapped form, as the reader reads the slots of a record.
pub(crate) fn slots_of(slots: &[archkeel_facts::standard::WrappedSlot]) -> Vec<Slot> {
    let slot = |item: &archkeel_facts::standard::WrappedSlot| Slot {
        name: item.name.clone(),
        kind: item.kind.clone(),
        shape: item.shape.clone(),
    };
    IntoIterator::into_iter(slots).map(slot).collect()
}

/// The standard library names that a written position reads by name, if any (#1718).
pub(crate) fn positions_of<'a>(
    facts: &'a BoundaryFacts,
    key: &str,
) -> Option<&'a BTreeSet<String>> {
    BTreeMap::get(&facts.standard.positions, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use archkeel_facts::envelope::ScalarKind;

    #[test]
    fn a_second_candidate_blocks_even_if_both_claim_a_sole_binder() {
        let first = ScalarCandidate {
            module: "app.constants".to_owned(),
            name: "VALUE".to_owned(),
            kind: ScalarKind::Integer,
            literal: "1".to_owned(),
            site: "app/constants.py:1".to_owned(),
            binding: Some(ScalarBinding::Sole),
        };
        let second = ScalarCandidate {
            literal: "2".to_owned(),
            site: "app/constants.py:2".to_owned(),
            ..first.clone()
        };
        for order in [[&first, &second], [&second, &first]] {
            let mut index = ScalarIndex::default();
            for candidate in order {
                index.record(candidate);
            }
            let key = (first.module.clone(), first.name.clone());
            let stored = index
                .candidates
                .get(&key)
                .expect("the candidate is retained");
            assert_eq!(stored.binding, Some(ScalarBinding::NotSole));
            assert_eq!(stored.site, first.site);
        }
    }
}
