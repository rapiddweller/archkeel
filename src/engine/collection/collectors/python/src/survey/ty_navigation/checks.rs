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
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct SelfParam<'a> {
    pub(super) class: SpanKey<'a>,
    /// False when the parameter holds the class itself, as in a `classmethod`.
    pub(super) is_object: bool,
    pub(super) is_plain: bool,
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
        self.with_bases(class_id).iter().all(|check| {
            !check.replaced.contains(method)
                && LOOKUP_HOOKS
                    .iter()
                    .all(|hook| check.members.unbound(hook) && !check.replaced.contains(*hook))
        })
    }

    /// True when `Box()` can give another type, because the class or a base writes `__new__`.
    pub(super) fn writes_new(&self, class_id: &str) -> bool {
        let family = self.with_bases(class_id);
        family.iter().any(|check| !check.members.unbound("__new__"))
    }

    fn with_bases(&self, class_id: &str) -> Vec<&ClassCheck<'a>> {
        let (mut seen, mut found) = (HashSet::new(), Vec::new());
        let mut pending = vec![class_id];
        while let Some(id) = pending.pop() {
            let Some(check) = self.by_id.get(id).filter(|_| seen.insert(id)) else {
                continue;
            };
            let bases = check.bases.iter();
            pending.extend(bases.filter_map(|base| self.id_by_qualname.get(base).copied()));
            found.push(check);
        }
        found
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
pub(super) fn self_param<'f, 'a>(
    class: SpanKey<'a>,
    func: &'f StmtFunctionDef,
) -> Option<(&'f Parameter, SelfParam<'a>)> {
    let parameters = &func.parameters;
    let mut positional = parameters.posonlyargs.iter().chain(&parameters.args);
    let param = &positional.next()?.parameter;
    let own = SelfParam {
        class,
        is_object: !receives_class(func),
        is_plain: is_plain(func, param),
    };
    (!has_decorator(func, "staticmethod")).then_some((param, own))
}

/// The names that the class can replace: each attribute that it writes and each literal string.
fn replaced_names(class: &StmtClassDef) -> HashSet<String> {
    let mut names = HashSet::new();
    any_over_body(&class.body, |expr| {
        match expr {
            Expr::Attribute(attr) if !attr.ctx.is_load() => names.insert(attr.attr.to_string()),
            Expr::StringLiteral(text) => names.insert(text.value.to_string()),
            _ => false,
        };
        false
    });
    names
}

/// True if only the class tells its type: no annotation, used only for attributes and `hasattr`.
fn is_plain(func: &StmtFunctionDef, param: &Parameter) -> bool {
    let is_param = |expr: &Expr| plain_name(expr) == Some(param.name.as_str());
    let (mut uses, mut plain) = (0, 0);
    any_over_body(&func.body, |expr| {
        uses += usize::from(is_param(expr));
        plain += usize::from(match expr {
            Expr::Attribute(attr) => is_param(&attr.value),
            Expr::Call(call) if plain_name(&call.func) == Some("hasattr") => {
                call.arguments.args.first().is_some_and(is_param)
            }
            _ => false,
        });
        false
    });
    param.annotation.is_none() && uses == plain
}

/// True when the method receives its class: a `classmethod`, or a hook that needs no decorator.
fn receives_class(func: &StmtFunctionDef) -> bool {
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
                    let own = enclosing_class.and_then(|class| self_param(class, func));
                    let own = own.map(|(param, own)| (span_key(&module.rel, &param.name), own));
                    self.self_params.extend(own);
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
