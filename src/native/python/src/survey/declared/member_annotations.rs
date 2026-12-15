// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolve annotation syntax against the module index and library integrity evidence.

use super::member_index::{Context, ModuleBinding, TypeRef};
use ruff_python_ast::Expr;
use std::collections::HashSet;

const MAPPING_OWNERS: [&str; 5] = [
    "Mapping",
    "collections.abc",
    "_collections_abc",
    "abc",
    "ABCMeta",
];

impl Context<'_> {
    pub(super) fn annotation(
        &self,
        expr: &Expr,
        module: &str,
        hidden: &HashSet<String>,
    ) -> Result<TypeRef, &'static str> {
        if let Expr::Subscript(sub) = expr {
            let head = self.annotation(&sub.value, module, hidden)?;
            let mapping = |owner| match sub.slice.as_tuple_expr().map(|t| t.elts.as_slice()) {
                Some([_, value]) => Ok(TypeRef::Mapping {
                    owner,
                    value: self.annotation(value, module, hidden).ok().map(Box::new),
                }),
                _ => Err("mapping annotation lacks a key and value pair"),
            };
            let kind = match head {
                TypeRef::Builtin("dict") => return mapping("builtins.dict".to_owned()),
                TypeRef::Builtin(kind @ ("tuple" | "list" | "set" | "frozenset")) => kind,
                TypeRef::External(name) => match name.rsplit_once('.') {
                    Some((
                        module @ ("typing" | "collections.abc"),
                        class @ ("Mapping" | "MutableMapping"),
                    )) => {
                        MAPPING_OWNERS
                            .into_iter()
                            .chain([module, class])
                            .all(|dep| self.writes.intact(dep))
                            .then_some(())
                            .ok_or("mapping library integrity is not proven")?;
                        return mapping(name);
                    }
                    Some(("typing" | "collections.abc", "Sequence")) => "Sequence",
                    Some(("typing" | "collections.abc", "Iterable")) => "Iterable",
                    _ => return Err("unsupported external container annotation"),
                },
                _ => return Err("unsupported container annotation"),
            };
            // `list[Any]` still identifies list operations, but not operations on an item.
            let element =
                container_element_expr(kind, &sub.slice).ok_or("no uniform element type")?;
            return Ok(TypeRef::Container {
                kind,
                elem: self.annotation(element, module, hidden).ok().map(Box::new),
            });
        }
        self.named_annotation(expr, module, hidden)
            .ok_or("annotation has no unique concrete type binding")
    }

    fn named_annotation(
        &self,
        expr: &Expr,
        module: &str,
        hidden: &HashSet<String>,
    ) -> Option<TypeRef> {
        // A quoted forward reference is text, not a proven binding.
        let name = qualified_name(expr)?;
        let (head, tail) = name
            .split_once('.')
            .map_or((name.as_str(), None), |(h, t)| (h, Some(t)));
        if hidden.contains(head) {
            return None;
        }
        if let Some(tail) = tail {
            return match self.module_bindings.get(module)?.get(head)? {
                ModuleBinding::LocalModule(owner) => {
                    let full = format!("{owner}.{tail}");
                    let (owner, key) = full.rsplit_once('.')?;
                    let (target, sym) = self.resolve(key, owner, &HashSet::new())?;
                    sym.class.then_some(TypeRef::Named(target))
                }
                ModuleBinding::ExternalModule(owner) => external_type(format!("{owner}.{tail}")),
                ModuleBinding::ExternalSymbol(_) => None,
            };
        }
        if let Some((target, sym)) = self.resolve(head, module, hidden) {
            return sym.class.then_some(TypeRef::Named(target));
        }
        if let Some(kind) = self.builtin(module, head) {
            return Some(TypeRef::Builtin(kind));
        }
        match self.module_bindings.get(module)?.get(head)? {
            ModuleBinding::ExternalSymbol(ext) => external_type(ext.clone()),
            _ => None,
        }
    }
}

fn external_type(name: String) -> Option<TypeRef> {
    (!matches!(name.as_str(), "typing.Any" | "typing_extensions.Any"))
        .then_some(TypeRef::External(name))
}

fn qualified_name(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Name(name) => Some(name.id.to_string()),
        Expr::Attribute(attr) => {
            let mut prefix = qualified_name(&attr.value)?;
            prefix.push('.');
            prefix.push_str(attr.attr.as_str());
            Some(prefix)
        }
        _ => None,
    }
}

fn container_element_expr<'a>(kind: &'static str, slice: &'a Expr) -> Option<&'a Expr> {
    if kind != "tuple" {
        return Some(slice);
    }
    match slice.as_tuple_expr()?.elts.as_slice() {
        [elem, Expr::EllipsisLiteral(_)] => Some(elem),
        _ => None,
    }
}
