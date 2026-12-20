// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The facts and coverage of the UML comparison (AD-494).

use archkeel_contract::Entity;
use archkeel_facts::door::UnresolvedCause;

use crate::graph::Graph;
use crate::imports::Import;
use crate::model::Model;
use crate::reason::AbsentSymbol;
use crate::symbols::{Entity as SymbolEntity, Symbols};

/// The facts that the comparison reads: the modules, the imports and the symbol table.
pub struct UmlFacts<'m> {
    model: &'m Model,
    language: &'static str,
    /// The profile keeps a type namespace apart from a value namespace (AD-512).
    namespaces: bool,
}

impl<'m> UmlFacts<'m> {
    /// Bind the evidence to the observed model.
    pub fn of(model: &'m Model) -> Self {
        let observed = model.graph().observed();
        Self {
            model,
            language: observed.analysis.language.as_str(),
            namespaces: observed.analysis.namespaces,
        }
    }

    /// The unresolved written imports in this model's source domain.
    pub fn unresolved_imports(&self) -> impl Iterator<Item = (UnresolvedCause, &'m Import)> + '_ {
        self.graph()
            .written_doors()
            .into_iter()
            .flat_map(crate::graph::DoorInventory::unresolved)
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

    /// The resolved local imports between these modules.
    pub fn local_imports<'a>(
        &'a self,
        source: &'a str,
        target: &'a str,
    ) -> impl Iterator<Item = &'a Import> {
        let imports = self.model.graph().imports().iter();
        imports.filter(move |import| {
            import.resolved == crate::imports::Resolved::Local
                && import.source_module == source
                && import.target_module == target
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/uml_facts_tests.rs"]
mod tests;
