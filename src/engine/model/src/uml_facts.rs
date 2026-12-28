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
}

impl<'m> UmlFacts<'m> {
    /// Bind the evidence to the observed model.
    pub fn of(model: &'m Model) -> Self {
        Self { model }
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
        self.graph()
            .symbols()
            .map_err(|missing| missing.to_string())
    }

    /// The observed definitions and references that a declared symbol can name.
    pub fn matching(&self, wanted: &Entity) -> Result<Vec<&'m SymbolEntity>, String> {
        let table = self.symbols()?;
        Ok(crate::uml_symbols::matches(
            table,
            self.graph().observed().analysis(),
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
        Err(self.graph().observed().analysis().site_gap())
    }

    /// Modules in the domain of the requested entity.
    pub fn modules(&self, item: &Entity) -> Vec<&'m crate::modules::Module> {
        if !item.in_domain(self.graph().observed().analysis()) {
            return Vec::new();
        }
        Graph::module_rows(self.model.graph())
            .map(|(_, module)| module)
            .filter(|module| module.name() == item.qualified_name())
            .collect()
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
