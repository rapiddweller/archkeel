// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The proof that a call imports one literal module (AD-472).
//!
//! The module must bind a loader name only by imports of the same function or its module.
//! The scan must see no replacement of the loader. A module that accesses its namespace
//! proves nothing. Only the call gets an edge; other references keep their gaps.

use std::collections::HashMap;

use archkeel_facts::identity::is_identifier;
use ruff_python_ast::{Expr, ExprCall, InterpolatedStringElement, Number};
use ruff_text_size::TextRange;

use super::binders::Binders;

/// A written target of a runtime load. A finite table can name targets without a fixed call.
#[derive(Clone)]
pub(super) struct Load {
    pub scope: String,
    pub range: TextRange,
    pub target: String,
    pub fixed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Loader {
    ImportModule,
    DunderImport,
}

impl Loader {
    pub(super) const ALL: [Self; 2] = [Self::ImportModule, Self::DunderImport];

    pub(super) fn module(self) -> &'static str {
        match self {
            Self::ImportModule => "importlib",
            Self::DunderImport => "builtins",
        }
    }

    pub(super) fn member(self) -> &'static str {
        match self {
            Self::ImportModule => "import_module",
            Self::DunderImport => "__import__",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Binding {
    Module(Loader),
    Member(Loader),
}

/// What one module proves about the names of the two import functions.
#[derive(Clone, Default)]
pub(super) struct Proof {
    bindings: HashMap<String, Binding>,
    dunder: bool,
}

impl Proof {
    pub(super) fn without_replacements(mut self, replaced: &[Loader]) -> Self {
        self.bindings.retain(|_, binding| match binding {
            Binding::Module(loader) | Binding::Member(loader) => !replaced.contains(loader),
        });
        self.dunder &= !replaced.contains(&Loader::DunderImport);
        self
    }

    fn loader(&self, function: &Expr) -> Option<Loader> {
        match function {
            Expr::Name(node) => match self.bindings.get(node.id.as_str()) {
                Some(Binding::Member(loader)) => Some(*loader),
                _ => (self.dunder && node.id.as_str() == Loader::DunderImport.member())
                    .then_some(Loader::DunderImport),
            },
            Expr::Attribute(node) => {
                let Expr::Name(base) = &*node.value else {
                    return None;
                };
                match self.bindings.get(base.id.as_str()) {
                    Some(Binding::Module(loader)) if node.attr.as_str() == loader.member() => {
                        Some(*loader)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The module that a call imports, when the proof covers its function and its argument.
    pub(super) fn target(&self, call: &ExprCall) -> Option<String> {
        let loader = self.loader(&call.func)?;
        let names: &[&str] = match loader {
            Loader::ImportModule => &["name", "package"],
            Loader::DunderImport => &["name", "globals", "locals", "fromlist", "level"],
        };
        let mut args = [None; 5];
        if call.arguments.args.len() > names.len() {
            return None;
        }
        for (index, arg) in call.arguments.args.iter().enumerate() {
            args[index] = Some(arg);
        }
        for keyword in &call.arguments.keywords {
            let name = keyword.arg.as_ref()?;
            let index = names.iter().position(|item| *item == name.as_str())?;
            if args[index].replace(&keyword.value).is_some() {
                return None;
            }
        }
        let name = args[0]?;
        if loader == Loader::ImportModule {
            return match args[1] {
                None => member(name),
                Some(package) => {
                    if !matches!(package, Expr::NoneLiteral(_)) {
                        text(package)?;
                    }
                    if text(name)?.starts_with('.') {
                        relative(name, package)
                    } else {
                        member(name)
                    }
                }
            };
        }
        for arg in &args[1..3] {
            if let Some(value) = arg {
                match value {
                    Expr::NoneLiteral(_) => {}
                    Expr::Dict(node) if node.items.is_empty() => {}
                    _ => return None,
                }
            }
        }
        if let Some(value) = args[3] {
            match value {
                Expr::NoneLiteral(_) => {}
                Expr::Tuple(node) if node.elts.is_empty() => {}
                Expr::List(node) if node.elts.is_empty() => {}
                _ => return None,
            }
        }
        if let Some(value) = args[4] {
            if !matches!(value, Expr::NumberLiteral(node) if matches!(&node.value, Number::Int(value) if value.to_string() == "0"))
            {
                return None;
            }
        }
        member(name)
    }
}

/// The written imports that bind a standard loader or its module.
#[derive(Default)]
pub(super) struct LoaderImports(HashMap<(String, Binding), usize>);

impl LoaderImports {
    pub(super) fn add(&mut self, local: &str, module: &str, member: Option<&str>, level: u32) {
        let Some(loader) = Loader::ALL
            .into_iter()
            .find(|loader| loader.module() == module)
        else {
            return;
        };
        let binding = match member {
            None => Binding::Module(loader),
            Some(member) if level == 0 && member == loader.member() => Binding::Member(loader),
            _ => return,
        };
        *self.0.entry((local.to_owned(), binding)).or_default() += 1;
    }

    pub(super) fn proof(self, binders: &Binders) -> Proof {
        if binders.accesses_namespace {
            return Proof::default();
        }
        Proof {
            bindings: self
                .0
                .into_iter()
                .filter_map(|((name, binding), count)| {
                    (binders.count(&name) == Some(count)).then_some((name, binding))
                })
                .collect(),
            dunder: binders.count(Loader::DunderImport.member()) == Some(0),
        }
    }
}

fn member(expr: &Expr) -> Option<String> {
    let text = text(expr)?;
    text.split('.').all(is_identifier).then(|| text.to_owned())
}

fn text(expr: &Expr) -> Option<&str> {
    Some(match expr {
        Expr::FString(node) if !node.value.is_implicit_concatenated() => {
            let mut elements = node.value.elements();
            let Some(InterpolatedStringElement::Literal(literal)) = elements.next() else {
                return None;
            };
            if elements.next().is_some() {
                return None;
            }
            &literal.value
        }
        _ => string(expr)?,
    })
}

pub(super) fn string(expr: &Expr) -> Option<&str> {
    let Expr::StringLiteral(literal) = expr else {
        return None;
    };
    (!literal.value.is_implicit_concatenated()).then(|| literal.value.to_str())
}

fn relative(name: &Expr, package: &Expr) -> Option<String> {
    let name = text(name)?;
    if !name.starts_with('.') {
        return None;
    }
    let target = resolve_relative(name, &member(package)?)?;
    target.split('.').all(is_identifier).then_some(target)
}

/// `importlib.util.resolve_name` for a relative name and a package.
pub(super) fn resolve_relative(name: &str, package: &str) -> Option<String> {
    let rest = name.trim_start_matches('.');
    let level = u32::try_from(name.len() - rest.len()).ok()?;
    if level == 0 {
        return None;
    }
    if package.is_empty() {
        return (level == 1).then(|| {
            if rest.is_empty() {
                String::new()
            } else {
                format!(".{rest}")
            }
        });
    }
    super::package_body::resolve(level, rest, package)
}

#[cfg(test)]
#[path = "literal_tests.rs"]
mod tests;
