// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Visible class operations remain independent of receiver approvals (AD-3941).

use ruff_python_ast::{Expr, Stmt};
use std::collections::HashSet;

use super::super::module_scopes::{owner, resolve, Resolved};
use super::state::{Binding, Uses};

impl Uses<'_, '_> {
    pub(super) fn receiver_threat(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Call(call) => match &*call.func {
                Expr::Attribute(access) => {
                    if reflective(&access.value) {
                        return true;
                    }
                    self.class_binding(&access.value).is_some_and(|key| {
                        self.instance_method(key, access.attr.as_str()).is_none()
                    })
                }
                Expr::Name(name) if matches!(name.id.as_str(), "setattr" | "delattr") => {
                    call.arguments.args.first().is_some_and(|target| {
                        reflective(target) || self.class_binding(target).is_some()
                    })
                }
                _ => false,
            },
            Expr::Attribute(access) => {
                if !access.ctx.is_load() && reflective(&access.value) {
                    return true;
                }
                let Some(key) = self.class_binding(&access.value) else {
                    return false;
                };
                !access.ctx.is_load()
                    || access.attr.as_str() == "__dict__"
                    || self.instance_method(key, access.attr.as_str()) == Some(true)
            }
            _ => false,
        }
    }

    fn class_binding(&self, value: &Expr) -> Option<(&str, &str)> {
        let mut root = value;
        while let Expr::Attribute(access) = root {
            root = &access.value;
        }
        let Expr::Name(name) = root else { return None };
        if owner(&self.scopes, name.id.as_str()) == Some(0)
            && self.scan.modules.contains(self.module.name.as_str())
        {
            return self.scan.class_key(&self.module.name, value);
        }
        if resolve(&self.scopes, name.id.as_str()) != Resolved::Imported {
            return None;
        }
        match (self.names.get(name.id.as_str())?.as_slice(), value) {
            ([Binding::Attribute(module, symbol)], Expr::Name(_)) => {
                self.scan.class_origin(module, symbol)
            }
            ([Binding::Module(module)], Expr::Attribute(access))
                if matches!(&*access.value, Expr::Name(_)) =>
            {
                self.scan.class_origin(module, access.attr.as_str())
            }
            _ => None,
        }
    }

    fn instance_method<'a>(&'a self, key: (&'a str, &'a str), name: &str) -> Option<bool> {
        let mut pending = vec![key];
        let mut seen = HashSet::new();
        let mut bound = None;
        while let Some(key) = pending.pop() {
            if !seen.insert(key) {
                continue;
            }
            let class = self.scan.classes.get(&key)?;
            for method in class
                .body
                .iter()
                .filter_map(Stmt::as_function_def_stmt)
                .filter(|m| m.name.as_str() == name)
            {
                let first = method.decorator_list.first().map(|d| &d.expression);
                let instance = !matches!(first, Some(Expr::Name(n)) if matches!(n.id.as_str(), "classmethod" | "staticmethod")
                    && self.scan.bounds[key.0].unbound(n.id.as_str()));
                bound = Some(bound.unwrap_or(false) || instance);
            }
            pending.extend(
                class
                    .bases()
                    .iter()
                    .filter_map(|base| self.scan.class_key(key.0, base)),
            );
        }
        bound
    }
}

#[test]
fn unindexed_subclasses_can_redirect_an_inherited_store() {
    use crate::survey::targets::tests::surveyed;
    let base = "class C:\n    def patch(self): self.x = 1\n";
    for definition in [
        "def make():\n    class D(C): x = prop\n    return D\nD = make()",
        "if enabled:\n    class D(C): x = prop",
        "D = type('D', (C,), {'x': prop})",
        "def make(base):\n    class D(base): x = prop\n    return D\nD = make(C)",
        "from random import Random\ndef make(Random):\n    class D(Random): x = prop\n    return D\nD = make(C)",
        "bases = (C,)\nD = type('D', bases, {'x': prop})",
    ] {
        let client = format!("from app.lib import C\nenabled = True\ndef redirect(obj, value): raise RuntimeError\nprop = property(fset=redirect)\n{definition}\nD().patch()\n");
        let found = surveyed(&[("src/app/lib.py", base), ("src/app/client.py", &client)]);
        assert!(
            found.unknowns.iter().any(|gap| {
                let data = gap.payload().data();
                data.file.as_deref() == Some("src/app/lib.py")
                    && data.line == Some(2)
                    && data
                        .runtime_site
                        .as_ref()
                        .is_some_and(|site| !site.receiver_write)
            }),
            "{definition}"
        );
    }
}

#[test]
fn a_receiver_review_does_not_change_storage_semantics() {
    use crate::survey::targets::tests::surveyed;
    for head in [
        "class C(metaclass=Meta):\n",
        "@decorator\nclass C:\n",
        "class C:\n    def __setattr__(self, k, v): pass\n",
        "class C:\n    @property\n    def x(self): return 1\n",
        "class C:\n    def f(self, v=(x := descriptor())): pass\n",
        "class C:\n    __slots__ = ('x',)\n",
    ] {
        let source = format!("{head}    def patch(self): self.x = 1\n");
        let survey = surveyed(&[
            ("src/app/lib.py", &source),
            ("src/app/use.py", "from app.lib import C\n"),
        ]);
        assert!(
            survey.unknowns.iter().any(|g| {
                let d = g.payload().data();
                d.file.as_deref() == Some("src/app/lib.py")
                    && d.line == Some(i64::try_from(source.lines().count()).unwrap())
                    && d.runtime_site.as_ref().is_some_and(|s| !s.receiver_write)
            }),
            "{head}"
        );
    }
}

fn reflective(value: &Expr) -> bool {
    match value {
        Expr::Call(call) => {
            call.arguments.args.len() == 1
                && matches!(&*call.func, Expr::Name(n) if n.id.as_str() == "type")
        }
        Expr::Attribute(access) => access.attr.as_str() == "__class__",
        _ => false,
    }
}

#[test]
fn the_premise_never_covers_a_visible_threat() {
    use crate::survey::targets::tests::surveyed;
    let class = "class Local:\n    def patch(self): self.x = 1\n    @classmethod\n    def make(cls): return cls()\n";
    for (operation, threat) in [
        ("C.patch(foreign)", true),
        ("send(C.patch)", true),
        ("C.x = descriptor", true),
        ("setattr(C, 'x', descriptor)", true),
        ("read(C.__dict__)", true),
        ("type(x).patch(y)", true),
        ("x.__class__.patch(y)", true),
        ("type(x).__name__", false),
        ("type(x) is C", false),
        ("type(x) == C", false),
        ("isinstance(x, C)", false),
        ("C.make()", false),
        ("C().patch()", false),
    ] {
        let caller = format!("from app.lib import Local as C\n{operation}\n");
        let survey = surveyed(&[("src/app/lib.py", class), ("src/app/client.py", &caller)]);
        let sites: Vec<_> = survey.unknowns.iter().map(|g| g.payload().data()).collect();
        assert!(
            sites
                .iter()
                .any(|d| d.file.as_deref() == Some("src/app/lib.py")
                    && d.line == Some(2)
                    && d.runtime_site.as_ref().is_some_and(|s| s.receiver_write)),
            "{operation}"
        );
        let count = sites
            .iter()
            .filter(|d| {
                d.file.as_deref() == Some("src/app/client.py")
                    && d.line == Some(2)
                    && d.runtime_site.as_ref().is_some_and(|s| !s.receiver_write)
                    && d.reason
                        .as_ref()
                        .is_some_and(|r| r.contains("bypass instance ownership"))
            })
            .count();
        assert_eq!(count, usize::from(threat), "{operation}");
    }
}
