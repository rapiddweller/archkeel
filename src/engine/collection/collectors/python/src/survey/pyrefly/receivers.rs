// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Members whose receiver can have another type than the one that Pyrefly names.
//!
//! The SCIP index names one class for a member, also when the receiver has a union type, gets a
//! second value or has a type that is not resolved. A named member counts only when the receiver
//! has one written type, or when no other class of the project declares a member with that name.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::Expr;
use ruff_text_size::Ranged;

use super::origins::{follow_aliases, Origin, Origins, Places, Source, Value, Writes};
use super::scip::{Anchor, Document, Symbol};
use crate::module::Module;
use crate::survey::declared::found::place;

const SUPER: &str = "builtins.super";
/// A longer chain of variables is not followed.
const CHAIN: usize = 8;

type Documents<'a, 'i> = [(&'a Module, Document<'i>)];

/// A read of a value that can have another class than the one that Pyrefly names.
struct SharedRead<'a, 'i> {
    at: Anchor<'a>,
    target: Symbol<'i>,
    name: &'a str,
    sources: Vec<Source<'i>>,
}

/// What can stand behind a read without a certain receiver.
pub(super) enum OpenMember {
    /// A written type of the value is not resolved.
    Unresolved,
    /// The project members that the written classes give, beside the one that Pyrefly names.
    Members(Vec<String>),
}

/// The names of the member reads and calls without a certain receiver.
pub(super) fn open_members<'a, 'i>(
    documents: &Documents<'a, 'i>,
    aliases: &HashSet<&str>,
    external: &HashSet<Symbol<'i>>,
) -> HashMap<Anchor<'a>, OpenMember> {
    let mut origins = Origins::default();
    for (module, doc) in documents {
        let places = Places::of(module, doc);
        let mut writes = Writes {
            places: &places,
            origins: &mut origins,
            class: None,
            function: None,
            subject: None,
        };
        writes.visit_body(&module.tree.body);
    }
    follow_aliases(&mut origins, aliases);
    let mut members = Members {
        origins: &origins,
        external,
        open: Vec::new(),
        shared: Vec::new(),
    };
    for (module, doc) in documents {
        let places = Places::of(module, doc);
        let mut reads = Reads {
            rel: &module.rel,
            places: &places,
            members: &mut members,
        };
        reads.visit_body(&module.tree.body);
    }
    let names: HashSet<_> = members.shared.iter().map(|read| read.name).collect();
    let declared = declared_members(documents, external, &names);
    let ambiguous = members.shared.iter().filter_map(|read| {
        let same_name = declared.get(read.name)?;
        let several = same_name.iter().any(|member| *member != read.target);
        several.then(|| (read.at, members.possible(read)))
    });
    let unresolved = members.open.iter().map(|at| (*at, OpenMember::Unresolved));
    ambiguous.chain(unresolved).collect()
}

/// The members of the project classes that have one of `names`.
fn declared_members<'i>(
    documents: &Documents<'_, 'i>,
    external: &HashSet<Symbol<'i>>,
    names: &HashSet<&str>,
) -> HashMap<String, HashSet<Symbol<'i>>> {
    let symbols: HashSet<_> = documents
        .iter()
        .flat_map(|(_, doc)| doc.occurrences())
        .map(|occurrence| occurrence.symbol)
        .filter(|symbol| symbol.owner().is_some() && !external.contains(symbol))
        .collect();
    let mut declared: HashMap<_, HashSet<_>> = HashMap::new();
    for symbol in symbols {
        let name = symbol
            .member_name()
            .filter(|name| names.contains(name.as_str()));
        if let Some(name) = name {
            declared.entry(name).or_default().insert(symbol);
        }
    }
    declared
}

enum Receiver {
    /// One written type.
    Certain,
    /// Another class can stand behind the value.
    Shared,
    /// A type of a union is not resolved.
    Open,
}

struct Members<'p, 'i, 'a> {
    origins: &'p Origins<'i>,
    external: &'p HashSet<Symbol<'i>>,
    open: Vec<Anchor<'a>>,
    shared: Vec<SharedRead<'a, 'i>>,
}

/// The classes that the source writes for one value.
#[derive(Default)]
struct Written<'i> {
    classes: HashSet<Symbol<'i>>,
    seen: HashSet<Symbol<'i>>,
    unresolved: bool,
}

impl<'i> Members<'_, 'i, '_> {
    /// The members that the written classes of a value give. One class adds nothing: Pyrefly names
    /// its member, also when a base class declares it.
    fn possible(&self, read: &SharedRead<'_, 'i>) -> OpenMember {
        let mut written = Written::default();
        for source in &read.sources {
            self.follow(source, &mut written);
        }
        if written.unresolved {
            return OpenMember::Unresolved;
        }
        if written.classes.len() < 2 {
            return OpenMember::Members(Vec::new());
        }
        let classes = written.classes.iter();
        let project = classes.filter(|class| !self.external.contains(class));
        let names = project
            .filter_map(|class| Some(format!("{}.{}", class.qualified_name()?, read.name)))
            .collect();
        OpenMember::Members(names)
    }

    /// Collect the classes that `source` can have. Each name counts when the form of the value is
    /// not followed, or when an argument can give the type.
    fn follow(&self, source: &Source<'i>, written: &mut Written<'i>) {
        for (symbol, several) in source.steps.iter().flatten() {
            if self.follow_symbol(*symbol, written) {
                return;
            }
            if *several {
                break;
            }
        }
        // The elements of a display give the type of `for s in [a, b]`. It has no steps.
        let followed = source.steps.as_ref().filter(|steps| !steps.is_empty());
        if followed.is_some_and(|steps| steps.iter().all(|(_, several)| !several)) {
            return;
        }
        for symbol in &source.names {
            self.follow_symbol(*symbol, written);
        }
    }

    /// False when the project does not write the type of the symbol.
    fn follow_symbol(&self, symbol: Symbol<'i>, written: &mut Written<'i>) -> bool {
        if symbol.is_class() {
            written.classes.insert(symbol);
            return true;
        }
        let Some(origin) = self.origins.get(&symbol) else {
            return false;
        };
        if written.seen.insert(symbol) {
            self.follow_origin(origin, written);
        }
        true
    }

    fn follow_origin(&self, origin: &Origin<'i>, written: &mut Written<'i>) {
        if let Some(declared) = &origin.declared {
            written.unresolved |= declared.unresolved;
            let classes = declared.classes.iter().filter(|class| class.is_class());
            written.classes.extend(classes);
        }
        for source in &origin.sources {
            self.follow(source, written);
        }
    }

    fn receiver(&self, value: Option<&Value<'i>>, target: Symbol<'i>, depth: usize) -> Receiver {
        // A name of a module has no receiver type.
        let Some(owner) = target.owner() else {
            return Receiver::Certain;
        };
        let Some(Value(steps)) = value.filter(|_| depth < CHAIN) else {
            return Receiver::Shared;
        };
        let outside = self.external.contains(&target);
        for (symbol, several) in steps {
            if symbol.is_class() {
                return certain(outside || !self.external.contains(symbol));
            }
            if let Some(origin) = self.origins.get(symbol) {
                return self.origin(origin, (target, owner), depth);
            }
            // The type of an external call can come from an argument, as in `max(a, b)`.
            if *several && !outside {
                return Receiver::Shared;
            }
        }
        let last = steps.last().and_then(|(symbol, _)| symbol.qualified_name());
        certain(outside || last.as_deref() == Some(SUPER))
    }

    fn origin(
        &self,
        origin: &Origin<'i>,
        (target, owner): (Symbol<'i>, &str),
        depth: usize,
    ) -> Receiver {
        match &origin.declared {
            Some(written) if written.unresolved => Receiver::Open,
            Some(written) if origin.writes == 1 && !written.several => certain(
                self.external.contains(&target)
                    || written.classes.iter().any(|class| class.is(owner)),
            ),
            None if origin.writes == 1 => self.receiver(origin.value.as_ref(), target, depth + 1),
            _ => Receiver::Shared,
        }
    }
}

fn certain(one_type: bool) -> Receiver {
    if one_type {
        Receiver::Certain
    } else {
        Receiver::Shared
    }
}

struct Reads<'p, 'q, 'i, 'a> {
    rel: &'a str,
    places: &'p Places<'i>,
    members: &'p mut Members<'q, 'i, 'a>,
}

impl<'a> Visitor<'a> for Reads<'_, '_, '_, 'a> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        visitor::walk_expr(self, expr);
        let Expr::Attribute(node) = expr else { return };
        let Some(target) = self.places.at(node.attr.range()) else {
            return;
        };
        let value = self.places.value(&node.value);
        let read = place(self.rel, node.attr.range());
        match self.members.receiver(value.as_ref(), target, 0) {
            Receiver::Certain => {}
            Receiver::Shared => self.members.shared.push(SharedRead {
                at: read,
                target,
                name: node.attr.as_str(),
                sources: self.places.sources(&node.value),
            }),
            Receiver::Open => self.members.open.push(read),
        }
    }
}
