// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Which construct a call names: a loader, a cast or a builtin, by its written callee.

use archkeel_facts::sections::SignalFact;
use archkeel_facts::vocab::Signal;
use archkeel_facts::ConstructFact;
use ruff_python_ast::{Expr, ExprCall};
use ruff_text_size::Ranged;

use super::super::aliases::builtin_construct;
use super::super::walk::Walk;
use crate::survey::binders::named_call;
use crate::survey::support::Construct;

impl Walk<'_> {
    pub(super) fn call(&mut self, expr: &Expr, call: &ExprCall) {
        let imported = self.imported_callable(expr, call);
        let span = (call.func.start().to_usize(), call.func.end().to_usize());
        if self.is_loader(call, imported) {
            self.consumed.insert(span);
            self.rows.signal(
                expr,
                "dynamic_import",
                "dynamic_import",
                SignalFact::DynamicImport(self.rows.call_data(&call.func, Signal::DynamicImport)),
            );
        }
        if self.is_cast(call, imported) {
            self.consumed.insert(span);
            self.rows.signal(
                expr,
                "cast_call",
                "cast",
                SignalFact::CastCall(self.rows.call_data(&call.func, Signal::CastCall)),
            );
        }
        let Some(builtin) = self
            .builtin_callee(call, imported)
            .filter(|construct| *construct != Construct::StringLiteralCompare)
        else {
            return;
        };
        self.consumed.insert(span);
        if matches!(
            builtin,
            Construct::Getattr | Construct::Setattr | Construct::Delattr
        ) {
            self.dunder_dict_argument(call);
        }
        self.builtin_site(expr, builtin);
    }

    fn builtin_site(&mut self, expr: &Expr, builtin: Construct) {
        match builtin {
            Construct::Vars => self.rows.record(
                expr,
                "vars_call",
                builtin.word(),
                ConstructFact::VarsCall(self.rows.data(builtin.word())),
            ),
            Construct::Getattr => self.rows.getattr(expr),
            Construct::Setattr => {
                self.rows.record(
                    expr,
                    "setattr_call",
                    builtin.word(),
                    ConstructFact::SetattrCall(self.rows.data(builtin.word())),
                );
            }
            Construct::Delattr => {
                self.rows.record(
                    expr,
                    "delattr_call",
                    builtin.word(),
                    ConstructFact::DelattrCall(self.rows.data(builtin.word())),
                );
            }
            Construct::Hasattr => self.rows.signal(
                expr,
                "hasattr_call",
                "hasattr",
                SignalFact::HasattrCall(self.rows.signal_data(Signal::HasattrCall, None)),
            ),
            Construct::Eval => self.rows.signal(
                expr,
                "eval_call",
                "eval",
                SignalFact::EvalCall(self.rows.signal_data(Signal::EvalCall, None)),
            ),
            Construct::Exec => self.rows.signal(
                expr,
                "exec_call",
                "exec",
                SignalFact::ExecCall(self.rows.signal_data(Signal::ExecCall, None)),
            ),
            _ => {}
        }
    }

    /// The construct of a callable that an import of this module binds and that is in sight here.
    pub(super) fn imported_callable(&self, expr: &Expr, call: &ExprCall) -> Option<Construct> {
        let Expr::Name(name) = &*call.func else {
            return None;
        };
        if self.binders.count(name.id.as_str()) != Some(1) {
            return None;
        }
        self.aliases
            .callable_names
            .iter()
            .find_map(|(id, construct, owner, body)| {
                let visible = owner == &self.rows.module.name
                    || owner == &self.rows.owner
                        && body.is_some_and(|body| body.contains(expr.start()));
                (id == name.id.as_str() && visible).then_some(*construct)
            })
    }

    pub(super) fn is_loader(&self, call: &ExprCall, imported: Option<Construct>) -> bool {
        let builtin_import = matches!(&*call.func, Expr::Name(name)
            if name.id.as_str() == "__import__" && self.binders.builtin_visible("__import__"));
        let module_import = matches!(&*call.func, Expr::Attribute(attr)
            if attr.attr.as_str() == "__import__"
                && matches!(&*attr.value, Expr::Name(base)
                    if self.calls.builtin_modules.contains(base.id.as_str())));
        builtin_import
            || imported == Some(Construct::DynamicImport)
            || module_import
            || named_call(
                &call.func,
                &self.calls.loaders,
                &self.calls.importlibs,
                "import_module",
            )
    }

    pub(super) fn is_cast(&self, call: &ExprCall, imported: Option<Construct>) -> bool {
        imported == Some(Construct::Cast)
            || named_call(
                &call.func,
                &self.calls.casts,
                &self.calls.typing_modules,
                "cast",
            )
    }

    /// The builtin function that the callee names: by its bare name, an import of it, or `builtins.`.
    pub(super) fn builtin_callee(
        &self,
        call: &ExprCall,
        imported: Option<Construct>,
    ) -> Option<Construct> {
        match &*call.func {
            Expr::Name(name) => imported.or_else(|| {
                self.binders
                    .builtin_visible(name.id.as_str())
                    .then(|| builtin_construct(name.id.as_str()))
                    .flatten()
            }),
            Expr::Attribute(attr) => match &*attr.value {
                Expr::Name(base) if self.calls.builtin_modules.contains(base.id.as_str()) => {
                    builtin_construct(attr.attr.as_str())
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// `getattr(x, '__dict__')` and its kin name the dict of an object by a written string.
    pub(super) fn dunder_dict_argument(&mut self, call: &ExprCall) {
        let Some(Expr::StringLiteral(name)) = call.arguments.args.get(1) else {
            return;
        };
        if name.value.to_str() != "__dict__" {
            return;
        }
        self.rows.dunder_dict(name);
    }
}
