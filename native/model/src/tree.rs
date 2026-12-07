// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The models of an inside-contract tree (AD-385).
//!
//! The reference engine evaluates each inside contract with the facts of the one scan, clipped
//! to its mount (`check/evaluation/evaluate.py` `_inside_rule_results`). For each mount, in the
//! order of the walk:
//!
//! 1. the owner is the root, or the mount whose parent key is the owner key of this mount;
//! 2. the parent is the component of that id in the clipped contract of the owner
//!    (`_inside_parent_component`);
//! 3. the source domain is each module of the domain of the owner that the parent owns
//!    (`_inside_source_domain`), and the claims of the inside contract are clipped to the parent
//!    (`archkeel_contract::policy::clip_inside`).
//!
//! Each contract of the tree has a model with its own serial and source domain.
//! The models share the observed graph. Eval decides which coverage holds the tree.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use archkeel_contract::policy::{clip_inside, ContractTree, InsideMount};
use archkeel_contract::{Component, Contract, Package};
use archkeel_facts::envelope::{Facts, Target};

use crate::causes::Cause;
use crate::domain::Domain;
use crate::graph::Graph;
use crate::ids::ModuleId;
use crate::imports::{Import, Resolved};
use crate::model::Model;
use crate::ownership::in_scope;
use crate::reason::Reason;

/// The models of one run: the model of the root contract, and the model of each inside contract
/// in the order of the walk of the tree. Only this module makes one.
#[derive(Debug)]
pub struct ModelTree {
    root: Model,
    mounts: Vec<Model>,
    missing_parent: Option<String>,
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

/// One mount after its clip: the clipped contract, whether the clip cut a claim, and its domain.
struct Clip {
    contract: Contract,
    outside: bool,
    domain: Domain,
}

impl ModelTree {
    /// The models of a contract without mounts: the root model alone.
    pub fn of(
        contract: &Contract,
        graph: Graph,
        static_serving: Option<&str>,
    ) -> Result<ModelTree, Box<(Graph, Reason)>> {
        Model::of(contract, graph, static_serving).map(|root| ModelTree {
            root,
            mounts: Vec::new(),
            missing_parent: None,
        })
    }

    /// The models of a marker-6 directory contract (`ContractTree::flat_contract`): the root model alone,
    /// with the directory ownership of slice S5a.
    pub fn of_directories(
        contract: &Contract,
        graph: Graph,
        static_serving: Option<&str>,
    ) -> Result<ModelTree, Box<(Graph, Reason)>> {
        Model::of_directories(contract, graph, static_serving).map(|root| ModelTree {
            root,
            mounts: Vec::new(),
            missing_parent: None,
        })
    }

    /// Build a model for each contract in the tree. If the root graph applies Reach, the mounts
    /// must receive an observed graph from the same reply without that projection.
    pub fn tree(
        tree: &ContractTree,
        graph: Graph,
        mounted_graph: Option<Graph>,
        static_serving: impl for<'a> Fn(&'a Contract) -> Option<&'a str>,
    ) -> Result<ModelTree, Box<(Graph, Reason)>> {
        let root = tree.root();
        let observed = mounted_graph.as_ref().unwrap_or(&graph);
        if !tree.mounts().is_empty() && !observed.trojan_horses().applied().is_empty() {
            return Err(Box::new((
                graph,
                Cause::Receipt("a mounted rule has no isolated reach evidence").into(),
            )));
        }
        let (clips, missing) = clips(root, tree.mounts(), observed);
        let mut tables = Vec::with_capacity(clips.len() + 1);
        for contract in std::iter::once(root).chain(clips.iter().map(|clip| &clip.contract)) {
            match Model::components_of(contract) {
                Ok(table) => tables.push(table),
                Err(reason) => return Err(Box::new((graph, reason))),
            }
        }
        let mut tables = tables.into_iter();
        let Some(root_table) = tables.next() else {
            return Err(Box::new((graph, Reason::TooManyRows("components"))));
        };
        let graph = Arc::new(graph);
        let observed = mounted_graph.map_or_else(|| Arc::clone(&graph), Arc::new);
        let mounts = clips
            .into_iter()
            .zip(tables)
            .zip(tree.mounts())
            .map(|((clip, table), mount)| {
                let shared = Arc::clone(&observed);
                Model::made(
                    clip.contract,
                    table,
                    shared,
                    clip.outside.then(|| mount.parent_id().clone()),
                    Some(clip.domain),
                    static_serving(mount.contract()),
                )
            })
            .collect();
        let root = Model::made(
            root.clone(),
            root_table,
            graph,
            None,
            None,
            static_serving(root),
        );
        Ok(ModelTree {
            root,
            mounts,
            missing_parent: missing,
        })
    }

    /// The model of the root contract.
    pub fn root(&self) -> &Model {
        &self.root
    }

    /// The graph from which the tree reads shared coverage.
    pub fn observed_graph(&self) -> &Graph {
        self.mounts.first().unwrap_or(&self.root).graph()
    }

    /// True when the root contract spells its trojan horse key or field with the deprecated word
    /// `door` (AD-1054).
    pub fn deprecated_spelling(&self) -> bool {
        let root: &Model = &self.root;
        let found = root.contract().declarations();
        found
            .as_ref()
            .is_some_and(|declarations| *declarations.deprecated_spelling())
    }

    /// The exclusions of the shared observation of every model of the tree.
    pub fn excluded_sources(&self) -> Vec<String> {
        let root: &Model = &self.root;
        root.excluded_sources()
            .iter()
            .map(|file| file.path.clone())
            .collect()
    }

    /// The model of each inside contract, in the order of the walk.
    pub fn mounts(&self) -> &[Model] {
        &self.mounts
    }

    /// The first mount whose parent is absent from the clipped owner.
    pub fn missing_parent(&self) -> Option<&str> {
        self.missing_parent.as_deref()
    }

    /// The model of each contract of the tree: the root first.
    pub fn models(&self) -> impl Iterator<Item = &Model> {
        std::iter::once(&self.root).chain(&self.mounts)
    }

    /// Group observed local imports by the owners of their source and resolved target.
    pub fn observed_component_relationships<'a>(
        &'a self,
        facts: &Facts,
    ) -> Vec<ComponentRelationship<'a>> {
        let mut modules: Vec<_> = self.root.graph().module_rows().collect();
        modules.sort_by(|(_, a), (_, b)| (a.file(), a.name()).cmp(&(b.file(), b.name())));
        let mut owners = BTreeMap::new();
        for (id, module) in modules {
            let model = self
                .mounts
                .iter()
                .rev()
                .find(|model| model.holds(id))
                .unwrap_or(&self.root);
            if let Some(component) = model
                .owner(id)
                .and_then(|owner| model.component_by_id(owner))
            {
                owners.insert(module.name(), component.id().as_text());
            }
        }
        let targets: HashMap<_, _> = facts
            .imports
            .iter()
            .map(|target| (target.import_id().as_str(), target))
            .collect();
        let written = facts.analysis_capabilities().written_sites_required;
        let mut pairs: BTreeMap<(&str, &str), Vec<&Import>> = BTreeMap::new();
        for import in self
            .root
            .graph()
            .imports()
            .iter()
            .filter(|import| !import.declared())
        {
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

    /// The parent component of each component in an inside contract.
    pub fn component_parents(&self) -> BTreeMap<&str, &str> {
        let mut keys = BTreeMap::new();
        let mut parents = BTreeMap::new();
        for model in self.models() {
            let mount = model.contract().mount();
            let parent = mount.as_ref().and_then(|key| keys.get(key)).copied();
            for component in model.component_rows() {
                let id = component.id().as_text();
                let name = component.label().as_text();
                let key = mount
                    .as_ref()
                    .map_or_else(|| name.to_owned(), |key| format!("{key}:{name}"));
                keys.insert(key, id);
                parents.extend(parent.map(|parent| (id, parent)));
            }
        }
        parents
    }

    /// Count observed imports for each component pair and its distinct ancestor pairs.
    pub fn observed_component_relationship_counts<'a>(
        &'a self,
        relationships: &[ComponentRelationship<'a>],
    ) -> BTreeMap<(&'a str, &'a str), usize> {
        let parents = self.component_parents();
        let chain =
            |start: &'a str| std::iter::successors(Some(start), |id| parents.get(id).copied());
        let mut counts = BTreeMap::new();
        for relationship in relationships {
            let count = relationship.count();
            let pairs = chain(relationship.source)
                .flat_map(|source| chain(relationship.target).map(move |target| (source, target)))
                .filter(|(source, target)| source != target);
            for pair in pairs {
                *counts.entry(pair).or_default() += count;
            }
        }
        counts
    }
}

/// The clip of each mount in the order of the walk, and the parent key of the first mount whose
/// parent is not in the clipped contract of its owner.
fn clips(root: &Contract, mounts: &[InsideMount], graph: &Graph) -> (Vec<Clip>, Option<String>) {
    let modules = graph.modules();
    let every: Vec<ModuleId> = modules.iter().map(|(id, _)| id).collect();
    let mut by_parent: HashMap<&str, usize> = HashMap::new();
    let mut clips: Vec<Clip> = Vec::with_capacity(mounts.len());
    let mut missing = None;
    for mount in mounts {
        let owner = mount.owner_id().as_str();
        // `available_by_owner`: every module for the root, else the domain of the owner mount.
        let (owner_contract, available) = if owner.is_empty() {
            (Some(root), every.as_slice())
        } else {
            match by_parent.get(owner).and_then(|index| clips.get(*index)) {
                Some(clip) => (Some(&clip.contract), clip.domain.held()),
                None => (None, &[][..]),
            }
        };
        let parent_id = mount.parent().id();
        let found = owner_contract
            .and_then(|contract| contract.components().iter().find(|c| c.id() == parent_id));
        if found.is_none() {
            missing.get_or_insert_with(|| mount.parent_id().clone());
        }
        // `_inside_parent_component`: a nested parent outside its owner keeps no package.
        let parent: &Component = found.unwrap_or(mount.parent());
        let packages: &[Package] = match found {
            None if !owner.is_empty() => &[],
            _ => parent.packages(),
        };
        let exact = parent.exact_modules();
        let owns = |name: &str| {
            exact.iter().any(|item| item.as_text() == name)
                || packages.iter().any(|item| in_scope(name, item.as_text()))
        };
        let rows = available
            .iter()
            .filter_map(|id| modules.get(*id).map(|row| (*id, row.name())));
        let (held, names): (Vec<ModuleId>, HashSet<String>) = rows
            .filter(|(_, name)| owns(name))
            .map(|(id, name)| (id, name.to_owned()))
            .unzip();
        let clipped = clip_inside(packages, exact, mount.contract());
        let roots = packages.iter().map(|p| p.as_text().to_owned()).collect();
        let exact_roots = exact.iter().map(|m| m.as_text().to_owned()).collect();
        let domain = Domain::new(held, names, (roots, exact_roots));
        by_parent.insert(mount.parent_id().as_str(), clips.len());
        clips.push(Clip {
            contract: clipped.contract().clone(),
            outside: !clipped.outside().is_empty(),
            domain,
        });
    }
    (clips, missing)
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tests;
