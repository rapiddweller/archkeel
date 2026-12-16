// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Static import and instance navigation. Never supplies a runtime witness.

use std::collections::{HashMap, HashSet};

use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::nested::NavigationBinding;
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::{Expr, ExprAttribute, ExprCall, Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::Ranged;

use super::super::binders::Binders;
use super::super::bound::Bound;
use super::super::class_writes::ClassWrites;
use crate::module::Module;
use ruff_python_ast::Identifier;

pub(super) type Declarations<'m> = HashMap<(&'m str, &'m str), (&'m Module, &'m Identifier)>;

struct Class<'m> {
    node: &'m StmtClassDef,
    members: Bound,
    writes: ClassWrites,
}

pub(super) struct Index<'m> {
    binders: HashMap<&'m str, &'m Binders>,
    stars: HashMap<&'m str, Vec<(&'m str, &'m FactId)>>,
    classes: HashMap<String, Class<'m>>,
}

impl<'m> Index<'m> {
    pub(super) fn collect(
        modules: &'m [Module],
        binders: &'m [Binders],
        imports: &'m [Record<ImportFact>],
        local: &HashMap<&FactId, &ModuleName>,
        ambiguous: &HashSet<String>,
    ) -> Self {
        let mut index = Self {
            binders: modules
                .iter()
                .map(|m| m.name.as_str())
                .zip(binders)
                .collect(),
            stars: HashMap::new(),
            classes: HashMap::new(),
        };
        for item in imports {
            let ImportFact::Import(data) = item.payload() else {
                continue;
            };
            if data.symbol.as_deref() == Some("*")
                && data.module_level_import
                && !data.under_type_checking
                && local.get(item.fact_id()) == Some(&&data.target_module)
                && !ambiguous.contains(item.fact_id().as_str())
            {
                index
                    .stars
                    .entry(data.source_module.as_str())
                    .or_default()
                    .push((data.target_module.as_str(), item.fact_id()));
            }
        }
        for module in modules {
            index
                .classes
                .extend(module.tree.body.iter().filter_map(|stmt| {
                    let node = stmt.as_class_def_stmt()?;
                    Some((
                        format!("{}.{}", module.name, node.name),
                        Class {
                            node,
                            members: Bound::of(&node.body),
                            writes: ClassWrites::in_class(node),
                        },
                    ))
                }));
        }
        index
    }

    pub(super) fn route<'a>(
        &'a self,
        provider: &'a str,
        symbol: &str,
        import_id: FactId,
    ) -> Option<(&'a str, NavigationBinding)> {
        let scope = self.binders.get(provider)?;
        if scope.stars.is_empty() {
            return Some((provider, NavigationBinding::Import { import_id }));
        }
        let stars = self.stars.get(provider)?;
        if stars.len() != scope.stars.len() || scope.count_beside_stars(symbol) != Some(0) {
            return None;
        }
        // One unknown star can publish the same name as a known star.
        let mut found = None;
        for &(module, export) in stars {
            let exports = self.binders.get(module)?;
            if !exports.all_literal {
                return None;
            }
            if !exports.all_exports.contains(symbol) {
                continue;
            }
            if found.is_some() {
                return None;
            }
            found = Some((
                module,
                NavigationBinding::StarExport {
                    import_id: import_id.clone(),
                    export_id: export.clone(),
                },
            ));
        }
        found
    }

    pub(super) fn has_class(&self, target: &str) -> bool {
        self.classes.contains_key(target)
    }

    pub(super) fn method<'a>(
        &'a self,
        class: &str,
        name: &str,
        definitions: &Declarations<'m>,
    ) -> Option<(&'m Module, String, &'m StmtFunctionDef)> {
        let (module, short) = class.rsplit_once('.')?;
        let (provider, _) = definitions.get(&(module, short))?;
        let info = self.classes.get(class)?;
        if !info.permits(name) {
            return None;
        }
        let base = match info.node.bases() {
            [] => None,
            [Expr::Name(base)] => {
                definitions.get(&(module, base.id.as_str()))?;
                let parent = format!("{module}.{}", base.id);
                let base = self.classes.get(&parent)?;
                if !base.node.bases().is_empty() || !base.permits(name) {
                    return None;
                }
                Some((parent, base))
            }
            _ => return None,
        };
        let (owner, declaring) = if info.members.unbound(name) {
            base?
        } else {
            (class.to_owned(), info)
        };
        Some((provider, owner, declaring.method(name)?))
    }
}

impl<'m> Class<'m> {
    fn permits(&self, name: &str) -> bool {
        self.node.decorator_list.is_empty()
            && self.node.keywords().is_empty()
            && !self.writes.can_write(name)
            && [
                "__new__",
                "__getattribute__",
                "__setattr__",
                "__class__",
                "__init_subclass__",
            ]
            .iter()
            .all(|key| self.members.unbound(key) && !self.writes.can_write(key))
    }

    fn method(&self, name: &str) -> Option<&'m StmtFunctionDef> {
        self.node.body.iter().find_map(|s| match s {
            Stmt::FunctionDef(f)
                if f.name.as_str() == name
                    && f.decorator_list.is_empty()
                    && self.members.sole(name, f.start()) =>
            {
                Some(f)
            }
            _ => None,
        })
    }
}

pub(super) struct Instance<'a> {
    pub(super) ctor: &'a ExprCall,
    pub(super) call: &'a ExprCall,
    pub(super) attr: &'a ExprAttribute,
}

pub(super) fn instance<'a>(
    pair: &'a [Stmt],
    bound: &Bound,
    params: &HashSet<String>,
) -> Option<Instance<'a>> {
    let [Stmt::Assign(assign), stmt] = pair else {
        return None;
    };
    let [Expr::Name(name)] = &assign.targets[..] else {
        return None;
    };
    let ctor = assign.value.as_call_expr()?;
    let value = match stmt {
        Stmt::Assign(s) if matches!(&s.targets[..], [Expr::Name(_)]) => &*s.value,
        Stmt::Return(s) => s.value.as_deref()?,
        Stmt::Expr(s) => &*s.value,
        _ => return None,
    };
    let call = value.as_call_expr()?;
    let Expr::Attribute(attr) = &*call.func else {
        return None;
    };
    (matches!(&*attr.value, Expr::Name(n) if n.id == name.id)
        && bound.sole(name.id.as_str(), name.start())
        && !params.contains(name.id.as_str()))
    .then_some(Instance { ctor, call, attr })
}
