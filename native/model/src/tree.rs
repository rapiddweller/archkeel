// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The model of a marker-6 contract tree: the model of its one flat contract (AD-3405).

use std::collections::{BTreeMap, HashMap};

use archkeel_contract::Contract;
use archkeel_facts::envelope::{Facts, Target};

use crate::graph::Graph;
use crate::imports::{Import, Resolved};
use crate::model::Model;
use crate::reason::Reason;

/// The models of one run: the model of the contract.
#[derive(Debug)]
pub struct ModelTree {
    root: Model,
}

/// Observed local imports between two owned components, before publication limits.
pub struct ComponentRelationship<'a> {
    /// The source component ID.
    pub source: &'a str,
    /// The target component ID.
    pub target: &'a str,
    /// The original imports, including all configuration evidence.
    pub imports: Vec<&'a Import>,
}

impl ComponentRelationship<'_> {
    /// The number of distinct import or written-site IDs.
    pub fn count(&self) -> usize {
        self.imports
            .iter()
            .map(|import| import.id())
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    }
}

impl ModelTree {
    /// The models of a contract without mounts: the root model alone.
    pub fn of(
        contract: &Contract,
        graph: Graph,
        static_serving: Option<&str>,
    ) -> Result<ModelTree, Box<(Graph, Reason)>> {
        Model::of(contract, graph, static_serving).map(|root| ModelTree { root })
    }

    /// The models of a marker-6 directory contract (`ContractTree::flat_contract`): the root model alone,
    /// with the directory ownership of slice S5a.
    pub fn of_directories(
        contract: &Contract,
        graph: Graph,
        static_serving: Option<&str>,
    ) -> Result<ModelTree, Box<(Graph, Reason)>> {
        Model::of_directories(contract, graph, static_serving).map(|root| ModelTree { root })
    }

    /// The model of the root contract.
    pub fn root(&self) -> &Model {
        &self.root
    }

    /// The graph from which the tree reads shared coverage.
    pub fn observed_graph(&self) -> &Graph {
        self.root.graph()
    }

    /// The exclusions of the shared observation of every model of the tree.
    pub fn excluded_sources(&self) -> Vec<String> {
        let root: &Model = &self.root;
        root.excluded_sources()
            .iter()
            .map(|file| file.path.clone())
            .collect()
    }

    /// The model of each contract of the tree: the one model.
    pub fn models(&self) -> impl Iterator<Item = &Model> {
        std::iter::once(&self.root)
    }

    /// Group observed local imports by the owners of their source and resolved target.
    pub fn observed_component_relationships<'a>(
        &'a self,
        facts: &[&Facts],
    ) -> Vec<ComponentRelationship<'a>> {
        let mut modules: Vec<_> = self.root.graph().module_rows().collect();
        modules.sort_by(|(_, a), (_, b)| (a.file(), a.name()).cmp(&(b.file(), b.name())));
        let mut owners = BTreeMap::new();
        for (id, module) in modules {
            let model = &self.root;
            if let Some(component) = model
                .owner(id)
                .and_then(|owner| model.component_by_id(owner))
            {
                owners.insert(module.name(), component.id().as_text());
            }
        }
        // The facts of every part: an import is judged by the facts of its own profile (AD-3432).
        let targets: HashMap<_, _> = facts
            .iter()
            .flat_map(|facts| facts.imports.iter())
            .map(|target| (target.import_id().as_str(), target))
            .collect();
        let graph = self.root.graph();
        let mut pairs: BTreeMap<(&str, &str), Vec<&Import>> = BTreeMap::new();
        for import in self
            .root
            .graph()
            .imports()
            .iter()
            .filter(|import| !import.declared())
        {
            let written = graph
                .analysis_of(import.source_module())
                .is_some_and(|analysis| analysis.written_sites_required);
            let target = if written {
                match import.resolved() {
                    Resolved::Local => import.target_module(),
                    Resolved::External(_) | Resolved::Builtin => continue,
                }
            } else {
                match targets.get(import.id()) {
                    Some(Target::Local { module, .. }) => module.as_str(),
                    _ => continue,
                }
            };
            if let (Some(&source), Some(&target)) =
                (owners.get(import.source_module()), owners.get(target))
            {
                pairs.entry((source, target)).or_default().push(import);
            }
        }
        pairs
            .into_iter()
            .map(|((source, target), imports)| ComponentRelationship {
                source,
                target,
                imports,
            })
            .collect()
    }

    /// Count observed imports for each component pair.
    pub fn observed_component_relationship_counts<'a>(
        &'a self,
        relationships: &[ComponentRelationship<'a>],
    ) -> BTreeMap<(&'a str, &'a str), usize> {
        let mut counts = BTreeMap::new();
        for relationship in relationships {
            if relationship.source != relationship.target {
                *counts
                    .entry((relationship.source, relationship.target))
                    .or_default() += relationship.count();
            }
        }
        counts
    }
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tests;
