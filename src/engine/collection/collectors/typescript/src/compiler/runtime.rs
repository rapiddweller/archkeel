// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Measure runtime effects and bounded HTTP calls from compiler nodes.

mod bindings;
mod effects;
mod http;
mod operation;
mod page_elements;
mod page_library;
mod page_members;
mod page_table;
mod syntax;
mod writes;

#[cfg(test)]
#[path = "../../tests/unit/compiler/runtime/tests.rs"]
mod tests;

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use tsrs_ast::{
    Kind, ModifierFlags, Node, SourceFile, get_combined_modifier_flags, is_declaration_name,
    is_external_module, is_function_like,
};
use tsrs_checker::Checker;
use tsrs_core::P;
use tsrs_scanner::get_token_pos_of_node;

use crate::compiler::inputs::Result;
use crate::compiler::location::text;
use crate::compiler::project::Project;

use crate::runtime::Kind as EffectKind;
pub(in crate::compiler) use crate::runtime::{Effect, Runtime};
use bindings::{Bindings, Eval, is_fresh};
use effects::{Access, Facts, Host, Opacity, Read, Site};
pub(in crate::compiler) use operation::describe_operation;
pub(in crate::compiler) use page_library::Library;
use page_members::Writes;
use syntax::{identifier, member, of_kind, receiver, unwrap};
use writes::{Write, assignment};

pub(in crate::compiler) struct PageRuntime {
    pub(in crate::compiler) valid: bool,
    pub(in crate::compiler) effects: Vec<Effect>,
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
        collect_effects(&mut checker, source, Host::Project, &ctx.library)?
    };
    Ok(Runtime { effects, http_gets })
}

pub(in crate::compiler) fn collect_page(
    checker: &mut Checker,
    source: P<SourceFile>,
    module: bool,
    ranges: Option<&[Range<u32>]>,
    library: &Library,
) -> Result<PageRuntime> {
    let valid = source.diagnostics().is_empty()
        && (module || !is_external_module(source))
        && ranges.is_none_or(|ranges| bounded_wrapper(source, ranges));
    let effects = if valid && !source.is_declaration_file() {
        collect_effects(
            checker,
            source,
            Host::Page {
                module,
                ranged: ranges.is_some(),
            },
            library,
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

#[derive(Default)]
struct Candidates {
    writes: Vec<(Site, Write)>,
    calls: Vec<(Site, Option<Eval>)>,
    reads: Vec<Read>,
    members: Vec<P<Node>>,
    targets: Writes,
    // A binding or a form of the file can hide the browser global from every read.
    open: bool,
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

    fn collect(
        bindings: &mut Bindings<'_>,
        source: P<SourceFile>,
        script: bool,
        library: &Library,
    ) -> Self {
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
                let value = of_kind(Some(write.node), Kind::BinaryExpression)
                    .map(|n| n.as_binary_expression().right());
                candidates.targets.insert(write.target, value);
                candidates.writes.push((site, write));
            }
            if matches!(site.node.kind(), Kind::CallExpression | Kind::NewExpression) {
                candidates.record_call(bindings, site);
            }
            if library.candidate(site.node, candidates.targets.contains_key(&site.node)) {
                candidates.members.push(site.node);
            }
            if is_global_read(site.node) {
                candidates.reads.push(classify(site.node));
            }
            candidates.open |= hides_window(site.node);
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

fn collect_effects(
    checker: &mut Checker,
    source: P<SourceFile>,
    host: Host,
    library: &Library,
) -> Result<Vec<Effect>> {
    let mut bindings = Bindings::new(checker, source);
    let script = !matches!(host, Host::Page { module: true, .. }) && !is_external_module(source);
    let Candidates {
        writes,
        calls,
        reads,
        members,
        targets,
        open,
        enclosing,
        eval,
    } = Candidates::collect(&mut bindings, source, script, library);
    let mut facts = Facts::new(host);
    let mut opacity = Opacity::new(eval, enclosing);
    writes::publish_top_level(&mut facts, &mut bindings, source, script)?;
    for (site, write) in writes {
        writes::record(&mut facts, &mut bindings, &mut opacity, site, write)?;
    }
    for (site, eval) in calls {
        record_call(&mut facts, &mut bindings, &mut opacity, site, eval)?;
    }
    for node in members {
        let target = targets.get(&node).copied();
        if let Some(name) = library.held(&mut bindings, node, target.is_some(), target.flatten()) {
            facts.page_member(node, name)?;
        }
    }
    facts.reads(reads, !script && !open)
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
    !is_typeof_operand(node)
}

/// Names that can load a module or run text: a read through them stays undecided.
const LOADERS: [&str; 7] = [
    "require",
    "importScripts",
    "eval",
    "Function",
    "define",
    "import",
    "constructor",
];

/// The member read `window.name`, when it only reads a property of the global object.
/// A bare object can escape. Computed keys, loader names and longer chains can hide a module load.
fn plain_member(member: P<Node>) -> bool {
    let Some(key) = member.name().filter(|name| name.kind() == Kind::Identifier) else {
        return false;
    };
    if LOADERS.contains(&key.text()) {
        return false;
    }
    let mut outer = member;
    while let Some(parent) = outer.parent() {
        match parent.kind() {
            Kind::ParenthesizedExpression
            | Kind::AsExpression
            | Kind::NonNullExpression
            | Kind::SatisfiesExpression
            | Kind::TypeAssertionExpression => outer = parent,
            Kind::PropertyAccessExpression
            | Kind::ElementAccessExpression
            | Kind::DeleteExpression => return false,
            _ => return true,
        }
    }
    true
}

fn is_member_object(node: P<Node>) -> bool {
    of_kind(node.parent(), Kind::PropertyAccessExpression)
        .is_some_and(|p| p.expression() == Some(node))
}

fn classify(node: P<Node>) -> Read {
    let member = node
        .parent()
        .filter(|_| is_member_object(node))
        .filter(|&member| plain_member(member));
    let (operation, access) = match (member, identifier(node)) {
        (Some(member), Some("window")) => (member, Access::Browser),
        (Some(_), _) => (node, Access::Plain),
        (None, _) => (node, Access::Unresolved),
    };
    Read {
        node,
        operation,
        access,
    }
}

/// A form that can bind or reach the browser global without a written name.
fn hides_window(node: P<Node>) -> bool {
    match node.kind() {
        Kind::WithStatement | Kind::ModuleDeclaration => true,
        Kind::Identifier => match node.text() {
            "eval" => true,
            "window" => !is_member_object(node) && !is_typeof_operand(node),
            _ => false,
        },
        _ => node.modifier_flags().contains(ModifierFlags::Ambient),
    }
}

fn is_typeof_operand(node: P<Node>) -> bool {
    let mut use_site = node;
    while let Some(outer) = use_site.parent().filter(|&p| unwrap(p) == node) {
        use_site = outer;
    }
    of_kind(use_site.parent(), Kind::TypeOfExpression).is_some()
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
