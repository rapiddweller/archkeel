// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Recognize writes and classify their targets with compiler binding evidence.

use tsrs_ast::{
    Kind, ModifierFlags, Node, NodeFlags, SourceFile, get_combined_modifier_flags,
    is_assignment_operator,
};
use tsrs_core::P;

use crate::compiler::inputs::Result;

use super::bindings::Bindings;
use super::effects::{EffectKind, Facts, Host, Opacity, Site};
use super::syntax::{member, receiver, unwrap};

pub(super) struct Write {
    pub(super) target: P<Node>,
    pub(super) node: P<Node>,
    form: WriteForm,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WriteForm {
    Assignment,
    Loop,
    ScriptVar,
}

pub(super) fn assignment(node: P<Node>, script: bool) -> Option<Write> {
    let target = match node.kind() {
        Kind::BinaryExpression
            if is_assignment_operator(node.as_binary_expression().operator_token.kind()) =>
        {
            node.as_binary_expression().left
        }
        Kind::PrefixUnaryExpression if is_update(node.as_prefix_unary_expression().operator()) => {
            node.as_prefix_unary_expression().operand()
        }
        Kind::PostfixUnaryExpression
            if is_update(node.as_postfix_unary_expression().operator()) =>
        {
            node.as_postfix_unary_expression().operand()
        }
        Kind::ForInStatement | Kind::ForOfStatement => return loop_write(node, script),
        _ => return None,
    };
    Some(Write {
        target: unwrap(target),
        node,
        form: WriteForm::Assignment,
    })
}

fn is_update(kind: Kind) -> bool {
    matches!(kind, Kind::PlusPlusToken | Kind::MinusMinusToken)
}

fn loop_write(node: P<Node>, script: bool) -> Option<Write> {
    let initial = node.as_for_in_or_of_statement().initializer();
    let (target, form) = match initial.kind() {
        Kind::VariableDeclarationList
            if script && !initial.flags().intersects(NodeFlags::BlockScoped) =>
        {
            let list = initial
                .as_variable_declaration_list()
                .declarations()
                .nodes();
            (list.first()?.name()?, WriteForm::ScriptVar)
        }
        Kind::VariableDeclarationList => return None,
        _ => (initial, WriteForm::Loop),
    };
    Some(Write {
        target: unwrap(target),
        node: target,
        form,
    })
}

pub(super) fn publish_top_level(
    facts: &mut Facts,
    bindings: &mut Bindings<'_>,
    source: P<SourceFile>,
    script: bool,
) -> Result<()> {
    for &statement in source.statements().nodes() {
        if matches!(facts.host, Host::Project)
            && statement.kind() == Kind::ExportAssignment
            && statement.as_export_assignment().is_export_equals()
            && !bindings.known_export_value(statement.as_export_assignment().expression())
        {
            facts.effect(EffectKind::Export, statement, statement, true)?;
        }
        if script {
            publish_script_statement(facts, statement)?;
        }
    }
    Ok(())
}

fn publish_script_statement(facts: &mut Facts, statement: P<Node>) -> Result<()> {
    if get_combined_modifier_flags(statement).contains(ModifierFlags::Ambient) {
        return Ok(());
    }
    match statement.kind() {
        Kind::VariableStatement => {
            let list = statement
                .as_variable_statement()
                .declaration_list()
                .as_variable_declaration_list();
            for &decl in list.declarations().nodes() {
                facts.effect(EffectKind::Write, decl, decl, true)?;
            }
        }
        Kind::FunctionDeclaration if statement.body().is_some() => {
            facts.effect(EffectKind::Write, statement, statement, true)?;
        }
        Kind::ClassDeclaration | Kind::EnumDeclaration | Kind::ModuleDeclaration => {
            facts.effect(EffectKind::Write, statement, statement, true)?;
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn record(
    facts: &mut Facts,
    bindings: &mut Bindings<'_>,
    opacity: &mut Opacity,
    site: Site,
    write: Write,
) -> Result<()> {
    let Write { target, node, form } = write;
    let mut root = target;
    while let Some(object) = receiver(root) {
        root = object;
    }
    let local_receiver = root != target && bindings.local(root);
    let unproven_loop =
        form == WriteForm::Loop && (root.kind() != Kind::Identifier || local_receiver);
    let destructured = matches!(
        target.kind(),
        Kind::ObjectLiteralExpression
            | Kind::ArrayLiteralExpression
            | Kind::ObjectBindingPattern
            | Kind::ArrayBindingPattern
    );
    // Freshness applies to the receiver itself. A property can refer to shared state.
    let unproven_local = local_receiver
        && (receiver(target) != Some(root)
            || !bindings.fresh(root) && !known_ref(bindings, target, root));
    if opacity.opaque(site)
        || destructured
        || unproven_loop
        || unproven_local
        || form == WriteForm::ScriptVar
    {
        facts.effect(
            EffectKind::Dynamic,
            node,
            target,
            facts.host.exact_dynamic(),
        )?;
    } else if bindings.free(root) && (root == target || !bindings.window_chain(target)) {
        facts.effect(EffectKind::Write, node, target, true)?;
    }
    Ok(())
}

fn known_ref(bindings: &mut Bindings<'_>, target: P<Node>, root: P<Node>) -> bool {
    target.kind() == Kind::PropertyAccessExpression
        && member(target) == Some("current")
        && bindings.react_ref(root)
}
