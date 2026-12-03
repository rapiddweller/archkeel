// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The facts and the assessments that the comparison of a UML target shares (AD-494).

use crate::reason::AbsentSymbol;
use archkeel_contract::{Entity, Target, VisibilityKind};

use crate::graph::Graph;
use crate::imports::Import;
use crate::model::Model;

/// One assessment of the target that differs from the facts: the FAIL evidence of the row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UmlDiff {
    /// The id of the target element: an entity, a relationship or the entity of a scope.
    pub subject: String,
    /// The fact that differs: a module or an import edge `source -> target`.
    pub fact: String,
    /// The closed word that names why the fact differs.
    pub cause: &'static str,
    /// The evidence rows of the difference.
    pub evidence: Vec<String>,
}

/// The available evidence for one comparison.
pub enum Assessed {
    /// The observation matches the target.
    Pass,
    /// The observation differs from the target.
    Fail(UmlDiff),
    /// Evidence is missing for the stated reason.
    Unknown(String),
    /// A target symbol that the symbol inventory does not hold (#2089): its qualified name.
    Absent(AbsentSymbol),
}

/// The facts that the comparison reads: the modules, the imports and the symbol table.
pub(crate) struct Facts<'m> {
    pub(crate) model: &'m Model,
    pub(crate) language: &'static str,
    /// The qualified names of the module entities of the target: the modules that it reads.
    pub(crate) read: &'m [&'m str],
    /// The profile keeps a type namespace apart from a value namespace (AD-512).
    pub(crate) namespaces: bool,
}

impl<'m> Facts<'m> {
    pub(crate) fn of(model: &'m Model, read: &'m [&'m str]) -> Self {
        let observed = model.graph().observed();
        Facts {
            model,
            language: observed.analysis.language,
            read,
            namespaces: observed.analysis.namespaces,
        }
    }

    pub(crate) fn import_coverage(&self) -> Option<Assessed> {
        let graph = self.model.graph();
        if !graph.observed().analysis.written_sites_required {
            return None;
        }
        let Some(doors) = graph.written_doors() else {
            return Some(Assessed::Unknown(
                "missing Rust written site coverage".to_owned(),
            ));
        };
        if let Some(archkeel_facts::door::Unavailability::Failed { cause }) = doors.unavailable() {
            return Some(Assessed::Unknown(
                crate::causes::Cause::FactsFailed(cause).to_string(),
            ));
        }
        (!doors.complete())
            .then(|| Assessed::Unknown("missing Rust written site coverage".to_owned()))
    }

    pub(crate) fn unresolved_imports(&self, reads: impl Fn(&str) -> bool) -> Option<Assessed> {
        let doors = self.model.graph().written_doors()?;
        crate::written_doors::unresolved_receipt(doors, |source| {
            self.model.selects(source) && reads(source)
        })
        .err()
        .map(|reason| Assessed::Unknown(reason.to_string()))
    }

    /// The symbol table of the run, or the cause that it decides nothing (AD-512).
    pub(crate) fn symbols(&self) -> Result<&'m crate::symbols::Symbols, String> {
        if !self.model.graph().observed().analysis.symbol_facts {
            return Err(format!(
                "the {} collector states no symbol facts",
                self.language
            ));
        }
        let Some(table) = self.model.graph().symbols() else {
            return Err("the run has no symbol table".to_owned());
        };
        match &table.broken {
            Some(why) => Err(format!("the symbol facts are not consistent: {why}")),
            None => Ok(table),
        }
    }

    /// The sites of the symbols, or the cause that the collector states none (AD-518): a
    /// relationship of a target is then undecided, and no class has a base receipt.
    pub(crate) fn sites(&self) -> Result<(), String> {
        if self.model.graph().observed().analysis.symbol_sites {
            return Ok(());
        }
        Err(format!(
            "the {} collector states no symbol sites",
            self.language
        ))
    }

    /// The modules of the reply named `name`, when `language` is the language of the reply.
    pub(crate) fn modules(&self, name: &str, language: &str) -> Vec<&'m crate::modules::Module> {
        if language != self.language {
            return Vec::new();
        }
        Graph::module_rows(self.model.graph())
            .map(|(_, module)| module)
            .filter(|module| module.name() == name)
            .collect()
    }

    /// True when the reply has the resolved local import edge `source -> target` that release
    /// 4.0.1 counts. A call that names its module with no specifier (`importlib.import_module`)
    /// is not counted there; a call with a specifier (`import("./m")`) is (AD-536).
    pub(crate) fn has_edge(&self, source: &str, target: &str) -> bool {
        self.edges(source, target)
            .any(|import| !import.call_by_name())
    }

    /// True when the only import edge `source -> target` is a call that names its module.
    pub(crate) fn has_call_edge(&self, source: &str, target: &str) -> bool {
        self.edges(source, target).next().is_some() && !self.has_edge(source, target)
    }

    fn edges<'a>(&'a self, source: &'a str, target: &'a str) -> impl Iterator<Item = &'a Import> {
        let imports = self.model.graph().imports().iter();
        imports.filter(move |import| {
            import.resolved == crate::imports::Resolved::Local
                && import.source_module == source
                && import.target_module == target
        })
    }
}

/// The entity of the target with the id `id`.
pub(crate) fn entity<'t>(target: &'t Target, id: &str) -> Option<&'t Entity> {
    target
        .entities()
        .iter()
        .find(|item| item.id().as_text() == id)
}

/// True when an entity states no detail that a module fact cannot hold.
pub(crate) fn plain(entity: &Entity) -> bool {
    entity.signature().is_none()
        && *entity.visibility().kind() == VisibilityKind::Unknown
        && entity.annotation().is_none()
        && entity.modifiers().is_empty()
        && entity.initializer().is_none()
}

/// The word of a closed contract value.
pub(crate) fn word<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}
