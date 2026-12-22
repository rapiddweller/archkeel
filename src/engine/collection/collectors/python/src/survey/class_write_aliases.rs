// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Possible receiver identities only veto a proof. A shared spelling never grants one.

use crate::module::builtin_roles::{self, Role};
use crate::survey::binders::Binders;
use crate::survey::value::assignment_parts;
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Arguments, Expr, Stmt};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Receivers {
    pub(super) library_values: HashSet<String>,
    pub(super) exposed_imports: HashSet<String>,
    pub(super) escaped: Inputs,
    pub(super) returned: Inputs,
    sources: HashMap<String, Inputs>,
    pub(super) direct: HashSet<String>,
    pub(super) projected: HashSet<String>,
    named_writes: HashMap<String, Projection>,
    computed_writes: Projection,
    runner_owners: HashSet<String>,
    pub(super) pending_keys: HashSet<String>,
    pub(super) applications: HashSet<String>,
}

#[derive(Default)]
struct Projection {
    aliases: HashSet<String>,
    projected: HashSet<String>,
    origins: OnceCell<HashSet<String>>,
}

impl Projection {
    fn add(&mut self, inputs: &Inputs) {
        self.aliases.extend(inputs.names.iter().cloned());
        self.projected.extend(inputs.projected.iter().cloned());
    }

    // Most string arguments never name a member read. The survey finishes
    // collecting aliases before the first member lookup.
    fn contains(&self, class: &str, sources: &HashMap<String, Inputs>) -> bool {
        self.origins
            .get_or_init(|| {
                let mut origins = self.projected.clone();
                let mut aliases = self.aliases.clone();
                follow_names(sources, &mut aliases, |inputs| {
                    origins.extend(inputs.projected.iter().cloned());
                });
                expand(sources, &mut origins);
                origins
            })
            .contains(class)
    }
}

#[derive(Default)]
pub(super) struct Inputs {
    names: HashSet<String>,
    callees: HashSet<String>,
    receivers: HashSet<String>,
    exposed_classes: HashSet<String>,
    projected: HashSet<String>,
}

// A returned call gives the caller its result, not its callee. A projection
// from that result can expose its receiver again, as in Page().__class__.
impl<'a> Visitor<'a> for Inputs {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Call(call) => {
                Roots(&mut self.callees).visit_expr(&call.func);
                // An escaping result can expose the class of any argument.
                Roots(&mut self.projected).visit_arguments(&call.arguments);
                self.visit_arguments(&call.arguments);
            }
            Expr::Attribute(attr) => {
                self.names.insert(attr.attr.to_string());
                Roots(&mut self.receivers).visit_expr(&attr.value);
                if attr.attr.starts_with("__") {
                    Roots(&mut self.exposed_classes).visit_expr(&attr.value);
                }
            }
            Expr::Name(name) => {
                self.names.insert(name.id.to_string());
            }
            _ => visitor::walk_expr(self, expr),
        }
    }
}

struct Roots<'a>(&'a mut HashSet<String>);

impl<'a> Visitor<'a> for Roots<'_> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(name) => {
                self.0.insert(name.id.to_string());
            }
            Expr::Attribute(attr) => {
                self.0.insert(attr.attr.to_string());
            }
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}

pub(super) fn builtin_type(expr: &Expr, binders: &Binders) -> bool {
    matches!(expr, Expr::Name(n)
        if builtin_roles::has(n.id.as_str(), Role::WRITTEN_TYPE)
            && binders.builtin_visible(n.id.as_str()))
}

// A type check passes its subject to the target's metaclass hooks.
pub(super) fn type_check<'a>(
    call: &'a ruff_python_ast::ExprCall,
    binders: &Binders,
) -> Option<(&'a Expr, &'a Expr)> {
    let [subject, target] = call.arguments.args.as_ref() else {
        return None;
    };
    (call.arguments.keywords.is_empty()
        && !matches!(subject, Expr::Starred(_))
        && !matches!(target, Expr::Starred(_))
        && matches!(call.func.as_ref(), Expr::Name(n)
            if matches!(n.id.as_str(), "isinstance" | "issubclass") && binders.builtin_visible(&n.id)))
        .then_some((subject, target))
}

impl Receivers {
    // All imports, including sources outside the selected package, contribute possible
    // origins. Only the import resolver can establish a binding.
    pub(super) fn import(&mut self, record: &Record<ImportFact>) {
        let data = record.payload().data();
        let Some(binding) = data.binding.as_deref() else {
            return;
        };
        if let Some(symbol) = data.symbol.as_deref() {
            self.link(binding, symbol);
        }
        self.link(binding, data.target_module.as_str());
    }

    pub(super) fn expression(
        &mut self,
        expr: &Expr,
        binders: &Binders,
        in_annotation: bool,
        application: Option<&str>,
    ) {
        match expr {
            Expr::Call(call) => {
                if let Some((subject, _)) = type_check(call, binders) {
                    // Pass the value, not the constructor that returned it.
                    self.returned.visit_expr(subject);
                } else {
                    self.call_arguments(&call.arguments);
                }
            }
            // The annotation reader resolves type arguments. Runtime subscription
            // passes the key to user code, including a locally declared class.
            Expr::Subscript(sub) if !in_annotation && !builtin_type(&sub.value, binders) => {
                self.subscription_key(&sub.slice, binders, application);
            }
            Expr::BinOp(op) => self.operands(&op.left, &op.right, binders),
            Expr::Yield(_) | Expr::YieldFrom(_) => self.returned.visit_expr(expr),
            Expr::Named(node) => self.assignment(&node.target, &node.value),
            _ => {}
        }
    }

    fn call_arguments(&mut self, args: &Arguments) {
        if args.len() < 2 {
            self.escaped.visit_arguments(args);
            return;
        }
        let values = || args.iter_source_order().map(|arg| arg.value());
        let variables = values().filter(|arg| arg.is_name_expr()).count();
        // A variable cannot supply both the projected receiver and its member.
        let receiver = |arg: &Expr| {
            (arg.is_call_expr() && variables > 0) || (arg.is_name_expr() && variables > 1)
        };
        let mut inputs = Inputs::default();
        for arg in values().filter(|arg| receiver(arg)) {
            inputs.visit_expr(arg);
        }
        self.computed_writes.add(&inputs);
        for arg in values().filter(|arg| !receiver(arg)) {
            inputs.visit_expr(arg);
        }
        for name in values().filter_map(Expr::as_string_literal_expr) {
            self.named_writes
                .entry(name.value.to_str().to_owned())
                .or_default()
                .add(&inputs);
        }
        self.escaped.names.extend(inputs.names);
        self.escaped.callees.extend(inputs.callees);
        self.escaped.receivers.extend(inputs.receivers);
        self.escaped.exposed_classes.extend(inputs.exposed_classes);
        self.escaped.projected.extend(inputs.projected);
    }

    pub(super) fn projected_write(&self, class: &str, member: &str) -> bool {
        self.computed_writes.contains(class, &self.sources)
            || self
                .named_writes
                .get(member)
                .is_some_and(|p| p.contains(class, &self.sources))
    }

    fn subscription_key(&mut self, expr: &Expr, binders: &Binders, application: Option<&str>) {
        match (expr, application) {
            (Expr::Tuple(t), _) => t
                .elts
                .iter()
                .for_each(|item| self.subscription_key(item, binders, application)),
            (Expr::List(l), _) => l
                .elts
                .iter()
                .for_each(|item| self.subscription_key(item, binders, application)),
            (Expr::Subscript(_), _) => {}
            _ if builtin_type(expr, binders) => {}
            (Expr::Name(name), Some(target)) => {
                self.applications.insert(target.to_owned());
                self.pending_keys.insert(name.id.to_string());
            }
            _ => self.escaped.visit_expr(expr),
        }
    }

    // Both forward and reflected dispatch can give an operand to user code.
    // A literal or visible builtin type cannot retain its peer.
    fn operands(&mut self, left: &Expr, right: &Expr, binders: &Binders) {
        let inert = |expr: &Expr| expr.is_literal_expr() || builtin_type(expr, binders);
        if !inert(left) && !inert(right) {
            self.escaped.visit_expr(left);
            self.escaped.visit_expr(right);
        }
    }

    pub(super) fn aliases(&mut self, stmt: &Stmt, binders: &Binders, function: Option<&str>) {
        if let Some((targets, Some(value))) = assignment_parts(stmt) {
            for target in targets {
                self.assignment(target, value);
            }
            return;
        }
        match stmt {
            // In-place operations can export the operand through an existing alias.
            Stmt::AugAssign(node) => self.operands(&node.target, &node.value, binders),
            Stmt::For(node) => self.assignment(&node.target, &node.iter),
            Stmt::With(node) => node.items.iter().for_each(|item| {
                if let Some(target) = &item.optional_vars {
                    self.assignment(target, &item.context_expr);
                }
            }),
            // A capture can expose an arbitrary part of the subject.
            Stmt::Match(node) => self.escaped.visit_expr(&node.subject),
            // The caller can obtain a result by implicit dispatch. No written
            // function name is required at that site.
            Stmt::Return(node) => {
                let Some(value) = &node.value else { return };
                self.returned.visit_expr(value);
                // Follow factory inputs only when a caller exposes the result.
                if let Some(name) = function {
                    Roots(&mut self.sources.entry(name.to_owned()).or_default().callees)
                        .visit_expr(value);
                }
            }
            _ => {}
        }
    }

    pub(super) fn assignment(&mut self, target: &Expr, value: &Expr) {
        if value.is_literal_expr() {
            return;
        }
        // Every input of an assigned expression is a possible origin. A compound
        // target can export any of them, so do not simulate container contents.
        match target {
            Expr::Name(dst) => self
                .sources
                .entry(dst.id.to_string())
                .or_default()
                .visit_expr(value),
            _ => self.escaped.visit_expr(value),
        }
    }

    fn link(&mut self, name: &str, source: &str) {
        self.sources
            .entry(name.to_owned())
            .or_default()
            .names
            .insert(source.to_owned());
    }

    pub(super) fn runner_owner(&mut self, expr: &Expr) {
        Roots(&mut self.runner_owners).visit_expr(expr);
    }

    pub(super) fn uses_builtin_runner(&self) -> bool {
        self.runner_owners.contains("builtins")
    }

    pub(super) fn propagate(&mut self) {
        // A returned value follows aliases. A projection or write follows
        // every input, including a constructor.
        let exposed = &mut self.escaped.exposed_classes;
        let projected = &mut self.projected;
        projected.extend(self.escaped.projected.drain());
        projected.extend(self.returned.projected.drain());
        exposed.extend(self.returned.exposed_classes.drain());
        follow_names(&self.sources, &mut self.returned.names, |inputs| {
            self.escaped
                .receivers
                .extend(inputs.receivers.iter().cloned());
            exposed.extend(inputs.exposed_classes.iter().cloned());
            projected.extend(inputs.projected.iter().cloned());
        });
        // A method value or a construction result is not the class itself.
        self.direct = self.escaped.names.clone();
        self.direct.extend(self.pending_keys.iter().cloned());
        follow_names(&self.sources, &mut self.direct, |inputs| {
            exposed.extend(inputs.exposed_classes.iter().cloned());
            projected.extend(inputs.projected.iter().cloned());
        });
        self.direct.extend(self.returned.names.iter().cloned());
        expand(&self.sources, exposed);
        expand(&self.sources, projected);
        self.direct.extend(exposed.drain());
        self.escaped.names.extend(self.returned.receivers.drain());
        self.escaped.names.extend(self.escaped.receivers.drain());
        self.escaped.names.extend(self.escaped.callees.drain());
        // A qualified runner can be reached through the same assignments
        // and re-exports as an ordinary receiver. Expand each origin set once.
        expand(&self.sources, &mut self.escaped.names);
        expand(&self.sources, &mut self.runner_owners);
        expand(&self.sources, &mut self.library_values);
        expand(&self.sources, &mut self.pending_keys);
        self.escaped.names.extend(self.returned.names.drain());
    }

    pub(super) fn contains(&self, name: &str) -> bool {
        self.escaped.names.contains(name) || self.pending_keys.contains(name)
    }
}

fn follow_names(
    sources: &HashMap<String, Inputs>,
    roots: &mut HashSet<String>,
    mut projections: impl FnMut(&Inputs),
) {
    let mut pending: Vec<_> = roots.drain().collect();
    while let Some(name) = pending.pop() {
        if !roots.insert(name.clone()) {
            continue;
        }
        if let Some(inputs) = sources.get(&name) {
            projections(inputs);
            pending.extend(inputs.names.iter().cloned());
        }
    }
}

fn expand(sources: &HashMap<String, Inputs>, roots: &mut HashSet<String>) {
    let mut pending: Vec<_> = roots.iter().cloned().collect();
    while let Some(name) = pending.pop() {
        let Some(inputs) = sources.get(&name) else {
            continue;
        };
        for origin in inputs
            .names
            .iter()
            .chain(&inputs.receivers)
            .chain(&inputs.callees)
        {
            if roots.insert(origin.clone()) {
                pending.push(origin.clone());
            }
        }
    }
}

pub(super) type Aliases = HashMap<String, HashSet<String>>;

/// Follow the same import edges for writers and runners, including renamed
/// re-exports. Each binding is expanded at most once per operation.
pub(super) fn builtin_aliases<'a>(
    records: impl Iterator<Item = &'a Record<ImportFact>>,
    operations: [(&[&str], &mut Aliases); 2],
) {
    let mut consumers = HashMap::new();
    for record in records {
        let data = record.payload().data();
        let Some(binding) = data.binding.as_deref() else {
            continue;
        };
        let module = data.source_module.as_str();
        if let Some(symbol) = data.symbol.as_deref() {
            consumers
                .entry((data.target_module.as_str(), symbol))
                .or_insert_with(Vec::new)
                .push((module, binding));
        }
    }
    for (names, aliases) in operations {
        let mut pending: Vec<_> = names.iter().map(|name| ("builtins", *name)).collect();
        while let Some(source) = pending.pop() {
            let Some(imports) = consumers.get(&source) else {
                continue;
            };
            pending.extend(imports.iter().copied().filter(|(module, binding)| {
                aliases
                    .entry((*module).to_owned())
                    .or_default()
                    .insert((*binding).to_owned())
            }));
        }
    }
}
