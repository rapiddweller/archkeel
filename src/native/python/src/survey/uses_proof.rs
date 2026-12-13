// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! When `self.a = v` is own state (AD-2260 rules 6 and 10): a name-based presence proof.
//!
//! A method is a plain function: `C.m(other)` runs it with `other` as `self`. A write on the
//! receiver is own state only when the scan proves that nothing can call a method of the class
//! without an instance. The premise is the scanned scope (the part roots). The proof reads names,
//! no flow and no alias. A class is NOT proven when:
//! - its own module reads its name other than as the callee of `C(...)` or in an annotation (a
//!   base of another class is such a read: any subclass), or lists it in `__all__`;
//! - another module names it outside the checked uses of AD-3611 and AD-3947;
//! - a star import takes its module;
//! - its module, or a module that imports its module, reads `getattr`, `vars`, `setattr`,
//!   `delattr`, `type(x)`, `__class__` or `__dict__`.
//!
//! Missing observation is no proof: the write stays a window.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprCall, Stmt};

use crate::module::Module;

use super::super::binders::Binders;
#[path = "uses_proof_forms.rs"]
mod forms;
pub(super) use forms::fixed_base;
use forms::{plain_class, simple_base};
/// The module and the symbol that an import names.
pub(in crate::survey) type Origin<'m> = (&'m str, Option<&'m str>);

/// The classes of the scan whose own state is not proven, by module and class name.
#[derive(Default)]
pub(crate) struct Unproven {
    classes: HashMap<(String, String), &'static str>,
    modules: HashMap<String, &'static str>,
}

impl Unproven {
    /// Why the own state of the class is not proven, or `None` when it is.
    pub(super) fn cause(&self, module: &str, class: &str) -> Option<&'static str> {
        let own = self.classes.get(&(module.into(), class.into()));
        own.or_else(|| self.modules.get(module)).copied()
    }
}

/// What one module reads: every name, the names that stand in a non-neutral place, the classes it
/// defines, the names that `__all__` lists, and whether it reflects.
#[derive(Default)]
struct Reads {
    names: HashSet<String>,
    exposed: HashSet<String>,
    qualified: HashSet<String>,
    local_classes: HashSet<String>,
    classes: Vec<String>,
    listed: Vec<String>,
    dynamic: bool,
    annotation: bool,
    indirect: bool,
    imported: HashSet<String>,
    callees: HashSet<String>,
    other_uses: HashSet<String>,
    plain_classes: HashMap<String, HashSet<String>>,
    instances: HashMap<String, String>,
    methods: Vec<(String, String)>,
    stores: HashSet<String>,
    builtins: HashSet<String>,
}

impl Reads {
    fn of(module: &Module, binders: &Binders) -> Self {
        let mut reads = Self::default();
        reads.visit_body(&module.tree.body);
        if reads.dynamic
            || binders.accesses_namespace
            || reads.names.contains("exec")
            || reads.names.contains("eval")
        {
            reads.indirect = true;
            return reads;
        }
        reads.indirect |= super::super::hazards_names::BUILTIN_TROJAN_HORSES
            .iter()
            .any(|name| reads.qualified.contains(*name));
        let unique = binders.unique();
        reads.indirect |= reads
            .builtins
            .iter()
            .any(|name| !binders.builtin_visible(name))
            || reads.instances.keys().any(|name| {
                binders.count(name) != Some(1)
                    || reads.other_uses.contains(name)
                    || reads.listed.contains(name)
            });
        reads.indirect |= reads.imported.iter().any(|name| {
            !unique.contains(name)
                || reads.other_uses.contains(name)
                || reads.listed.contains(name)
                || binders.all_unread
        });
        for stmt in &module.tree.body {
            let Stmt::ClassDef(class) = stmt else {
                continue;
            };
            let name = class.name.as_str();
            if binders.count(name) != Some(1)
                || !class.decorator_list.is_empty()
                || !simple_base(class)
            {
                continue;
            }
            reads.local_classes.insert(name.to_owned());
            if binders.all_unread {
                continue;
            }
            if let Some(methods) = plain_class(&class.body) {
                reads.plain_classes.insert(name.to_owned(), methods);
            }
        }
        // An arbitrary call can expose the caller frame. Only constructors in the
        // closed set may run while proving an outside reference harmless.
        reads.indirect |= reads
            .callees
            .iter()
            .any(|name| !reads.local_classes.contains(name) && !reads.imported.contains(name));
        reads
    }

    fn checked_source<'a>(
        &self,
        caller: &str,
        imports: &HashMap<(&str, &str), Vec<Origin<'a>>>,
        producers: &HashMap<&str, &Reads>,
    ) -> Option<&'a str> {
        if self.indirect {
            return None;
        }
        let mut owner = None;
        for class in &self.imported {
            let [(target, Some(symbol))] = imports.get(&(caller, class.as_str()))?.as_slice()
            else {
                return None;
            };
            if *symbol != class || owner.is_some_and(|previous| previous != *target) {
                return None;
            }
            owner = Some(*target);
        }
        let source = owner?;
        let own = producers.get(source)?;
        let plain = self
            .imported
            .iter()
            .all(|name| own.plain_classes.contains_key(name));
        let bound = self.methods.iter().all(|(target, method)| {
            !own.stores.contains(method)
                && !self.stores.contains(method)
                && own
                    .plain_classes
                    .get(target)
                    .is_some_and(|methods| methods.contains(method))
        });
        (plain && bound).then_some(source)
    }

    fn may_name_foreign_class(&self, name: &str) -> bool {
        self.qualified.contains(name)
            || (self.names.contains(name) && !self.local_classes.contains(name))
    }

    fn checked_test(&mut self, expr: &Expr) -> bool {
        matches!(expr, Expr::Call(call) if self.type_check(call))
    }

    fn type_check(&mut self, call: &ExprCall) -> bool {
        let Some((func, value, class)) = forms::type_check(call, &self.imported) else {
            return false;
        };
        if !self.imported.contains(class) {
            self.builtins.insert(class.to_owned());
        }
        self.builtins.insert(func.to_owned());
        self.name(func, true);
        self.name(class, true);
        match value {
            Expr::Name(n) if func == "issubclass" && self.imported.contains(n.id.as_str()) => {
                self.name(n.id.as_str(), true);
            }
            _ if self.instance(value).is_some() => {}
            _ => self.visit_expr(value),
        }
        true
    }

    fn instance(&mut self, value: &Expr) -> Option<String> {
        if let Expr::Name(name) = value {
            return self.instances.get(name.id.as_str()).cloned();
        }
        let call = value.as_call_expr()?;
        let class = call.func.as_name_expr()?.id.as_str();
        self.callee(class, true);
        self.visit_arguments(&call.arguments);
        Some(class.to_owned())
    }

    fn checked_statement(&mut self, stmt: &Stmt) -> bool {
        let Some((target, call)) = forms::direct_call(stmt) else {
            return false;
        };
        if self.type_check(call) {
            if let Some(target) = target {
                self.name(target.id.as_str(), false);
            }
        } else if let Expr::Name(class) = &*call.func {
            if let Some(target) = target {
                self.names.insert(target.id.to_string());
                self.exposed.insert(target.id.to_string());
                self.instances
                    .insert(target.id.to_string(), class.id.to_string());
            }
            self.callee(class.id.as_str(), true);
            self.visit_arguments(&call.arguments);
        } else if let Expr::Attribute(attr) = &*call.func {
            if target.is_some() || attr.attr.as_str().starts_with("__") {
                return false;
            }
            let Some(class) = self.instance(&attr.value) else {
                return false;
            };
            self.qualified.insert(attr.attr.to_string());
            self.methods.push((class, attr.attr.to_string()));
            self.visit_arguments(&call.arguments);
        } else {
            return false;
        }
        if let Stmt::AnnAssign(node) = stmt {
            self.visit_annotation(&node.annotation);
        }
        true
    }

    fn callee(&mut self, name: &str, checked: bool) {
        let reflects = ["getattr", "vars", "setattr", "delattr", "type"];
        self.dynamic |= reflects.contains(&name);
        self.callees.insert(name.to_owned());
        if !checked {
            self.other_uses.insert(name.to_owned());
        }
        self.name(name, true);
    }

    fn name(&mut self, text: &str, neutral: bool) {
        self.names.insert(text.to_owned());
        if !neutral {
            self.other_uses.insert(text.to_owned());
        }
        if !neutral && !self.annotation {
            self.exposed.insert(text.to_owned());
        }
    }
}

impl<'a> Visitor<'a> for Reads {
    fn visit_annotation(&mut self, expr: &'a Expr) {
        if let Expr::Name(name) = expr {
            self.name(name.id.as_str(), true);
            return;
        }
        self.annotation = true;
        self.visit_expr(expr);
        self.annotation = false;
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if !self.imported.is_empty() && self.checked_statement(stmt) {
            return;
        }
        match stmt {
            Stmt::Return(node)
                if node
                    .value
                    .as_deref()
                    .is_some_and(|expr| self.checked_test(expr)) =>
            {
                return
            }
            Stmt::Raise(node)
                if node.cause.is_none()
                    && matches!(node.exc.as_deref(), Some(Expr::Name(name)) if self.imported.contains(name.id.as_str())) =>
            {
                return
            }
            Stmt::If(node)
                if node.elif_else_clauses.is_empty() && self.checked_test(&node.test) =>
            {
                self.visit_body(&node.body);
                return;
            }
            Stmt::Assert(node) if node.msg.is_none() && self.checked_test(&node.test) => return,
            Stmt::ClassDef(node) => {
                self.indirect |= !node.decorator_list.is_empty() || !simple_base(node);
                if let [Expr::Name(base)] = node.bases() {
                    self.builtins.insert(base.id.to_string());
                }
                self.classes.push(node.name.to_string());
            }
            Stmt::FunctionDef(node) => self.indirect |= !node.decorator_list.is_empty(),
            // Only admit statements with no implicit dispatch. A context
            // manager or a pattern can inspect a frame without a written call.
            Stmt::Pass(_) | Stmt::Return(_) | Stmt::Expr(_) => {}
            Stmt::AnnAssign(node) if matches!(&*node.target, Expr::Name(_)) => {}
            Stmt::ImportFrom(node) => {
                for alias in &node.names {
                    self.other_uses
                        .extend(alias.asname.as_ref().map(|_| alias.name.to_string()));
                    self.imported.insert(alias.name.to_string());
                    self.qualified.insert(alias.name.to_string());
                    self.name(alias.asname.as_ref().map_or("", |name| name.as_str()), true);
                }
            }
            Stmt::Assign(node) if node.targets.iter().any(is_all) => {
                let items = match &*node.value {
                    Expr::List(list) => &list.elts,
                    Expr::Tuple(tuple) => &tuple.elts,
                    _ => &Vec::new(),
                };
                let text = |item: &Expr| item.as_string_literal_expr().map(|s| s.value.to_string());
                self.listed.extend(items.iter().filter_map(text));
            }
            Stmt::Assign(node)
                if matches!(
                    node.targets.as_slice(),
                    [Expr::Name(_) | Expr::Attribute(_)]
                ) => {}
            _ => self.indirect = true,
        }
        visitor::walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            // `C(...)` constructs: the callee is a neutral read; reflection is a dynamic read.
            Expr::Call(ExprCall {
                func, arguments, ..
            }) => {
                if let Expr::Name(name) = &**func {
                    self.callee(name.id.as_str(), false);
                } else {
                    self.indirect = true;
                    self.visit_expr(func);
                }
                self.visit_arguments(arguments);
            }
            Expr::Attribute(node) => {
                // A namespace or a method can be reached without spelling the class name.
                self.indirect |= node.ctx.is_load();
                if !node.ctx.is_load() {
                    self.stores.insert(node.attr.to_string());
                }
                self.dynamic |= ["__class__", "__dict__"].contains(&node.attr.as_str());
                self.qualified.insert(node.attr.to_string());
                self.name(node.attr.as_str(), false);
                self.visit_expr(&node.value);
            }
            Expr::Name(name) => self.name(name.id.as_str(), false),
            _ => {
                self.indirect |= !expr.is_literal_expr();
                visitor::walk_expr(self, expr);
            }
        }
    }
}

fn is_all(target: &Expr) -> bool {
    matches!(target, Expr::Name(name) if name.id.as_str() == "__all__")
}

/// A module object can expose any child imported on its package.
fn accessible(mut module: &str, routes: &HashSet<&str>) -> bool {
    while !routes.contains(module) {
        let Some((parent, _)) = module.rsplit_once('.') else {
            return false;
        };
        module = parent;
    }
    true
}

/// The classes of the scan that are not proven, from one pass over each module.
pub(super) fn unproven<'m>(
    modules: impl Iterator<Item = (&'m Module, &'m Binders)>,
    imports: &HashMap<(&str, &str), Vec<Origin<'_>>>,
    complete: bool,
    module_routes: &HashSet<&str>,
    stars: &HashSet<String>,
) -> Unproven {
    let reads: Vec<(&str, Reads)> = modules
        .map(|(module, binders)| (module.name.as_str(), Reads::of(module, binders)))
        .collect();
    let classes: HashSet<_> = reads.iter().flat_map(|(_, r)| &r.classes).collect();
    let mut references: HashMap<&str, Vec<(&str, &Reads)>> = HashMap::new();
    let mut reflective = HashSet::new();
    for &(module, ref uses) in &reads {
        if uses.dynamic {
            reflective.insert(module);
        }
        for name in uses.names.union(&uses.qualified) {
            if classes.contains(name) && uses.may_name_foreign_class(name) {
                references.entry(name).or_default().push((module, uses));
            }
        }
    }
    let mut found = Unproven::default();
    for module in stars {
        found
            .modules
            .insert(module.clone(), "a star import takes its module");
    }
    // The modules that import a module: a dynamic read there reaches its classes.
    let mut importers: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut symbols: HashMap<&str, HashSet<&str>> = HashMap::new();
    for ((importer, _), targets) in imports {
        for (target, symbol) in targets {
            importers.entry(target).or_default().push(importer);
            symbols
                .entry(target)
                .or_default()
                .extend(symbol.iter().copied());
        }
    }
    // Resolve each caller's checked imports once. A name from any other module
    // could run arbitrary code with access to this caller's globals.
    let producers: HashMap<_, _> = reads.iter().map(|(name, own)| (*name, own)).collect();
    let checked_owner: HashMap<_, _> = reads
        .iter()
        .filter_map(|(module, uses)| {
            Some((*module, uses.checked_source(module, imports, &producers)?))
        })
        .collect();
    for (name, own) in &reads {
        let dynamic = own.dynamic
            || (importers.get(name).into_iter().flatten())
                .any(|importer| reflective.contains(importer));
        if dynamic {
            let cause = "a module reads it by reflection (`getattr`, `vars`, `type`, `__class__`, `__dict__`)";
            found.modules.entry((*name).to_owned()).or_insert(cause);
        }
        // An exported function can expose its globals, even through a third module.
        let classes_only = own.imported.is_empty()
            && own.callees.is_subset(&own.local_classes)
            && symbols.get(name).is_some_and(|names| {
                names
                    .iter()
                    .all(|symbol| own.local_classes.contains(*symbol))
            });
        for class in &own.classes {
            let checked = |m: &str, r: &Reads| {
                complete
                    && classes_only
                    && !own.other_uses.contains(class)
                    && !own.indirect
                    && !accessible(name, module_routes)
                    && !accessible(m, module_routes)
                    && !importers.contains_key(m)
                    && !stars.contains(m)
                    && r.imported.contains(class)
                    && checked_owner.get(m) == Some(name)
            };
            let named_elsewhere = references
                .get(class.as_str())
                .into_iter()
                .flatten()
                .any(|(m, r)| m != name && !checked(m, r));
            let cause = if named_elsewhere {
                "the class is named in another module"
            } else if own.exposed.contains(class) {
                "the class is read other than as a construction or an annotation"
            } else if own.listed.contains(class) {
                "the class is listed in `__all__`"
            } else {
                continue;
            };
            found
                .classes
                .insert(((*name).to_owned(), class.clone()), cause);
        }
    }
    found
}
