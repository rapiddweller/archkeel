// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Exact compiler binding for a written path to an inherent member.

use crate::impl_globs::WrittenMember;
use crate::modules::{Edge, TypeOf};
use crate::scan::{Reference, Via};
use crate::type_reach_filter::{Declaration, WrittenCalls};

pub(super) fn declaration<'a>(
    calls: &'a WrittenCalls<'_>,
    (lexical, file): (&str, &str),
    reference: &Reference,
) -> Option<&'a Declaration> {
    if reference.absolute || !matches!(reference.via, Via::Path) {
        return None;
    }
    let site = &reference.site;
    let (_, source) = lexical.split_once('.')?;
    calls.at((source, file, site.line, site.column))
}

pub(super) fn associated(
    declaration: &Declaration,
    (member, candidates): (&str, &[WrittenMember<'_>]),
) -> Option<Edge> {
    let mut matched = candidates.iter().filter(|block| {
        block.file == declaration.file
            && block.position == (declaration.line, declaration.column)
            && compiler_module(block.lexical, &declaration.module)
    });
    let (block, None) = (matched.next()?, matched.next()) else {
        return None;
    };
    let TypeOf::Known(at, ty) = block.ty else {
        return None;
    };
    if *ty != declaration.receiver_name || !compiler_module(at, &declaration.receiver_module) {
        return None;
    }
    Some(Edge {
        module: block.module.to_owned(),
        lexical: block.lexical.to_owned(),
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
