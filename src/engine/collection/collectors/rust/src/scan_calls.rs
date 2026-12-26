// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Call syntax and the lexical bindings that can hide a module function.

use std::collections::BTreeSet;

use proc_macro2::{Span, TokenStream};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, ImplItem, Item, PathArguments};

use super::gates::{exact_path, inert, kind_of, module_inert, test_call_inert};
use crate::attrs::{item_attributes, scoped_nodes, statement_attributes, Scope};
use crate::definitions::{Call, CallSyntax, Calls, Closure, SelfKind, SelfMethod};
use crate::site::{Site, MAX_CALL_LINE_BYTES};
use crate::tokens::{plain, written_calls, TokenCallForm};

pub(super) fn read(lines: &[&str], filter: Scope<'_>, file: &syn::File) -> Calls {
    let mut reader = Reader {
        lines,
        filter,
        scope: Vec::new(),
        gated: !module_inert(&file.attrs, filter.code_index),
        out: Calls::default(),
    };
    reader.items(&file.items);
    reader.out
}

struct Reader<'a, 'text> {
    lines: &'a [&'text str],
    filter: Scope<'a>,
    scope: Vec<String>,
    gated: bool,
    out: Calls,
}

impl Reader<'_, '_> {
    fn items(&mut self, items: &[Item]) {
        for item in items {
            self.item(item);
        }
    }

    fn item(&mut self, item: &Item) {
        let attrs = item_attributes(item);
        if self.filter.excludes(attrs) {
            return;
        }
        if let Item::Mod(module) = item {
            return self.module(module);
        }
        if matches!(item, Item::Impl(item) if self.inherent(item)) {
            return;
        }
        let mut body = Body {
            filter: self.filter,
            gated: self.gated || !test_call_inert(attrs, self.filter.code_index),
            ..Body::default()
        };
        match item {
            Item::Fn(function) => {
                let name = plain(&function.sig.ident);
                if !body.gated {
                    self.out.functions.insert((self.scope.clone(), name));
                }
                body.caller = Some(Caller::Named(function.sig.ident.clone()));
                body.visit_item_fn(function);
            }
            Item::Impl(_) | Item::Trait(_) if self.filter.code_index => {
                visit::visit_item(&mut body, item);
            }
            _ => body.visit_item(item),
        };
        self.emit(&body, None);
    }

    fn inherent(&mut self, item: &syn::ItemImpl) -> bool {
        if self.gated
            || item.trait_.is_some()
            || item.generics.where_clause.is_some()
            || !item.generics.params.is_empty()
            || item
                .items
                .iter()
                .any(|member| !matches!(member, ImplItem::Fn(_) | ImplItem::Const(_)))
        {
            return false;
        }
        let Some(path) = exact_path(item) else {
            return false;
        };
        let [ty] = path.as_slice() else {
            return false;
        };
        for member in &item.items {
            let mut body = Body {
                filter: self.filter,
                impl_member: true,
                ..Body::default()
            };
            body.visit_impl_item(member);
            let context = match member {
                ImplItem::Fn(method) if !body.gated && !body.local_items => {
                    method_kind(method).map(|kind| (ty.as_str(), method, kind, item))
                }
                _ => None,
            };
            self.emit(&body, context);
        }
        true
    }

    fn emit(
        &mut self,
        body: &Body<'_, '_>,
        inherent: Option<(&str, &syn::ImplItemFn, SelfKind, &syn::ItemImpl)>,
    ) {
        for block in &body.trait_impls {
            super::define::trait_bodies(
                block,
                &self.scope,
                self.lines,
                self.filter,
                &mut self.out.trait_bodies,
            );
        }
        for (parent, span, is_async) in &body.closures {
            self.out.closures.push(Closure {
                parent: parent.anchor(self.lines),
                anchor: Caller::Closure(*span).anchor(self.lines),
                is_async: *is_async,
            });
        }
        let impl_reason = body
            .impl_member
            .then_some("The call is in a nested callable or item");
        for site in &body.sites {
            let self_method = inherent.and_then(|(ty, source, kind, item)| {
                let arity = site.self_arity()?;
                let target = same_receiver(item, &site.expression, kind, arity)?;
                Some(SelfMethod {
                    type_name: ty.to_owned(),
                    source: Site::preview(self.lines, source.sig.ident.span()),
                    target: Site::preview(self.lines, target.sig.ident.span()),
                })
            });
            let reason = if self_method.is_some() {
                None
            } else {
                site.reason
                    .or(impl_reason)
                    .or_else(|| body.limit(body.caller.is_some(), &site.path))
            };
            let (anchor, callee) = site.locations(self.lines);
            let sites = if site.in_macro {
                &mut self.out.in_macros
            } else {
                &mut self.out.sites
            };
            sites.push(Call {
                scope: self.scope.clone(),
                owner: site.caller.as_ref().map(|caller| caller.anchor(self.lines)),
                path: site.path.clone(),
                expression: site.expression.clone(),
                site: anchor,
                end_column: i64::try_from(site.span.end().column).unwrap_or(i64::MAX),
                callee,
                reason,
                self_method,
                syntax: site.syntax.clone(),
            });
        }
    }

    fn module(&mut self, module: &syn::ItemMod) {
        let Some((_, items)) = &module.content else {
            return;
        };
        let outer = self.gated;
        self.gated |= !module_inert(&module.attrs, self.filter.code_index);
        self.scope.push(plain(&module.ident));
        self.items(items);
        self.scope.pop();
        self.gated = outer;
    }
}

fn method_kind(method: &syn::ImplItemFn) -> Option<SelfKind> {
    if !inert(&method.attrs)
        || !method.sig.generics.params.is_empty()
        || method.sig.generics.where_clause.is_some()
    {
        return None;
    }
    kind_of(&method.sig)
}

fn same_receiver<'a>(
    item: &'a syn::ItemImpl,
    name: &str,
    kind: SelfKind,
    arity: usize,
) -> Option<&'a syn::ImplItemFn> {
    let mut candidates = item.items.iter().filter_map(|member| match member {
        ImplItem::Fn(method) if method.sig.ident == name => Some(method),
        _ => None,
    });
    let method = candidates.next()?;
    // A match at the exact receiver step wins before further borrowing or dereferencing.
    (candidates.next().is_none()
        && method_kind(method) == Some(kind)
        && method.sig.inputs.len().saturating_sub(1) == arity)
        .then_some(method)
}

fn plain_self(expr: &Expr) -> bool {
    matches!(expr, Expr::Path(path) if path.attrs.is_empty()
        && path.qself.is_none() && path.path.is_ident("self"))
}

#[derive(Clone)]
enum Caller {
    Named(syn::Ident),
    Closure(Span),
}

impl Caller {
    fn anchor(&self, lines: &[&str]) -> (String, Site) {
        match self {
            Self::Named(name) => (plain(name), Site::preview(lines, name.span())),
            Self::Closure(span) => {
                let site = Site::preview(lines, *span);
                (format!("<closure@{}:{}>", site.line, site.column), site)
            }
        }
    }
}

struct Written {
    caller: Option<Caller>,
    span: Span,
    callee: Option<Span>,
    expression: String,
    path: Vec<String>,
    reason: Option<&'static str>,
    syntax: CallSyntax,
    in_macro: bool,
}

impl Written {
    /// The number of arguments of a method call on `self`.
    fn self_arity(&self) -> Option<usize> {
        match self.syntax {
            CallSyntax::Method(arity) => arity,
            CallSyntax::Function | CallSyntax::Macro(_) => None,
        }
    }
    fn locations(&self, lines: &[&str]) -> (Site, Option<Site>) {
        let mut anchor = Site::preview(lines, self.span);
        let callee = self
            .callee
            .filter(|span| span.byte_range().len() <= MAX_CALL_LINE_BYTES)
            .and_then(Site::exact);
        let line = self.span.start().line.saturating_sub(1);
        if let (Some(callee), Some(raw)) = (
            callee,
            lines
                .get(line)
                .filter(|line| line.len() <= MAX_CALL_LINE_BYTES),
        ) {
            anchor.excerpt = (*raw).to_owned();
            return (anchor, Some(callee));
        }
        (anchor, None)
    }
}

#[derive(Default)]
struct Body<'a, 'ast> {
    caller: Option<Caller>,
    trait_impls: Vec<&'ast syn::ItemImpl>,
    closures: Vec<(Caller, Span, bool)>,
    sites: Vec<Written>,
    names: BTreeSet<String>,
    local_items: bool,
    impl_member: bool,
    gated: bool,
    deferred: bool,
    filter: Scope<'a>,
}

impl Body<'_, '_> {
    fn excludes(&mut self, attrs: &[syn::Attribute]) -> bool {
        let excluded = self.filter.excludes(attrs);
        // A direct-call witness must replay from source alone, without Cargo's feature proof.
        self.gated |= excluded && !self.filter.without_features().excludes(attrs);
        excluded
    }

    fn limit(&self, has_owner: bool, path: &[String]) -> Option<&'static str> {
        if self.gated {
            return Some("An attribute can remove or change the call");
        }
        if !has_owner {
            return Some("The call is outside a module function");
        }
        if path.first().is_some_and(|name| {
            !matches!(name.as_str(), "crate" | "self" | "super")
                && (self.local_items || self.names.contains(name))
        }) {
            return Some("A lexical binding can hide the function");
        }
        None
    }

    fn site(
        &mut self,
        (span, callee): (Span, Option<Span>),
        expression: String,
        path: Vec<String>,
        reason: Option<&'static str>,
        syntax: CallSyntax,
    ) {
        let deferred = self
            .deferred
            .then_some("The call is in a nested callable or item");
        self.sites.push(Written {
            caller: self.caller.clone(),
            span,
            callee,
            expression,
            path,
            reason: reason.or(deferred),
            syntax,
            in_macro: false,
        });
    }
}

impl Body<'_, '_> {
    /// Navigation reads expanded calls from the analyzer. A check reads the calls as written.
    fn token_calls(&mut self, tokens: TokenStream) {
        if self.filter.code_index {
            return;
        }
        let mut found = Vec::new();
        written_calls(tokens, 0, &mut found);
        self.sites.extend(found.into_iter().map(|call| Written {
            caller: self.caller.clone(),
            span: call.span,
            callee: None,
            expression: call.names.join("::"),
            reason: Some("A macro receives the tokens of the call"),
            syntax: match call.form {
                TokenCallForm::Path => CallSyntax::Function,
                TokenCallForm::Method => CallSyntax::Method(None),
                TokenCallForm::Macro => CallSyntax::Macro(call.names.last().cloned()),
            },
            path: call.names,
            in_macro: true,
        }));
    }
}

impl<'ast> Visit<'ast> for Body<'_, 'ast> {
    scoped_nodes!(excludes);

    fn visit_foreign_item(&mut self, item: &'ast syn::ForeignItem) {
        if !self.excludes(crate::attrs::foreign_attributes(item)) {
            visit::visit_foreign_item(self, item);
        }
    }

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        if item.trait_.is_some() {
            self.trait_impls.push(item);
        }
        visit::visit_item_impl(self, item);
    }

    fn visit_impl_item(&mut self, item: &'ast ImplItem) {
        if !self.excludes(crate::attrs::impl_item_attributes(item)) {
            let enclosing = self.caller.take();
            if let ImplItem::Fn(method) = item {
                // A local impl owns its calls. The deferred flag still limits verification.
                self.caller = self
                    .filter
                    .code_index
                    .then(|| Caller::Named(method.sig.ident.clone()));
            }
            visit::visit_impl_item(self, item);
            self.caller = enclosing;
        }
    }

    fn visit_trait_item(&mut self, item: &'ast syn::TraitItem) {
        if !self.excludes(crate::attrs::trait_item_attributes(item)) {
            let enclosing = self.caller.take();
            if let syn::TraitItem::Fn(method) = item {
                self.caller = (self.filter.code_index && !self.deferred)
                    .then(|| Caller::Named(method.sig.ident.clone()));
            }
            visit::visit_trait_item(self, item);
            self.caller = enclosing;
        }
    }

    fn visit_attribute(&mut self, attr: &'ast syn::Attribute) {
        self.gated |= !test_call_inert(std::slice::from_ref(attr), self.filter.code_index);
    }

    fn visit_pat_ident(&mut self, pat: &'ast syn::PatIdent) {
        self.names.insert(plain(&pat.ident));
        visit::visit_pat_ident(self, pat);
    }

    fn visit_type_param(&mut self, param: &'ast syn::TypeParam) {
        self.names.insert(plain(&param.ident));
        visit::visit_type_param(self, param);
    }

    fn visit_const_param(&mut self, param: &'ast syn::ConstParam) {
        self.names.insert(plain(&param.ident));
        visit::visit_const_param(self, param);
    }

    fn visit_item(&mut self, item: &'ast Item) {
        if self.excludes(item_attributes(item)) {
            return;
        }
        self.local_items = true;
        let caller = self.caller.take();
        let prior = std::mem::replace(&mut self.deferred, true);
        visit::visit_item(self, item);
        self.caller = caller;
        self.deferred = prior;
    }

    fn visit_stmt(&mut self, stmt: &'ast syn::Stmt) {
        if self.excludes(statement_attributes(stmt)) {
            return;
        }
        self.local_items |= matches!(stmt, syn::Stmt::Macro(_));
        visit::visit_stmt(self, stmt);
    }

    fn visit_expr_closure(&mut self, expr: &'ast syn::ExprClosure) {
        let caller = self.caller.take();
        if let Some(parent) = caller.as_ref().filter(|_| self.filter.code_index) {
            let span = expr.span();
            self.closures
                .push((parent.clone(), span, expr.asyncness.is_some()));
            self.caller = Some(Caller::Closure(span));
        }
        let prior = std::mem::replace(&mut self.deferred, true);
        visit::visit_expr_closure(self, expr);
        self.caller = caller;
        self.deferred = prior;
    }

    fn visit_expr_async(&mut self, expr: &'ast syn::ExprAsync) {
        let caller = self.caller.take();
        let prior = std::mem::replace(&mut self.deferred, true);
        visit::visit_expr_async(self, expr);
        self.caller = caller;
        self.deferred = prior;
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        let callee = match call.func.as_ref() {
            Expr::Path(path)
                if path.qself.is_none()
                    && path.path.leading_colon.is_none()
                    && path
                        .path
                        .segments
                        .iter()
                        .all(|s| matches!(s.arguments, PathArguments::None)) =>
            {
                let names: Vec<_> = path.path.segments.iter().map(|s| plain(&s.ident)).collect();
                (names.join("::"), names, None)
            }
            _ => (
                "<call>".to_owned(),
                Vec::new(),
                Some("The callee is not a simple function path"),
            ),
        };
        self.site(
            (
                call.paren_token.span.join(),
                call.func.span().join(call.paren_token.span.open()),
            ),
            callee.0,
            callee.1,
            callee.2,
            CallSyntax::Function,
        );
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let is_self = !self.deferred && call.turbofish.is_none() && plain_self(&call.receiver);
        self.site(
            (
                call.method.span(),
                call.receiver.span().join(call.method.span()),
            ),
            plain(&call.method),
            Vec::new(),
            Some("Method dispatch is outside local function resolution"),
            CallSyntax::Method(is_self.then_some(call.args.len())),
        );
        visit::visit_expr_method_call(self, call);
    }

    fn visit_item_macro(&mut self, item: &'ast syn::ItemMacro) {
        if item.ident.is_none() {
            visit::visit_item_macro(self, item);
        } else {
            self.token_calls(item.mac.tokens.clone());
        }
    }

    fn visit_macro(&mut self, call: &'ast syn::Macro) {
        let path: Vec<_> = call.path.segments.iter().map(|s| plain(&s.ident)).collect();
        self.site(
            (call.delimiter.span().join(), None),
            format!("{}!", path.join("::")),
            Vec::new(),
            Some("Macro expansion can contain calls that are not read"),
            CallSyntax::Macro(call.path.get_ident().map(plain)),
        );
        self.token_calls(call.tokens.clone());
    }
}
