// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Receiver class mutation and runtime-hook checks for `ty` navigation (`AD-4408`).

use std::collections::{HashMap, HashSet};

use archkeel_facts::{Record, SymbolFact};
use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::{Expr, Parameter, Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::Ranged;

use crate::module::definition::Def;
use crate::module::{plain_name, Module};
use crate::survey::bound::Bound;

pub(super) type SpanKey<'a> = (&'a str, usize, usize);

pub(super) fn span_key<'a>(rel: &'a str, node: &impl Ranged) -> SpanKey<'a> {
    (rel, node.start().to_usize(), node.end().to_usize())
}

/// A class that binds one of these names replaces the lookup of each written member.
const LOOKUP_HOOKS: [&str; 2] = ["__getattribute__", "__class__"];

/// The first parameter of a method, and the class that owns the method.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct SelfParam<'a> {
    pub(super) class: SpanKey<'a>,
    /// False when the parameter holds the class itself, as in a `classmethod`.
    pub(super) is_object: bool,
}

struct ClassCheck<'a> {
    replaced: HashSet<String>,
    members: Bound,
    bases: Vec<&'a str>,
}

pub(super) struct ClassChecks<'a> {
    by_id: HashMap<&'a str, ClassCheck<'a>>,
    pub(super) id_by_qualname: HashMap<&'a str, &'a str>,
    nodes: HashMap<SpanKey<'a>, &'a StmtClassDef>,
    pub(super) self_params: HashMap<SpanKey<'a>, SelfParam<'a>>,
}

impl<'a> ClassChecks<'a> {
    pub(super) fn build(
        symbols: &'a [Record<SymbolFact>],
        symbol_index: &HashMap<SpanKey<'a>, &'a Record<SymbolFact>>,
        nodes: HashMap<SpanKey<'a>, &'a StmtClassDef>,
        self_params: HashMap<SpanKey<'a>, SelfParam<'a>>,
    ) -> Self {
        let id_by_qualname = symbols
            .iter()
            .filter_map(|row| match row.payload() {
                SymbolFact::Class(data) => {
                    Some((data.qualified_name.as_str(), row.fact_id().as_str()))
                }
                _ => None,
            })
            .collect();
        let by_id = nodes
            .iter()
            .filter_map(|(span, &node)| {
                let &row = symbol_index.get(span)?;
                let SymbolFact::Class(data) = row.payload() else {
                    return None;
                };
                let bases = data
                    .base_declarations
                    .iter()
                    .filter(|b| b.targets.len() == 1)
                    .map(|b| b.targets[0].as_str())
                    .collect();
                Some((
                    row.fact_id().as_str(),
                    ClassCheck {
                        replaced: replaced_names(node),
                        members: Bound::of(&node.body),
                        bases,
                    },
                ))
            })
            .collect();
        Self {
            by_id,
            id_by_qualname,
            nodes,
            self_params,
        }
    }

    pub(super) fn permits(&self, class_id: &str, method: &str) -> bool {
        let mut seen = HashSet::new();
        let mut pending = vec![class_id];
        while let Some(id) = pending.pop() {
            if !seen.insert(id) {
                continue;
            }
            let Some(check) = self.by_id.get(id) else {
                continue;
            };
            if check.replaced.contains(method)
                || LOOKUP_HOOKS
                    .iter()
                    .any(|hook| !check.members.unbound(hook) || check.replaced.contains(*hook))
            {
                return false;
            }
            pending.extend(
                check
                    .bases
                    .iter()
                    .filter_map(|b| self.id_by_qualname.get(b).copied()),
            );
        }
        true
    }

    /// True when a class of the scan owns the declaration.
    pub(super) fn owns(&self, qualname: &str) -> bool {
        qualname
            .rsplit_once('.')
            .is_some_and(|(owner, _)| self.id_by_qualname.contains_key(owner))
    }

    pub(super) fn enclosing_class_id(
        &self,
        symbol_index: &HashMap<SpanKey<'a>, &'a Record<SymbolFact>>,
        rel: &str,
        pos: usize,
    ) -> Option<&'a str> {
        let key = self
            .nodes
            .iter()
            .filter(|((r, _, _), c)| {
                *r == rel && c.start().to_usize() <= pos && pos <= c.end().to_usize()
            })
            .max_by_key(|((_, s, _), _)| s)
            .map(|(k, _)| *k)?;
        symbol_index.get(&key).map(|sym| sym.fact_id().as_str())
    }
}

/// The parameter that receives the object or the class. A static method has none.
pub(super) fn own_param(func: &StmtFunctionDef) -> Option<&Parameter> {
    let parameters = &func.parameters;
    let mut positional = parameters.posonlyargs.iter().chain(&parameters.args);
    let first = positional.next()?;
    (!has_decorator(func, "staticmethod")).then_some(&first.parameter)
}

/// The names that the methods write on their own object or class: `self.run = other`.
fn replaced_names(class: &StmtClassDef) -> HashSet<String> {
    let mut names = HashSet::new();
    for func in class.body.iter().filter_map(Stmt::as_function_def_stmt) {
        let receiver = own_param(func).map(|param| param.name.as_str());
        let own = [receiver, Some(class.name.as_str())];
        any_over_body(&func.body, |expr| {
            names.extend(replaced_name(expr, own));
            false
        });
    }
    names
}

fn replaced_name(expr: &Expr, own: [Option<&str>; 2]) -> Option<String> {
    let (object, name) = match expr {
        Expr::Attribute(attr) if attr.ctx.is_store() => (&*attr.value, attr.attr.to_string()),
        Expr::Call(call) if plain_name(&call.func) == Some("setattr") => {
            let [object, Expr::StringLiteral(name), ..] = &*call.arguments.args else {
                return None;
            };
            (object, name.value.to_string())
        }
        _ => return None,
    };
    let object = plain_name(object)?;
    own.contains(&Some(object)).then_some(name)
}

/// True when the method receives its class: a `classmethod`, or a hook that needs no decorator.
pub(super) fn receives_class(func: &StmtFunctionDef) -> bool {
    has_decorator(func, "classmethod")
        || matches!(
            func.name.as_str(),
            "__new__" | "__init_subclass__" | "__class_getitem__"
        )
}

fn has_decorator(func: &StmtFunctionDef, name: &str) -> bool {
    func.decorator_list.iter().any(|d| match &d.expression {
        Expr::Name(n) => n.id.as_str() == name,
        Expr::Attribute(a) => a.attr.as_str() == name,
        _ => false,
    })
}

pub(super) struct Decls<'a> {
    pub(super) name_spans: HashMap<String, (usize, usize)>,
    pub(super) decl_spans: HashSet<SpanKey<'a>>,
    pub(super) class_nodes: HashMap<SpanKey<'a>, &'a StmtClassDef>,
    pub(super) self_params: HashMap<SpanKey<'a>, SelfParam<'a>>,
}

impl<'a> Decls<'a> {
    pub(super) fn collect(modules: &'a [Module]) -> Self {
        let mut decls = Self {
            name_spans: HashMap::new(),
            decl_spans: HashSet::new(),
            class_nodes: HashMap::new(),
            self_params: HashMap::new(),
        };
        for module in modules {
            decls.walk(module, &module.tree.body, None);
        }
        decls
    }

    fn walk(&mut self, module: &'a Module, body: &'a [Stmt], enclosing_class: Option<SpanKey<'a>>) {
        for stmt in body {
            match stmt {
                Stmt::FunctionDef(func) => {
                    let ev = module.evidence_id(&Def::Function(func).range(module.text()));
                    let span = (func.name.start().to_usize(), func.name.end().to_usize());
                    self.name_spans.insert(ev, span);
                    self.decl_spans
                        .insert((module.rel.as_str(), span.0, span.1));
                    record_self_param(
                        module.rel.as_str(),
                        func,
                        enclosing_class,
                        &mut self.self_params,
                    );
                }
                Stmt::ClassDef(class) => {
                    let ev = module.evidence_id(&Def::Class(class).range(module.text()));
                    let span = (class.name.start().to_usize(), class.name.end().to_usize());
                    self.name_spans.insert(ev, span);
                    let class_key = (module.rel.as_str(), span.0, span.1);
                    self.decl_spans.insert(class_key);
                    self.class_nodes.insert(class_key, class);
                    self.walk(module, &class.body, Some(class_key));
                }
                _ => {}
            }
        }
    }
}

fn record_self_param<'a>(
    rel: &'a str,
    func: &'a StmtFunctionDef,
    enclosing_class: Option<SpanKey<'a>>,
    self_param_spans: &mut HashMap<SpanKey<'a>, SelfParam<'a>>,
) {
    if let Some((class, param)) = enclosing_class.zip(own_param(func)) {
        let is_object = !receives_class(func);
        self_param_spans.insert(span_key(rel, &param.name), SelfParam { class, is_object });
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/survey/receiver_check_tests.rs"]
mod tests;
