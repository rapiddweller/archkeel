// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Measure runtime effects and bounded HTTP calls from compiler nodes.

mod bindings;
mod http;
mod operation;
mod writes;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use serde::Serialize;
use tsrs_ast::{
    Kind, ModifierFlags, Node, OuterExpressionKinds, SourceFile, get_combined_modifier_flags,
    is_declaration_name, is_external_module, is_function_like, is_string_literal_like,
    skip_outer_expressions,
};
use tsrs_checker::Checker;
use tsrs_core::P;
use tsrs_scanner::get_token_pos_of_node;

use crate::compiler::{Project, Result, text};

use bindings::{Bindings, Eval, is_fresh};
use http::HttpGet;
pub(in crate::compiler) use operation::{Operation, operation};
use writes::{Write, assignment};

#[derive(Default, Serialize)]
pub(in crate::compiler) struct Runtime {
    effects: Vec<Effect>,
    http_gets: Vec<HttpGet>,
}

pub(in crate::compiler) struct PageRuntime {
    pub(in crate::compiler) valid: bool,
    pub(in crate::compiler) effects: Vec<Effect>,
}

#[derive(Serialize)]
pub(in crate::compiler) struct Effect {
    pub(in crate::compiler) kind: EffectKind,
    pub(in crate::compiler) operation: Operation,
    pub(in crate::compiler) exact: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::compiler) enum EffectKind {
    Write,
    Dynamic,
    Export,
    Unresolved,
    UnresolvedDispatch,
}

pub(in crate::compiler) fn collect(ctx: &Project<'_>, source: P<SourceFile>) -> Result<Runtime> {
    if !source.diagnostics().is_empty() {
        return Ok(Runtime::default());
    }
    let mut checker = ctx
        .program
        .get_type_checker_for_file_exclusive(ctx.context, source);
    let http_gets = http::collect(&mut checker, source)?;
    let effects = if source.is_declaration_file() {
        Vec::new()
    } else {
        effects(&mut checker, source, Host::Project)?
    };
    Ok(Runtime { effects, http_gets })
}

pub(in crate::compiler) fn collect_page(
    checker: &mut Checker,
    source: P<SourceFile>,
    module: bool,
    ranges: Option<&[Range<u32>]>,
) -> Result<PageRuntime> {
    let valid = source.diagnostics().is_empty()
        && (module || !is_external_module(source))
        && ranges.is_none_or(|ranges| bounded_wrapper(source, ranges));
    let effects = if valid && !source.is_declaration_file() {
        effects(
            checker,
            source,
            Host::Page {
                module,
                ranged: ranges.is_some(),
            },
        )?
    } else {
        Vec::new()
    };
    Ok(PageRuntime { valid, effects })
}

fn bounded_wrapper(source: P<SourceFile>, ranges: &[Range<u32>]) -> bool {
    let top = source.statements().nodes();
    let tail = match top {
        [tail] => tail,
        [first, tail]
            if text(*first)
                .is_ok_and(|s| matches!(s.as_str(), "\"use strict\";" | "'use strict';")) =>
        {
            tail
        }
        _ => return false,
    };
    let Some(call) = of_kind(Some(*tail), Kind::ExpressionStatement).and_then(|n| n.expression())
    else {
        return false;
    };
    let Some(function) = of_kind(Some(call), Kind::CallExpression)
        .filter(|n| n.arguments().is_empty() && n.question_dot_token().is_none())
        .and_then(|n| of_kind(n.expression(), Kind::ParenthesizedExpression))
        .and_then(|n| of_kind(n.expression(), Kind::FunctionExpression))
        .filter(|n| {
            n.parameters().is_empty() && n.as_function_expression().asterisk_token().is_none()
        })
        .filter(|n| !get_combined_modifier_flags(*n).contains(ModifierFlags::Async))
    else {
        return false;
    };
    let Some(body) = function.body() else {
        return false;
    };
    let mut remaining = ranges.iter().peekable();
    body.statements().iter().all(|&statement| {
        let start = get_token_pos_of_node(statement, source, false);
        while remaining.peek().is_some_and(|range| start >= range.end) {
            remaining.next();
        }
        remaining.peek().is_some_and(|range| {
            start >= range.start
                && statement
                    .end()
                    .source_offset()
                    .is_some_and(|end| end <= range.end)
        })
    })
}

#[derive(Clone, Copy)]
enum Host {
    Project,
    Page { module: bool, ranged: bool },
}

impl Host {
    fn exact_dynamic(self) -> bool {
        matches!(self, Self::Project | Self::Page { ranged: true, .. })
    }
}

#[derive(Clone, Copy)]
struct Site {
    node: P<Node>,
    scope: P<Node>,
    in_with: bool,
}

#[derive(Default)]
struct Candidates {
    writes: Vec<(Site, Write)>,
    calls: Vec<(Site, Option<Eval>)>,
    reads: Vec<P<Node>>,
    enclosing: HashMap<P<Node>, P<Node>>,
    eval: HashSet<P<Node>>,
}

impl Candidates {
    fn record_call(&mut self, bindings: &mut Bindings<'_>, site: Site) {
        let eval = bindings.eval(site.node);
        if matches!(eval, Some(Eval::Direct)) {
            self.eval.insert(site.scope);
        }
        self.calls.push((site, eval));
    }

    fn collect(bindings: &mut Bindings<'_>, source: P<SourceFile>, script: bool) -> Self {
        let mut candidates = Self::default();
        let initial = Site {
            node: source.as_node(),
            scope: source.as_node(),
            in_with: false,
        };
        let mut pending = vec![initial];
        while let Some(mut site) = pending.pop() {
            if is_function_like(site.node) {
                candidates.enclosing.insert(site.node, site.scope);
                site.scope = site.node;
            }
            if let Some(write) = assignment(site.node, script && site.scope == source.as_node()) {
                bindings.mark_assigned(write.target);
                candidates.writes.push((site, write));
            }
            if matches!(site.node.kind(), Kind::CallExpression | Kind::NewExpression) {
                candidates.record_call(bindings, site);
            }
            if is_global_read(site.node) {
                candidates.reads.push(site.node);
            }
            let with_body = of_kind(Some(site.node), Kind::WithStatement)
                .map(|n| n.as_with_statement().statement());
            let first_child = pending.len();
            site.node.for_each_child(&mut |node| {
                pending.push(Site {
                    node,
                    scope: site.scope,
                    in_with: site.in_with || with_body == Some(node),
                });
                false
            });
            pending[first_child..].reverse();
        }
        candidates
    }
}

struct Facts {
    host: Host,
    observations: Vec<Effect>,
    covered: Vec<P<Node>>,
}

impl Facts {
    fn effect(
        &mut self,
        kind: EffectKind,
        node: P<Node>,
        target: P<Node>,
        exact: bool,
    ) -> Result<()> {
        self.observations.push(Effect {
            kind,
            operation: operation(node)?,
            exact,
        });
        self.covered.push(match self.host {
            Host::Project => target,
            Host::Page { .. } => node,
        });
        Ok(())
    }

    fn reads(mut self, reads: Vec<P<Node>>) -> Result<Vec<Effect>> {
        // Sweep sorted intervals to avoid a search for each read.
        self.covered.sort_unstable_by_key(|n| n.pos());
        let mut covered = self.covered.into_iter().peekable();
        let mut end = None;
        let kind = match self.host {
            Host::Page { ranged: true, .. } => EffectKind::UnresolvedDispatch,
            _ => EffectKind::Unresolved,
        };
        for node in reads {
            while let Some(at) = covered.next_if(|at| at.pos() <= node.pos()) {
                end = Some(end.map_or(at.end(), |old| std::cmp::max(old, at.end())));
            }
            if end.is_none_or(|end| end < node.end()) {
                self.observations.push(Effect {
                    kind,
                    operation: operation(node)?,
                    exact: false,
                });
            }
        }
        Ok(self.observations)
    }
}

fn effects(checker: &mut Checker, source: P<SourceFile>, host: Host) -> Result<Vec<Effect>> {
    let mut bindings = Bindings::new(checker, source);
    let script = !matches!(host, Host::Page { module: true, .. }) && !is_external_module(source);
    let Candidates {
        writes,
        calls,
        reads,
        enclosing,
        eval,
    } = Candidates::collect(&mut bindings, source, script);
    let mut facts = Facts {
        host,
        observations: Vec::new(),
        covered: Vec::new(),
    };
    let mut opacity = Opacity {
        eval,
        enclosing,
        cached: HashMap::new(),
    };
    writes::publish_top_level(&mut facts, &mut bindings, source, script)?;
    for (site, write) in writes {
        writes::record(&mut facts, &mut bindings, &mut opacity, site, write)?;
    }
    for (site, eval) in calls {
        record_call(&mut facts, &mut bindings, &mut opacity, site, eval)?;
    }
    facts.reads(reads)
}

struct Opacity {
    eval: HashSet<P<Node>>,
    enclosing: HashMap<P<Node>, P<Node>>,
    cached: HashMap<P<Node>, bool>,
}

impl Opacity {
    fn opaque(&mut self, entry: Site) -> bool {
        if entry.in_with || self.eval.is_empty() {
            return entry.in_with;
        }
        let mut visited = Vec::new();
        let mut scope = Some(entry.scope);
        let mut opaque = false;
        while let Some(node) = scope {
            if self.eval.contains(&node) {
                opaque = true;
                break;
            }
            if let Some(previous) = self.cached.get(&node) {
                opaque = *previous;
                break;
            }
            visited.push(node);
            scope = self.enclosing.get(&node).copied();
        }
        self.cached
            .extend(visited.into_iter().map(|node| (node, opaque)));
        opaque
    }
}

fn is_global_read(node: P<Node>) -> bool {
    if !matches!(
        identifier(node),
        Some("window" | "globalThis" | "self" | "global")
    ) || is_declaration_name(node)
        || node
            .parent()
            .is_some_and(|p| p.kind() == Kind::PropertyAccessExpression && p.name() == Some(node))
    {
        return false;
    }
    let mut use_site = node;
    while let Some(outer) = use_site.parent().filter(|&p| unwrap(p) == node) {
        use_site = outer;
    }
    of_kind(use_site.parent(), Kind::TypeOfExpression).is_none()
}

fn record_call(
    facts: &mut Facts,
    bindings: &mut Bindings<'_>,
    opacity: &mut Opacity,
    site: Site,
    eval: Option<Eval>,
) -> Result<()> {
    let node = site.node;
    let callee = unwrap(node.expression().ok_or("call has no expression")?);
    let object = receiver(callee);
    let name = match object {
        Some(object) if bindings.window_chain(object) => member(callee),
        _ => identifier(callee),
    };
    let arg = node.arguments().first().copied().map(unwrap);
    let dynamic = bindings.creates_loader(callee, object)
        || eval.is_some()
        || name == Some("Function")
        || matches!(name, Some("setTimeout" | "setInterval"))
            && arg.is_some_and(|arg| !bindings.is_function_value(arg))
        || object.and_then(identifier) == Some("document")
            && matches!(member(callee), Some("write" | "writeln"));
    if dynamic {
        facts.effect(EffectKind::Dynamic, node, callee, true)?;
    } else if node.kind() == Kind::CallExpression
        && let Some((target, uncertain)) = reflective_write(bindings, node, callee)
    {
        let uncertain = uncertain || opacity.opaque(site);
        let kind = if uncertain {
            EffectKind::Dynamic
        } else {
            EffectKind::Write
        };
        facts.effect(kind, node, target, !uncertain || facts.host.exact_dynamic())?;
    }
    Ok(())
}

fn reflective_write(
    bindings: &mut Bindings<'_>,
    call: P<Node>,
    callee: P<Node>,
) -> Option<(P<Node>, bool)> {
    let object = receiver(callee)?;
    let method = member(callee)?;
    let getter = matches!(method, "__defineGetter__" | "__defineSetter__");
    let target = if getter {
        object
    } else {
        let owner = identifier(object).or_else(|| {
            receiver(object)
                .filter(|&root| bindings.window_chain(root))
                .and_then(|_| member(object))
        });
        if !matches!(
            (owner, method),
            (
                Some("Object"),
                "assign" | "defineProperty" | "defineProperties" | "setPrototypeOf"
            ) | (Some("Reflect"), "set" | "defineProperty" | "setPrototypeOf")
        ) {
            return None;
        }
        if bindings.local(object) {
            return (!bindings.fresh(object)).then_some((call, true));
        }
        unwrap(*call.arguments().first()?)
    };
    if is_fresh(target) || bindings.local(target) && bindings.fresh(target) {
        return None;
    }
    if !bindings.free(target) {
        return Some((call, true));
    }
    if !getter
        && matches!(method, "assign" | "defineProperties")
        && call.arguments().iter().skip(1).all(|&arg| {
            of_kind(Some(unwrap(arg)), Kind::ObjectLiteralExpression).is_some_and(|n| {
                n.as_object_literal_expression()
                    .properties()
                    .nodes()
                    .is_empty()
            })
        })
    {
        return None;
    }
    Some((target, false))
}

fn unwrap(node: P<Node>) -> P<Node> {
    skip_outer_expressions(
        node,
        OuterExpressionKinds::Parentheses | OuterExpressionKinds::Assertions,
    )
}

fn of_kind(node: Option<P<Node>>, kind: Kind) -> Option<P<Node>> {
    node.filter(|n| n.kind() == kind)
}

fn identifier(node: P<Node>) -> Option<&'static str> {
    (node.kind() == Kind::Identifier).then(|| node.text())
}

fn member(node: P<Node>) -> Option<&'static str> {
    match node.kind() {
        Kind::PropertyAccessExpression => node.name().map(|name| name.text()),
        Kind::ElementAccessExpression => {
            let argument = node.as_element_access_expression().argument_expression();
            is_string_literal_like(argument).then(|| argument.text())
        }
        _ => None,
    }
}

fn receiver(node: P<Node>) -> Option<P<Node>> {
    match node.kind() {
        Kind::PropertyAccessExpression | Kind::ElementAccessExpression => {
            node.expression().map(unwrap)
        }
        _ => None,
    }
}
