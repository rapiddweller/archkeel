// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Receiver class mutation and runtime-hook checks for `ty` navigation (`AD-4408`).

use std::cell::LazyCell;
use std::collections::{HashMap, HashSet};

use archkeel_facts::{Record, SymbolFact};
use ruff_python_ast::{Expr, Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::Ranged;

use crate::module::definition::Def;
use crate::module::Module;
use crate::survey::bound::Bound;
use crate::survey::class_writes::ClassWrites;

pub(super) type SpanKey<'a> = (&'a str, usize, usize);

const RECEIVER_HOOKS: [&str; 6] = [
    "__new__",
    "__getattribute__",
    "__getattr__",
    "__setattr__",
    "__class__",
    "__init_subclass__",
];

struct ClassCheck<'a> {
    writes: ClassWrites,
    members: Bound,
    bases: Vec<&'a str>,
}

pub(super) struct ClassChecks<'a> {
    by_id: HashMap<&'a str, ClassCheck<'a>>,
    pub(super) id_by_qualname: HashMap<&'a str, &'a str>,
    nodes: HashMap<SpanKey<'a>, &'a StmtClassDef>,
    self_params: HashMap<SpanKey<'a>, &'a str>,
}

impl<'a> ClassChecks<'a> {
    pub(super) fn build(
        symbols: &'a [Record<SymbolFact>],
        symbol_index: &HashMap<SpanKey<'a>, &'a Record<SymbolFact>>,
        nodes: HashMap<SpanKey<'a>, &'a StmtClassDef>,
        self_param_spans: HashMap<SpanKey<'a>, SpanKey<'a>>,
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
                        writes: ClassWrites::in_class(node),
                        members: Bound::of(&node.body),
                        bases,
                    },
                ))
            })
            .collect();
        let self_params = self_param_spans
            .into_iter()
            .filter_map(|(param_span, class_span)| {
                let class_id = symbol_index
                    .get(&class_span)
                    .map(|sym| sym.fact_id().as_str())?;
                Some((param_span, class_id))
            })
            .collect();
        Self {
            by_id,
            id_by_qualname,
            nodes,
            self_params,
        }
    }

    pub(super) fn self_param_class(&self, rel: &str, start: usize, end: usize) -> Option<&'a str> {
        self.self_params.get(&(rel, start, end)).copied()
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
            if check.writes.can_write(method)
                || RECEIVER_HOOKS
                    .iter()
                    .any(|hook| !check.members.unbound(hook) || check.writes.can_write(hook))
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

fn is_staticmethod(func: &StmtFunctionDef) -> bool {
    func.decorator_list.iter().any(|d| match &d.expression {
        Expr::Name(n) => n.id.as_str() == "staticmethod",
        Expr::Attribute(a) => a.attr.as_str() == "staticmethod",
        _ => false,
    })
}

pub(super) struct Decls<'a> {
    pub(super) name_spans: HashMap<String, (usize, usize)>,
    pub(super) decl_spans: HashSet<SpanKey<'a>>,
    /// The name offset of the only decorator of a function that one statement binds.
    pub(super) sole_decorators: HashMap<SpanKey<'a>, u32>,
    pub(super) class_nodes: HashMap<SpanKey<'a>, &'a StmtClassDef>,
    pub(super) self_params: HashMap<SpanKey<'a>, SpanKey<'a>>,
}

impl<'a> Decls<'a> {
    pub(super) fn collect(modules: &'a [Module]) -> Self {
        let mut decls = Self {
            name_spans: HashMap::new(),
            decl_spans: HashSet::new(),
            sole_decorators: HashMap::new(),
            class_nodes: HashMap::new(),
            self_params: HashMap::new(),
        };
        for module in modules {
            decls.walk(module, &module.tree.body, None);
        }
        decls
    }

    fn walk(&mut self, module: &'a Module, body: &'a [Stmt], enclosing_class: Option<SpanKey<'a>>) {
        let bound = LazyCell::new(|| Bound::of(body));
        for stmt in body {
            match stmt {
                Stmt::FunctionDef(func) => {
                    let ev = module.evidence_id(&Def::Function(func).range(module.text()));
                    let span = (func.name.start().to_usize(), func.name.end().to_usize());
                    self.name_spans.insert(ev, span);
                    let key = (module.rel.as_str(), span.0, span.1);
                    self.decl_spans.insert(key);
                    let decorator = sole_decorator(func)
                        .filter(|_| bound.sole(func.name.as_str(), stmt.start()));
                    if let Some(offset) = decorator {
                        self.sole_decorators.insert(key, offset);
                    }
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

fn sole_decorator(func: &StmtFunctionDef) -> Option<u32> {
    let [decorator] = func.decorator_list.as_slice() else {
        return None;
    };
    let name = match &decorator.expression {
        Expr::Name(name) => name.start(),
        Expr::Attribute(attr) => attr.attr.start(),
        _ => return None,
    };
    u32::try_from(name.to_usize()).ok()
}

fn record_self_param<'a>(
    rel: &'a str,
    func: &'a StmtFunctionDef,
    enclosing_class: Option<SpanKey<'a>>,
    self_param_spans: &mut HashMap<SpanKey<'a>, SpanKey<'a>>,
) {
    let Some(class_span) = enclosing_class.filter(|_| !is_staticmethod(func)) else {
        return;
    };
    let first_param = func
        .parameters
        .posonlyargs
        .first()
        .map(|p| &p.parameter)
        .or_else(|| func.parameters.args.first().map(|p| &p.parameter));
    if let Some(param) = first_param {
        self_param_spans.insert(
            (
                rel,
                param.name.start().to_usize(),
                param.name.end().to_usize(),
            ),
            class_span,
        );
    }
}
