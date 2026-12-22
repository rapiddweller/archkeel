//! The written callers of one name, from the syntax of one file. Nothing is resolved.
//! It is no part of the scan: the facts of a collection stay as they are.

use proc_macro2::{TokenStream, TokenTree};
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::token::{Comma, Paren};
use syn::visit_mut::{self, VisitMut};
use syn::{Block, Expr, ExprBlock, ExprCall, Macro, PathArguments, Stmt};

use crate::attrs::Scope;

/// Line and function of each call, also through `use ... as` in the same file, and lines of the
/// unread macros that write the name. A call is a candidate, and no call proves no absence.
pub(crate) type Callers = (Vec<(i64, String)>, Vec<i64>);

/// Macros whose arguments never run, so a call written there is no call.
const NEVER_RUN: [&str; 2] = ["cfg", "stringify"];

pub(crate) fn written(text: &str, name: &str) -> Result<Callers, String> {
    if crate::nesting::too_deep(text) {
        return Err("Rust call source exceeds the syntax nesting limit".to_owned());
    }
    let mut file = super::parse(text)?;
    let mut expand = Expand {
        name,
        open: Vec::new(),
        renamed: Vec::new(),
    };
    expand.visit_file_mut(&mut file);
    let lines: Vec<&str> = text.split('\n').collect();
    let calls = super::calls::read(&lines, Scope::new(false, true, None), &file);
    let found = calls
        .sites
        .iter()
        .filter(|call| match call.path.as_slice() {
            [] => call.expression == name,
            // Only a bare path can use the name of a `use`.
            [only] => only == name || expand.renamed.contains(only),
            [.., last] => last == name,
        })
        .map(|call| {
            let mut owner = call.owner.as_ref();
            // A closure owns its calls. Report the function around it.
            while let Some(closure) = calls.closures.iter().find(|c| Some(&c.anchor) == owner) {
                owner = Some(&closure.parent);
            }
            let owner = owner.map_or_else(|| "<module>".to_owned(), |o| o.0.clone());
            (call.site.line, owner)
        })
        .collect();
    Ok((found, expand.open))
}

fn never_runs(mac: &Macro) -> bool {
    mac.path
        .segments
        .last()
        .is_some_and(|last| NEVER_RUN.iter().any(|name| last.ident == name))
}

/// The arguments of a macro as statements: a list of expressions, or else the body of a block.
fn arguments(mac: &Macro) -> Option<Vec<Stmt>> {
    if never_runs(mac) {
        return None;
    }
    match Punctuated::<Expr, Comma>::parse_terminated.parse2(mac.tokens.clone()) {
        Ok(list) => Some(
            list.into_iter()
                .map(|expr| Stmt::Expr(expr, Some(Default::default())))
                .collect(),
        ),
        Err(_) => Block::parse_within.parse2(mac.tokens.clone()).ok(),
    }
}

fn block(attrs: Vec<syn::Attribute>, stmts: Vec<Stmt>) -> Expr {
    Expr::Block(ExprBlock {
        attrs,
        label: None,
        block: Block {
            brace_token: Default::default(),
            stmts,
        },
    })
}

/// True when a token of the macro is the identifier `name`. Text in a string does not count.
fn writes(tokens: TokenStream, name: &str) -> bool {
    tokens.into_iter().any(|token| match token {
        TokenTree::Ident(ident) => ident == name,
        TokenTree::Group(group) => writes(group.stream(), name),
        _ => false,
    })
}

/// Put the arguments of each readable macro in its place, so that the call reader sees them.
struct Expand<'a> {
    name: &'a str,
    open: Vec<i64>,
    renamed: Vec<String>,
}

impl VisitMut for Expand<'_> {
    fn visit_use_rename_mut(&mut self, rename: &mut syn::UseRename) {
        if rename.ident == self.name {
            self.renamed.push(rename.rename.to_string());
        }
    }

    // The scan's call reader names a plain path only, so give it one.
    fn visit_expr_call_mut(&mut self, call: &mut ExprCall) {
        visit_mut::visit_expr_call_mut(self, call);
        let Expr::Path(callee) = call.func.as_mut() else {
            return;
        };
        let qualified = callee.qself.is_some() || callee.path.leading_colon.is_some();
        let named = callee
            .path
            .segments
            .last()
            .is_some_and(|last| last.ident == self.name);
        // A qualified path never uses the name of a `use`, so it must write the name itself.
        if qualified && !named {
            return;
        }
        callee.qself = None;
        callee.path.leading_colon = None;
        for segment in &mut callee.path.segments {
            segment.arguments = PathArguments::None;
        }
        // The call reader takes the line of the `(`. A long turbofish puts it below the name.
        if let Some(last) = callee.path.segments.last() {
            call.paren_token = Paren(last.ident.span());
        }
    }

    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        if let Expr::Macro(found) = expr {
            if let Some(stmts) = arguments(&found.mac) {
                *expr = block(std::mem::take(&mut found.attrs), stmts);
            }
        }
        visit_mut::visit_expr_mut(self, expr);
    }

    fn visit_stmt_mut(&mut self, stmt: &mut Stmt) {
        if let Stmt::Macro(found) = stmt {
            if let Some(stmts) = arguments(&found.mac) {
                let expr = block(std::mem::take(&mut found.attrs), stmts);
                *stmt = Stmt::Expr(expr, found.semi_token);
            }
        }
        visit_mut::visit_stmt_mut(self, stmt);
    }

    // Only a macro that stayed in place reaches this: a definition, or arguments of another shape.
    fn visit_macro_mut(&mut self, mac: &mut Macro) {
        if never_runs(mac) {
            return;
        }
        if writes(mac.tokens.clone(), self.name) {
            self.open
                .push(i64::try_from(mac.span().start().line).unwrap_or(i64::MAX));
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/written_callers_tests.rs"]
mod tests;
