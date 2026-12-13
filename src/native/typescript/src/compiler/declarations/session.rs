// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compiler state and symbol operations for a file's declaration collection.

use tsrs_ast::{Kind, Node, NodeFlags, SourceFile, Symbol, SymbolFlags};
use tsrs_checker::Checker;
use tsrs_core::P;

use super::model::{Citation, DeclarationGap, Declarations};
use crate::compiler::inputs::{Mode, Result};
use crate::compiler::location::place;
use crate::compiler::project::Project;

pub(super) struct FileDeclarations<'a, 'project> {
    pub(super) project: &'a Project<'project>,
    pub(super) source: P<SourceFile>,
    pub(super) checker: &'a mut Checker,
    pub(super) output: &'a mut Declarations,
}

impl FileDeclarations<'_, '_> {
    pub(super) fn citation(&self, node: P<Node>) -> Result<Citation> {
        let at = place(node)?;
        Ok(if self.project.mode == Mode::Exports {
            Citation::Line {
                file: at.file,
                line: at.line,
            }
        } else {
            Citation::Span(at)
        })
    }

    pub(super) fn gap(&mut self, cause: &'static str, reason: String, at: Option<Citation>) {
        self.output.gaps.push(DeclarationGap { cause, reason, at });
    }

    pub(super) fn module_exports(&mut self) -> Vec<P<Symbol>> {
        self.checker
            .get_symbol_at_location_exported(self.source.as_node())
            .map_or_else(Vec::new, |module| {
                self.checker.get_exports_of_module_exported(module)
            })
    }
}

pub(super) fn inline_function(node: Option<P<Node>>) -> Option<P<Node>> {
    node.filter(|n| matches!(n.kind(), Kind::ArrowFunction | Kind::FunctionExpression))
}

pub(super) fn is_const(node: P<Node>) -> bool {
    node.parent()
        .is_some_and(|n| n.flags().contains(NodeFlags::Const))
}

pub(super) fn unalias(checker: &mut Checker, symbol: P<Symbol>) -> P<Symbol> {
    if symbol.flags().contains(SymbolFlags::Alias) {
        checker.get_aliased_symbol(symbol)
    } else {
        symbol
    }
}
