// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The proof that a call imports one literal module (AD-472).
//!
//! The written binding identifies a loader unless a scanned root can shadow its module.

use archkeel_facts::identity::is_identifier;
use ruff_python_ast::{Expr, ExprCall, InterpolatedStringElement, Number};
use ruff_text_size::TextRange;

use super::module_scopes::{self, Scope};

/// A written target of a runtime load. A finite table can name targets without a fixed call.
#[derive(Clone)]
pub(super) struct Load {
    pub scope: String,
    pub range: TextRange,
    pub target: String,
    pub fixed: bool,
    /// The module object that the call returns: a use of the result can write that module.
    pub returned: Option<String>,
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

/// What one module proves about the names of the two import functions.
#[derive(Clone, Default)]
pub(super) struct Proof {
    pub shadowed_typing: bool,
    pub enabled: bool,
    pub shadowed_importlib: bool,
    pub shadowed_builtins: bool,
}

impl Proof {
    fn loader(&self, function: &Expr, scopes: &[Scope]) -> Option<Loader> {
        if !self.enabled {
            return None;
        }
        match function {
            Expr::Name(node) => Loader::ALL.into_iter().find(|loader| {
                let origin = format!("{}.{}", loader.module(), loader.member());
                module_scopes::imports(scopes, node.id.as_str(), &origin)
                    || (*loader == Loader::DunderImport
                        && node.id.as_str() == loader.member()
                        && module_scopes::unbound(scopes, node.id.as_str()))
            }),
            Expr::Attribute(node) => {
                let Expr::Name(base) = &*node.value else {
                    return None;
                };
                Loader::ALL.into_iter().find(|loader| {
                    node.attr.as_str() == loader.member()
                        && module_scopes::imports(scopes, base.id.as_str(), loader.module())
                })
            }
            _ => None,
        }
    }

    pub(super) fn ambiguous(&self, call: &ExprCall, scopes: &[Scope]) -> bool {
        self.loader(&call.func, scopes)
            .is_some_and(|loader| self.shadowed(loader))
    }

    fn shadowed(&self, loader: Loader) -> bool {
        match loader {
            Loader::ImportModule => self.shadowed_importlib,
            Loader::DunderImport => self.shadowed_builtins,
        }
    }

    /// The module that a call imports, when the proof covers its function and its argument.
    pub(super) fn target(&self, call: &ExprCall, scopes: &[Scope]) -> Option<(Loader, String)> {
        let loader = self.loader(&call.func, scopes)?;
        if self.shadowed(loader) {
            return None;
        }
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
        let target = match loader {
            Loader::ImportModule if text(name)?.starts_with('.') => relative(name, args[1]?),
            Loader::ImportModule => member(name),
            Loader::DunderImport => dunder_target(&args),
        };
        Some((loader, target?))
    }
}

fn dunder_target(args: &[Option<&Expr>; 5]) -> Option<String> {
    for value in args[1..3].iter().flatten() {
        match value {
            Expr::NoneLiteral(_) => {}
            Expr::Dict(node) if node.items.is_empty() => {}
            _ => return None,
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
    member(args[0]?)
}

/// The absolute dotted module name that a text written in the source states.
pub(super) fn member(expr: &Expr) -> Option<String> {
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
#[path = "../../tests/unit/survey/literal_tests.rs"]
mod tests;
