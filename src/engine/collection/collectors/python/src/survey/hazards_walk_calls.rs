// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The call forms that the walk proves to read one name, to import one literal package for its
//! resources, or to probe one literal top-level name: no import-system site (AD-530, AD-2231).

use ruff_python_ast::{CmpOp, Expr, ExprCall, ExprCompare};

use super::super::super::hazards_names::{
    first_hazard, hazard, DYNAMIC, FILES, FIND_SPEC, RESOURCE_ANCHOR, TROJAN_HORSE_STRINGS,
};
use super::super::super::literal::{member, Loader};
use super::super::super::module_scopes;
use super::super::comprehension;
use super::state::Walk;

impl Walk<'_> {
    /// `getattr(name, "attr")` and `getattr(name, "attr", default)` with a literal attribute that
    /// is no trojan horse string read the one attribute `name.attr` (AD-530). Other forms: as before.
    /// The walk visits the default value when this returns true.
    pub(super) fn literal_getattr(&mut self, call: &ExprCall) -> bool {
        let args = &call.arguments.args;
        let named = matches!(&*call.func, Expr::Name(f) if f.id.as_str() == "getattr");
        let (Some(Expr::Name(root)), Some(attribute)) = (args.first(), args.get(1)) else {
            return false;
        };
        if !named
            || !(2..=3).contains(&args.len())
            || !call.arguments.keywords.is_empty()
            || self.local("getattr")
            || self.getattr_bound
            || self.bound.contains_key("getattr")
        {
            return false;
        }
        let loader = Loader::ALL
            .into_iter()
            .find(|loader| self.loader_module(root.id.as_str(), *loader));
        let Expr::StringLiteral(attr) = attribute else {
            if let Some(loader) = loader {
                let qualified = format!("{}.{}", loader.module(), loader.member());
                self.push(DYNAMIC, &qualified, call);
            }
            return false;
        };
        let attribute = attr.value.to_str();
        let named_loader = loader.is_some_and(|loader| attribute == loader.member());
        if !named_loader
            && (TROJAN_HORSE_STRINGS.contains(&attribute) || comprehension::reflective(attribute))
        {
            return false;
        }
        let id = root.id.as_str();
        if !self.local(id) {
            let first = |origin: String| first_hazard(origin, &[attr.value.to_str()]);
            if let Some((kind, name)) = self.origins(id).into_iter().find_map(first) {
                self.push(kind, &name, call);
            }
        }
        true
    }

    /// The callee is a name that only an import of `origin` binds, and no scanned root shadows
    /// `importlib`. The literal loaders of AD-472 use the same binding proof.
    fn proven(&self, function: &Expr, origin: &str) -> bool {
        let Expr::Name(name) = function else {
            return false;
        };
        self.proof.enabled
            && !self.proof.shadowed_importlib
            && module_scopes::imports(&self.loader_scopes, name.id.as_str(), origin)
    }

    /// The one literal argument of a call with no keyword, as an absolute module name.
    fn literal_name(call: &ExprCall) -> Option<String> {
        let [argument] = &*call.arguments.args else {
            return None;
        };
        call.arguments
            .keywords
            .is_empty()
            .then(|| member(argument))?
    }

    /// Push the import edge of `files("a.b")` and return true. The call imports `a.b` as
    /// `import_module("a.b")` does and returns a resource reader, not the module (AD-2231). An
    /// anchor that is a hazard name keeps the site of a written import of that name.
    pub(super) fn anchor(&mut self, expr: &Expr, call: &ExprCall) -> bool {
        let Some(anchor) = self
            .proven(&call.func, FILES)
            .then(|| Self::literal_name(call))
            .flatten()
        else {
            return false;
        };
        self.push(RESOURCE_ANCHOR, &anchor, expr);
        if let Some(kind) = hazard(&anchor) {
            self.push(kind, &anchor, expr);
        }
        true
    }

    /// `find_spec("name") is None` or `is not None` with a literal top-level name. The probe
    /// imports no module, and the spec does not leave the identity test (AD-2231). A dotted name
    /// imports its parent package, so it stays a site.
    pub(super) fn availability_probe(&self, compare: &ExprCompare) -> bool {
        let ([op], [left, right]) = (&*compare.ops, &*compare.operands) else {
            return false;
        };
        let call = match (left, right) {
            (Expr::Call(call), Expr::NoneLiteral(_)) | (Expr::NoneLiteral(_), Expr::Call(call)) => {
                call
            }
            _ => return false,
        };
        matches!(op, CmpOp::Is | CmpOp::IsNot)
            && self.proven(&call.func, FIND_SPEC)
            && Self::literal_name(call).is_some_and(|name| !name.contains('.'))
    }
}
