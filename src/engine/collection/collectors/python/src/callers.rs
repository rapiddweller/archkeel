//! The written callers of one name, from the syntax of one file. Nothing is resolved.
//! It is no part of the survey: the facts of a collection stay as they are.

use archkeel_facts::pyminor::PyMinor;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, Stmt};
use ruff_text_size::Ranged;

/// Line and function of each call. A call is a candidate, and no call proves no absence.
pub(crate) fn written(text: &str, name: &str) -> Result<Vec<(i64, String)>, String> {
    // As the survey reads it: without a byte order mark. The text is UTF-8 already.
    let text = crate::source::decode(text.as_bytes()).unwrap_or(text);
    let text = crate::source::newlines(text);
    let tree = crate::parse::parse(&text, PyMinor::Py314)
        .map_err(|failure| format!("line {}: {}", failure.line, failure.message))?;
    // Read the aliases first: an import can stand below a function that uses it.
    let mut aliases = Aliases {
        name,
        found: Vec::new(),
    };
    aliases.visit_body(&tree.body);
    let mut calls = Calls {
        name,
        aliases: aliases.found,
        breaks: text.match_indices('\n').map(|(at, _)| at).collect(),
        owner: Vec::new(),
        found: Vec::new(),
    };
    calls.visit_body(&tree.body);
    Ok(calls.found)
}

/// The names that `from ... import name as other` binds in one file.
struct Aliases<'n> {
    name: &'n str,
    found: Vec<String>,
}

impl<'a> Visitor<'a> for Aliases<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::ImportFrom(import) = stmt {
            self.found.extend(
                import
                    .names
                    .iter()
                    .filter(|alias| alias.name.as_str() == self.name)
                    .filter_map(|alias| alias.asname.as_ref())
                    .map(|other| other.as_str().to_owned()),
            );
        }
        visitor::walk_stmt(self, stmt);
    }
}

struct Calls<'n> {
    name: &'n str,
    aliases: Vec<String>,
    /// The offset of each line break.
    breaks: Vec<usize>,
    owner: Vec<String>,
    found: Vec<(i64, String)>,
}

impl<'a> Visitor<'a> for Calls<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let function = match stmt {
            Stmt::FunctionDef(node) => Some(node.name.as_str().to_owned()),
            _ => None,
        };
        let inside = function.is_some();
        self.owner.extend(function);
        visitor::walk_stmt(self, stmt);
        if inside {
            self.owner.pop();
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Call(call) = expr {
            // Where the name starts: a chain starts its call lines earlier.
            let written = match &*call.func {
                Expr::Name(callee) => {
                    let named = callee.id.as_str();
                    (named == self.name || self.aliases.iter().any(|other| other == named))
                        .then(|| callee.start())
                }
                Expr::Attribute(callee) => {
                    (callee.attr.as_str() == self.name).then(|| callee.attr.start())
                }
                _ => None,
            };
            if let Some(start) = written {
                let start = start.to_usize();
                let line = self.breaks.partition_point(|at| *at < start) + 1;
                let owner = self
                    .owner
                    .last()
                    .map_or_else(|| "<module>".to_owned(), Clone::clone);
                self.found
                    .push((i64::try_from(line).unwrap_or(i64::MAX), owner));
            }
        }
        visitor::walk_expr(self, expr);
    }
}

#[cfg(test)]
#[path = "../tests/unit/written_callers_tests.rs"]
mod tests;
