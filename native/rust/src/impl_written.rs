// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declaration and syntax checks for written paths to inherent members.

use crate::definitions::Form;
use crate::modules::{Edge, Frame, Index, TypeOf};
use crate::scan::{Reference, Via};
use crate::tree::Module;
use crate::type_reach_filter::{Declaration, WrittenCalls};

use super::Members;

pub(super) fn associated(
    calls: &WrittenCalls<'_>,
    frame: &Frame<'_>,
    reference: &Reference,
    members: &Members<'_>,
) -> Option<Edge> {
    let (member, receiver) = reference.names.split_last()?;
    if receiver.is_empty() || reference.absolute || !matches!(reference.via, Via::Path) {
        return None;
    }
    let site = &reference.site;
    let source = frame.lexical_at(&reference.scope);
    let (_, source) = source.split_once('.')?;
    let declaration = calls.at((source, &frame.module.rel, site.line, site.column))?;
    edge(declaration, member, members)
}

fn edge(declaration: &Declaration, member: &str, members: &Members<'_>) -> Option<Edge> {
    let candidates = [members.owned.get(member), members.foreign.get(member)];
    let mut matched = candidates.into_iter().flatten().flatten().filter(|block| {
        block.module.rel == declaration.file
            && block.member.position == (declaration.line, declaration.column)
            && compiler_module(&block.lexical, &declaration.module)
    });
    let (block, None) = (matched.next()?, matched.next()) else {
        return None;
    };
    let TypeOf::Known(at, ty) = &block.ty else {
        return None;
    };
    if *ty != declaration.receiver_name || !compiler_module(at, &declaration.receiver_module) {
        return None;
    }
    Some(Edge {
        module: block.module.module.clone(),
        lexical: block.lexical.clone(),
        symbol: Some(member.to_owned()),
        level: 0,
        member_of: Some((at.clone(), ty.clone())),
    })
}

fn compiler_module(lexical: &str, compiled: &str) -> bool {
    lexical
        .split_once('.')
        .is_some_and(|(_, module)| module.split('.').eq(compiled.split("::")))
}

/// Whether the enum has a variant of the name: `E::n(..)` then builds the variant.
pub(super) fn variant(index: &Index<'_>, lexical: &str, ty: &str, member: &str) -> bool {
    let frame = index.file_of(lexical).and_then(|file| index.frame(file));
    let definitions = frame
        .into_iter()
        .flat_map(|frame| &frame.module.scan.definitions);
    let mut enums = definitions.filter(|d| d.form == Form::Enum && d.name == ty);
    enums.any(|d| d.variants.iter().any(|name| name == member))
}

/// A macro can change the binding of the first name unless the path has a fixed root.
pub(super) fn rebound(module: &Module, reference: &Reference, shadowed: bool) -> bool {
    let fixed = ["crate", "self", "super", "Self"];
    let first = reference.names.first().map_or("", String::as_str);
    let scan = &module.scan;
    let macros = scan.body_macros || scan.module_macros || (scan.placed_macros && shadowed);
    macros && !reference.absolute && !fixed.contains(&first)
}
