// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read Python syntax with the pinned Ruff parser.

use archkeel_facts::vocab::ExceptionName;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::{Expr, ModModule, PythonVersion};
use ruff_python_parser::{
    parse_expression, parse_unchecked, LexicalErrorType, Mode, ParseError, ParseErrorType,
    ParseOptions,
};

use crate::source::Lines;

/// Why a Python source file has no tree.
#[derive(Debug)]
pub(crate) struct ParseFailure {
    pub exception: ExceptionName,
    pub line: usize,
    pub message: String,
}

/// Read a module with the newest grammar in the pinned parser.
pub(crate) fn parse(text: &str) -> Result<ModModule, ParseFailure> {
    let options = ParseOptions::from(Mode::Module).with_target_version(PythonVersion::latest());
    let parsed = parse_unchecked(text, options);
    if let Some(error) = parsed.errors().first() {
        return Err(ParseFailure {
            exception: exception(&error.error),
            line: Lines::new(text).line(error.location.start().to_usize()),
            message: error.error.to_string(),
        });
    }
    if let Some(error) = parsed.unsupported_syntax_errors().first() {
        return Err(ParseFailure {
            exception: ExceptionName::SyntaxError,
            line: Lines::new(text).line(error.range.start().to_usize()),
            message: error.to_string(),
        });
    }
    parsed
        .try_into_module()
        .map(|module| module.into_syntax())
        .ok_or_else(|| ParseFailure {
            exception: ExceptionName::SyntaxError,
            line: 1,
            message: "Ruff did not return a Python module".to_owned(),
        })
}

fn exception(error: &ParseErrorType) -> ExceptionName {
    match error {
        ParseErrorType::UnexpectedIndentation
        | ParseErrorType::Lexical(LexicalErrorType::IndentationError)
        | ParseErrorType::ExpectedToken {
            expected: TokenKind::Indent,
            ..
        } => ExceptionName::IndentationError,
        _ => ExceptionName::SyntaxError,
    }
}

/// Parse a string annotation for written loader forms.
pub(crate) fn expression(text: &str) -> Result<Expr, ParseError> {
    parse_expression(text.trim()).map(|parsed| *parsed.into_syntax().body)
}

/// The byte ranges of comments in a parsed source.
pub(crate) fn comments(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut lexer = ruff_python_parser::lexer::lex(text, Mode::Module);
    let mut found = Vec::new();
    loop {
        let kind = lexer.next_token();
        if kind == TokenKind::EndOfFile {
            return found;
        }
        if kind == TokenKind::Comment {
            let range = lexer.current_range();
            found.push(range.start().to_usize()..range.end().to_usize());
        }
    }
}

/// The byte ranges of the tokens of a source that carry code: no comment, no line break and no
/// indent (AD-1480).
pub(crate) fn code_tokens(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut lexer = ruff_python_parser::lexer::lex(text, Mode::Module);
    let mut found = Vec::new();
    loop {
        let kind = lexer.next_token();
        if kind == TokenKind::EndOfFile {
            return found;
        }
        let blank = matches!(
            kind,
            TokenKind::Comment
                | TokenKind::Newline
                | TokenKind::NonLogicalNewline
                | TokenKind::Indent
                | TokenKind::Dedent
        );
        if !blank {
            let range = lexer.current_range();
            found.push(range.start().to_usize()..range.end().to_usize());
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/parse_tests.rs"]
mod tests;
