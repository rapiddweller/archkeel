// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Can the evidence show the target that a rule names (#3088)?
//!
//! "No import matches" proves absence only when each import that can reach the target would name
//! it. This module compares one import with one target. The rule decides which imports it judges:
//! a proven use is a violation, a possible use holds the PASS, and another name proves nothing.

use archkeel_contract::{ForbiddenDependency, TargetKind};
use archkeel_model::{Cause, Import, Model, ObservedName, Reason, Resolved};

use crate::selection::{dependency_sides, Selection};

/// How an import relates to the target of a rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Relation {
    /// The import names the target or a part of it.
    Inside,
    /// The import does not name the target, but the source can use the target through it.
    Possible(Open),
    /// The import names something else.
    Apart,
}

/// Why the evidence leaves a use open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Open {
    /// The import ends above the target.
    EndsAbove,
    /// The import names another part, and it also gives the source a module above the target.
    BindsAbove,
    /// The import writes the name of a built-in module and resolves to something else.
    TakenName,
    /// The evidence does not state the written names of the built-in module of the import.
    NamesAbsent,
}

impl Open {
    pub(crate) fn reason(self) -> Reason {
        Cause::Receipt(match self {
            Self::EndsAbove => {
                "an import ends at a module or package above the target; the evidence does not \
                 show which part of it the source uses"
            }
            Self::BindsAbove => {
                "an import also binds a module above its own target; the evidence does not show \
                 which other part of that module the source uses"
            }
            Self::TakenName => {
                "an import writes the name of a built-in module and resolves to a package or a \
                 project file; the evidence does not show which one the runtime loads"
            }
            Self::NamesAbsent => {
                "the evidence does not state the written names of the built-in module that an \
                 import can load, so another written form of the target can be in use"
            }
        })
        .into()
    }
}

/// The target of a rule.
#[derive(Clone, Copy)]
pub(crate) struct Target<'a> {
    names: Selection<'a>,
    /// False for a module of the project: the scan lists it, so the target module of an import is
    /// its whole name.
    outside: bool,
}

impl<'a> Target<'a> {
    /// The target of a `forbidden_dependency` rule.
    pub(crate) fn forbidden(model: &Model, rule: &'a ForbiddenDependency) -> Self {
        let [_, names] = dependency_sides(rule);
        let listed = || {
            let planned = crate::subjects::planned(model.contract().components());
            let modules = model.graph().module_rows().map(|(_, module)| module.name());
            modules.chain(planned).any(|module| names.matches(module))
        };
        Self {
            names,
            outside: *rule.target_kind() == TargetKind::ImportNamespace || !listed(),
        }
    }

    /// The library of an `external_dependency_scope` rule as `import` can name it: a typed package
    /// has exactly its name (`lodash.debounce` is no part of `lodash`), a module has parts.
    pub(crate) fn library(name: &'a str, import: &Import) -> Self {
        Self {
            names: match import.resolved() {
                Resolved::External(_) => Selection::Exact(name),
                Resolved::Local | Resolved::Builtin => Selection::Prefix(name),
            },
            outside: true,
        }
    }

    pub(crate) fn names(self) -> Selection<'a> {
        self.names
    }

    pub(crate) fn relation(self, import: &Import) -> Relation {
        if self.names.matches(import.target_module()) {
            return Relation::Inside;
        }
        if !self.outside {
            return Relation::Apart;
        }
        let Some(names) = import.builtin_names() else {
            return Relation::Possible(Open::NamesAbsent);
        };
        let forms = || names.iter().map(String::as_str);
        match import.observed_name() {
            Some(ObservedName::Package(name)) if self.names.matches(name) => Relation::Inside,
            Some(ObservedName::Package(name)) if self.below(name) => {
                Relation::Possible(Open::EndsAbove)
            }
            Some(ObservedName::Package(_))
                if import.bound_module().is_some_and(|n| self.reached(n)) =>
            {
                Relation::Possible(Open::BindsAbove)
            }
            Some(ObservedName::Builtin) if forms().any(|name| self.holds(name)) => Relation::Inside,
            Some(ObservedName::Builtin)
                if self.below(import.target_module()) || forms().any(|name| self.below(name)) =>
            {
                Relation::Possible(Open::EndsAbove)
            }
            Some(ObservedName::Builtin) => Relation::Apart,
            _ if forms().any(|name| self.holds(name) || self.below(name)) => {
                Relation::Possible(Open::TakenName)
            }
            _ => Relation::Apart,
        }
    }

    /// True when the import names the target only together with its imported name
    /// (`from os import path` for `os.path`). Then the evidence states no name that the source uses in it.
    pub(crate) fn through_symbol(self, import: &Import) -> bool {
        !self.names.matches(import.target_module())
            && matches!(import.observed_name(), Some(ObservedName::Package(name)) if self.names.matches(name))
    }

    /// True when the target holds the built-in module `name`. `fs/promises` is a part of `fs`.
    fn holds(self, name: &str) -> bool {
        self.names.matches(name)
            || matches!(self.names, Selection::Prefix(target) if is_below(name, target))
    }

    /// True when a source that has the module `name` can use the target.
    fn reached(self, name: &str) -> bool {
        self.names.matches(name) || self.below(name)
    }

    /// True when the target is a part of `name`.
    fn below(self, name: &str) -> bool {
        let (Selection::Exact(target) | Selection::Prefix(target)) = self.names;
        is_below(target, name)
    }
}

/// True when `name` is a path below `above`, in either written form (`os.path`, `fs/promises`).
fn is_below(name: &str, above: &str) -> bool {
    name.strip_prefix(above)
        .is_some_and(|rest| rest.starts_with(['.', '/']))
}
