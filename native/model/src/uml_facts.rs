// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The facts and coverage of the UML comparison (AD-494).

use archkeel_contract::Entity;

use crate::graph::Graph;
use crate::imports::Import;
use crate::model::Model;
use crate::reason::{AbsentSymbol, Reason};
use crate::symbols::{Entity as SymbolEntity, Symbols};

/// The facts that the comparison reads: the modules, the imports and the symbol table.
pub struct UmlFacts<'m> {
    model: &'m Model,
    language: &'static str,
    /// The qualified names of the module entities of the target: the modules that it reads.
    read: &'m [&'m str],
    /// The profile keeps a type namespace apart from a value namespace (AD-512).
    namespaces: bool,
}

impl<'m> UmlFacts<'m> {
    /// Bind the evidence to the model and the module names that the target reads.
    pub fn of(model: &'m Model, read: &'m [&'m str]) -> Self {
        let observed = model.graph().observed();
        Self {
            model,
            language: observed.analysis.language,
            read,
            namespaces: observed.analysis.namespaces,
        }
    }

    /// The first gap in the compiler import inventory, if it is required.
    pub fn import_gap(&self) -> Option<String> {
        let graph = self.model.graph();
        if !graph.observed().analysis.written_sites_required {
            return None;
        }
        let Some(doors) = graph.written_doors() else {
            return Some("missing Rust written site coverage".to_owned());
        };
        if let Some(archkeel_facts::door::Unavailability::Failed { cause }) = doors.unavailable() {
            return Some(crate::causes::Cause::FactsFailed(cause).to_string());
        }
        (!doors.complete()).then(|| "missing Rust written site coverage".to_owned())
    }

    /// An unresolved written site in a source that the import comparison reads.
    pub fn unresolved_import_gap(&self, reads: impl Fn(&str) -> bool) -> Option<String> {
        let doors = self.model.graph().written_doors()?;
        crate::written_doors::unresolved_receipt(doors, |source| {
            self.model.selects(source) && reads(source)
        })
        .err()
        .map(|reason| reason.to_string())
    }

    /// The admitted symbol table of the run, or the reason that it is unavailable (AD-512).
    pub fn symbols(&self) -> Result<&'m Symbols, String> {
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

    /// The observed definitions and references that a declared symbol can name.
    pub fn matching(&self, wanted: &Entity) -> Result<Vec<&'m SymbolEntity>, String> {
        let table = self.symbols()?;
        Ok(crate::uml_symbols::matches(
            table,
            self.language,
            self.namespaces,
            wanted,
        ))
    }

    /// The cause the collector states for an absent symbol or its module (#2089).
    pub fn absent(&self, name: &str) -> AbsentSymbol {
        crate::uml_symbols::absent(self.model.graph(), name)
    }

    /// The sites of the symbols, or the reason that the collector states none (AD-518).
    pub fn sites(&self) -> Result<(), String> {
        if self.model.graph().observed().analysis.symbol_sites {
            return Ok(());
        }
        Err(format!(
            "the {} collector states no symbol sites",
            self.language
        ))
    }

    /// The modules of the reply named `name`, when `language` is the language of the reply.
    pub fn modules(&self, name: &str, language: &str) -> Vec<&'m crate::modules::Module> {
        if language != self.language {
            return Vec::new();
        }
        Graph::module_rows(self.model.graph())
            .map(|(_, module)| module)
            .filter(|module| module.name() == name)
            .collect()
    }

    /// The language of the observations.
    pub fn language(&self) -> &'static str {
        self.language
    }

    /// The graph that holds the modules, packages and edges of the run.
    pub fn graph(&self) -> &'m Graph {
        self.model.graph()
    }

    /// The run coverage required by the target.
    pub fn coverage(&self) -> Result<(), Reason> {
        crate::scope::uml_coverage(self.model, self.read)
    }

    /// Whether the written inventory has coverage for the target.
    pub fn written_complete(&self) -> bool {
        crate::scope::uml_run(self.model, self.read)
    }

    /// True when the reply has the resolved local import edge `source -> target` that release
    /// 4.0.1 counts. A call that names its module with no specifier (`importlib.import_module`)
    /// is not counted there; a call with a specifier (`import("./m")`) is (AD-536).
    pub fn has_edge(&self, source: &str, target: &str) -> bool {
        self.edges(source, target)
            .any(|import| !import.call_by_name())
    }

    /// True when a call names the module in an import edge `source -> target`.
    pub fn has_call_edge(&self, source: &str, target: &str) -> bool {
        self.edges(source, target).any(Import::call_by_name)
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
