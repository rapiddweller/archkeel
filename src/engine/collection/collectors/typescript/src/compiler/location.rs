// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Convert compiler byte spans at the boundary of each ArchKeel record format.

use super::inputs::{Result, relative};
pub(in crate::compiler) use crate::records::Place;
use serde::Serialize;
use tsrs_ast::{Diagnostic, Node, SourceFile, get_source_file_of_node};
use tsrs_core::P;
use tsrs_scanner::{
    get_ecma_line_and_byte_offset_of_position, get_ecma_line_and_utf16_character_of_position,
    get_ecma_line_of_position, get_token_pos_of_node,
};

pub(in crate::compiler) fn span(node: P<Node>) -> Result<(P<SourceFile>, u32, u32)> {
    let source = get_source_file_of_node(node).ok_or("missing source")?;
    node.pos().source_offset().ok_or("synthetic start")?;
    Ok((
        source,
        get_token_pos_of_node(node, source, false),
        node.end().source_offset().ok_or("synthetic end")?,
    ))
}

pub(in crate::compiler) fn text(node: P<Node>) -> Result<String> {
    let (source, start, end) = span(node)?;
    Ok(source
        .text()
        .get(usize::try_from(start)?..usize::try_from(end)?)
        .ok_or("invalid compiler span")?
        .to_owned())
}

pub(in crate::compiler) fn place(node: P<Node>) -> Result<Place> {
    let (source, start, end) = span(node)?;
    location(source, start, end, false)
}

pub(in crate::compiler) fn place_at(node: P<Node>, start: u32) -> Result<Place> {
    let (source, _, end) = span(node)?;
    location(source, start, end, false)
}

pub(in crate::compiler) fn site(node: P<Node>) -> Result<Place> {
    let (source, start, end) = span(node)?;
    site_range(source, start, end)
}

pub(in crate::compiler) fn site_range(
    source: P<SourceFile>,
    start: u32,
    end: u32,
) -> Result<Place> {
    location(source, start, end, true)
}

fn location(source: P<SourceFile>, start: u32, end: u32, utf16: bool) -> Result<Place> {
    let slice = source
        .text()
        .get(usize::try_from(start)?..usize::try_from(end)?)
        .ok_or("invalid compiler span")?;
    let (byte_line, byte_col) = get_ecma_line_and_byte_offset_of_position(&*source, start);
    let (line, column) = if utf16 {
        let (line, units) = get_ecma_line_and_utf16_character_of_position(&*source, start);
        (line, units + 1)
    } else {
        (byte_line, byte_col)
    };
    Ok(Place {
        file: relative(source.file_name()).to_owned(),
        line: i64::try_from(line)? + 1,
        column: i64::from(column),
        end_line: i64::try_from(get_ecma_line_of_position(&*source, end))? + 1,
        excerpt: if utf16 {
            slice.chars().take(400).collect()
        } else {
            String::new()
        },
        anchor_byte: usize::try_from(byte_col)?,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Collection,
    Resolution,
}

#[derive(Serialize)]
pub(crate) struct Gap {
    pub(crate) kind: Kind,
    pub(crate) reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) detail: Option<String>,
    pub(crate) at: Option<Place>,
    /// The compiler code of a diagnostic that the collection tolerates, such as `TS5023`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) code: Option<String>,
}

impl Gap {
    /// A diagnostic that the collection tolerates. The gap keeps its code for the limitation list.
    pub(super) fn tolerated(d: P<Diagnostic>) -> Self {
        Self {
            code: Some(format!("TS{}", d.code())),
            ..Self::collection(diagnostic(d), None)
        }
    }
    pub(super) fn resolution(reason: impl Into<String>, at: Option<Place>) -> Self {
        Self {
            kind: Kind::Resolution,
            detail: None,
            reason: reason.into(),
            at,
            code: None,
        }
    }
    pub(super) fn collection(reason: impl Into<String>, at: Option<Place>) -> Self {
        Self {
            kind: Kind::Collection,
            detail: None,
            reason: reason.into(),
            at,
            code: None,
        }
    }
}

pub(super) fn diagnostic(d: P<Diagnostic>) -> String {
    let mut bytes = Vec::new();
    tsrs_compiler::diagnosticwriter::write_flattened_diagnostic_message(&mut bytes, d, "\n");
    format!(
        "TS{}: {}",
        d.code(),
        String::from_utf8_lossy(&bytes).replace("/work/", "./")
    )
}
