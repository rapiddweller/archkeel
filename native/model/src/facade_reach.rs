// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Public type uses proved by facade signatures or the compiler (AD-580, AD-2150).
//!
//! A `public` entry of the contract covers a function, a class or a module. The written type of
//! each parameter and return of a covered function, and of each public method of a covered class,
//! reaches every consumer of that facade whether or not an import names it. The reading uses the
//! signature shapes of AD-550 and the binding that the collector proved for each name: a name
//! with no proven binding names nothing. Each type is recorded as the name that the signature
//! writes and as the definition that the one plain import route reaches.

use std::collections::HashSet;

use archkeel_facts::type_shape::{Binding, TypeShape};

use crate::boundary_facts::{BoundaryFacts, Callable, Entry, Origin};
use crate::boundary_positions::method_name;
use crate::boundary_surface::{entries, names};
use crate::model::Model;
use crate::ownership::owner_of;

/// The dotted names of the types reached by declared signatures or proved receiver uses.
/// `None` means the run has neither signature shapes nor a receiver proof.
pub fn facade_types(model: &Model) -> Option<HashSet<String>> {
    let receiver_names = receiver_publications(model);
    let Some(facts) = model.graph().boundary() else {
        return (!receiver_names.is_empty()).then_some(receiver_names);
    };
    let mut found = Types {
        facts,
        names: receiver_names,
        seen: HashSet::new(),
    };
    for entry in entries(model, None) {
        let Ok(covered) = names(model, &entry) else {
            continue;
        };
        for name in covered {
            if let Origin::Defined(qualified, item) = facts.origin(&entry.module, &name) {
                found.entry(qualified, item);
            }
        }
    }
    Some(found.names)
}

fn receiver_publications(model: &Model) -> HashSet<String> {
    let graph = model.graph();
    let publications = graph.receiver_publications();
    if publications.is_empty() {
        return HashSet::new();
    }
    let owns = |module| owner_of(model.components(), module).is_some();
    let direct: HashSet<_> = graph
        .imports()
        .iter()
        .filter(|i| i.written_name() && i.other_crate() && i.route_complete())
        .map(|i| {
            let root = i
                .reexport_chain()
                .first()
                .and_then(|hop| hop.rsplit_once('.'))
                .map_or_else(|| i.target_module(), |(module, _)| module);
            (i.source_module(), root)
        })
        .collect();
    graph
        .imports()
        .iter()
        .filter_map(|import| {
            let name = publications.get(import.id())?;
            let (root, _) = name.rsplit_once('.')?;
            let source = import.source_module();
            (model.selects(source)
                && model.selects(root)
                && owns(source)
                && owns(root)
                && direct.contains(&(source, root)))
            .then(|| name.to_owned())
        })
        .collect()
}

struct Types<'a> {
    facts: &'a BoundaryFacts,
    names: HashSet<String>,
    seen: HashSet<String>,
}

impl Types<'_> {
    fn entry(&mut self, qualified: &str, entry: &Entry) {
        if !self.seen.insert(qualified.to_owned()) {
            return;
        }
        match entry {
            Entry::Callable(callable) => self.callable(callable),
            Entry::Class(class) => {
                let facts = self.facts;
                let callables =
                    class
                        .methods
                        .iter()
                        .filter_map(|method| match facts.entry(method) {
                            Some(Entry::Callable(callable)) if method_name(&callable.name) => {
                                Some(callable)
                            }
                            _ => None,
                        });
                callables.for_each(|callable| self.callable(callable));
            }
            Entry::Value => {}
        }
    }

    fn callable(&mut self, callable: &Callable) {
        for shape in callable.slots.iter().filter_map(|slot| slot.shape.as_ref()) {
            self.shape(shape);
        }
        if let Some(returns) = &callable.returns {
            self.shape(returns);
        }
    }

    fn shape(&mut self, shape: &TypeShape) {
        match shape {
            TypeShape::Named { binding, .. } => self.binding(binding),
            TypeShape::Collection { args, .. } => args.iter().for_each(|arg| self.shape(arg)),
            TypeShape::Union { arms, .. } => arms.iter().for_each(|arm| self.shape(arm)),
            TypeShape::Annotated { inner, .. } => self.shape(inner),
            TypeShape::Applied { head, args, .. } => {
                self.shape(head);
                args.iter().for_each(|arg| self.shape(arg));
            }
            _ => {}
        }
    }

    fn binding(&mut self, binding: &Binding) {
        let (Binding::Defined { target } | Binding::Imported { target }) = binding else {
            return;
        };
        self.names.insert(target.clone());
        if let Origin::Defined(qualified, _) = self.facts.origin_of(target) {
            self.names.insert(qualified.to_owned());
        }
    }
}
