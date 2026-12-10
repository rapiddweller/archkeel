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
            language: observed.analysis.language,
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
mod tests {
    use super::*;
    use crate::edges::tests::golden;
    use crate::{Need, Needs, Producer, Settings, TrojanHorses};
    use archkeel_facts::envelope::Profile;

    fn uml_facts_for(profile: Profile) -> (Result<bool, String>, Result<(), String>) {
        let mut reply = golden().expect("fixture reply");
        reply.facts.profile = profile;
        reply.facts.adapter.name = profile.as_str().to_owned();
        let ingested = archkeel_store::ingest_typed(reply).expect("fixture ingests");
        let settings = Settings::new("shop".to_owned(), profile.as_str().to_owned(), vec![])
            .with_roots(vec!["src".to_owned()])
            .with_producer(Producer::Trusted);
        let graph = Graph::derive_for(
            &ingested,
            settings,
            &Needs::from_reasons([Need::UmlTarget]),
            TrojanHorses::default(),
        )
        .expect("graph derives");
        let contract =
            archkeel_contract::testing::tree(&[("", archkeel_contract::testing::node("shop"))])
                .expect("contract")
                .comparison()
                .clone();
        let model = Model::of_directories(&contract, graph, None).expect("model");
        let facts = UmlFacts::of(&model);
        (facts.symbols().map(|_| true), facts.sites())
    }

    #[test]
    fn import_only_profiles_surface_named_symbol_gaps_instead_of_empty_tables() {
        for (profile, lang) in [(Profile::TypeScript, "typescript"), (Profile::Dart, "dart")] {
            let (symbols, sites) = uml_facts_for(profile);
            assert_eq!(
                symbols,
                Err(format!("the {lang} collector states no symbol facts"))
            );
            assert_eq!(
                sites,
                Err(format!("the {lang} collector states no symbol sites"))
            );
        }
        // Rust states structural symbol facts without symbol site edges.
        let (rust_symbols, rust_sites) = uml_facts_for(Profile::Rust);
        assert_eq!(rust_symbols, Ok(true));
        assert_eq!(
            rust_sites,
            Err("the rust collector states no symbol sites".to_owned())
        );
        // Positive control: Python still derives a symbol table and symbol sites.
        let (symbols, sites) = uml_facts_for(Profile::Python);
        assert_eq!(symbols, Ok(true));
        assert_eq!(sites, Ok(()));
    }
}
