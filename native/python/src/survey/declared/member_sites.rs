// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Deterministic attribute-access and receiver-type resolution for Python call and reference sites.
//!
//! Only statically certain receivers (plain classes, non-`TYPE_CHECKING` imports, class/method
//! annotations, proven constructor calls, sole local bindings, and proven builtin literals) yield
//! resolved targets. Unproven receivers emit `Status::Unresolved` honestly.

use std::collections::HashSet;

use ruff_python_ast::{Expr, ExprAttribute};
use ruff_text_size::{Ranged, TextSize};

use super::member_index::{builtin_type_name, container_kind, ModuleBinding, TypeRef};
use super::member_scope::{AttributeUses, Context, LocalBindings};

/// Resolve deterministic member accesses and method calls within one function source.
pub(super) struct MemberResolver<'a> {
    pub context: &'a Context,
    pub module: &'a str,
    pub enclosing_class: Option<&'a str>,
    pub hidden: &'a HashSet<String>,
    pub annotation_hidden: &'a HashSet<String>,
    pub bindings: &'a LocalBindings<'a>,
    pub attr_uses: &'a AttributeUses<'a>,
}

/// Target provenance of a deterministically resolved Python attribute access.
pub(super) enum ResolvedAttr {
    Local(String),
    NonLocal(String),
}

impl ResolvedAttr {
    pub(super) fn into_target(self) -> String {
        match self {
            Self::Local(target) | Self::NonLocal(target) => target,
        }
    }
}

enum ResolvedModule {
    Local(String),
    External(String),
}

impl ResolvedModule {
    fn local_name(&self) -> Option<&str> {
        match self {
            Self::Local(name) => Some(name),
            Self::External(_) => None,
        }
    }
}

impl MemberResolver<'_> {
    /// True when `cls` declares `member` as a method, attribute, enum literal, or typed field.
    fn has_declared_member(&self, cls: &str, member: &str) -> bool {
        self.context
            .members
            .class_methods
            .get(cls)
            .is_some_and(|map| map.contains_key(member))
            || self
                .context
                .members
                .class_attributes
                .get(cls)
                .is_some_and(|set| set.contains(member))
            || self
                .context
                .members
                .class_field_types
                .get(cls)
                .is_some_and(|map| map.contains_key(member))
    }

    /// Resolve `attr` (`recv.member`) deterministically when `recv` is a proven module, class,
    /// constructor, typed binding, literal, or unshadowed `self` receiver.
    pub(super) fn resolve_attr(&self, attr: &ExprAttribute) -> Option<ResolvedAttr> {
        let member = attr.attr.as_str();
        if let Some(module_ref) = self.resolve_module_expr(&attr.value) {
            return match module_ref {
                ResolvedModule::Local(module_name) => {
                    let fqn = format!("{module_name}.{member}");
                    self.context
                        .symbols
                        .contains_key(&fqn)
                        .then_some(ResolvedAttr::Local(fqn))
                }
                ResolvedModule::External(module_name) => {
                    Some(ResolvedAttr::NonLocal(format!("{module_name}.{member}")))
                }
            };
        }
        if let Expr::Name(base) = &*attr.value {
            if let Some(target) = self.resolve_named_attr_prefix(base.id.as_str(), member) {
                return Some(target);
            }
        }
        let mut seen = HashSet::new();
        let receiver = self.infer_expr_type(&attr.value, &mut seen)?;
        match receiver {
            TypeRef::Named(cls) => self
                .has_declared_member(&cls, member)
                .then(|| ResolvedAttr::Local(format!("{cls}.{member}"))),
            TypeRef::Builtin(builtin) => Some(ResolvedAttr::NonLocal(format!(
                "builtins.{builtin}.{member}"
            ))),
            TypeRef::Container { kind, .. } => {
                Some(ResolvedAttr::NonLocal(format!("builtins.{kind}.{member}")))
            }
            TypeRef::External(ext) | TypeRef::ExternalResult(ext) => {
                Some(ResolvedAttr::NonLocal(format!("{ext}.{member}")))
            }
        }
    }

    fn resolve_module_expr(&self, expr: &Expr) -> Option<ResolvedModule> {
        match expr {
            Expr::Name(name) if !self.hidden.contains(name.id.as_str()) => {
                match self
                    .context
                    .members
                    .module_bindings
                    .get(self.module)?
                    .get(name.id.as_str())?
                {
                    ModuleBinding::LocalModule(module) => {
                        Some(ResolvedModule::Local(module.clone()))
                    }
                    ModuleBinding::ExternalModule(module) => {
                        Some(ResolvedModule::External(module.clone()))
                    }
                    ModuleBinding::ExternalSymbol(_) => None,
                }
            }
            Expr::Attribute(attr) => match self.resolve_module_expr(&attr.value)? {
                ResolvedModule::Local(prefix) => Some(ResolvedModule::Local(format!(
                    "{prefix}.{}",
                    attr.attr.as_str()
                ))),
                ResolvedModule::External(prefix) => Some(ResolvedModule::External(format!(
                    "{prefix}.{}",
                    attr.attr.as_str()
                ))),
            },
            _ => None,
        }
    }

    fn infer_expr_type(&self, expr: &Expr, seen: &mut HashSet<String>) -> Option<TypeRef> {
        match expr {
            Expr::Name(name) => self.infer_name_type(name.id.as_str(), name.range().start(), seen),
            Expr::StringLiteral(_) | Expr::FString(_) => Some(TypeRef::Builtin("str")),
            Expr::List(_) | Expr::ListComp(_) => Some(TypeRef::Builtin("list")),
            Expr::Dict(_) | Expr::DictComp(_) => Some(TypeRef::Builtin("dict")),
            Expr::Tuple(_) => Some(TypeRef::Builtin("tuple")),
            Expr::Set(_) | Expr::SetComp(_) => Some(TypeRef::Builtin("set")),
            Expr::BooleanLiteral(_) => Some(TypeRef::Builtin("bool")),
            Expr::NumberLiteral(num) => Some(match num.value {
                ruff_python_ast::Number::Float(_) => TypeRef::Builtin("float"),
                _ => TypeRef::Builtin("int"),
            }),
            Expr::Call(call) => self.infer_call_type(&call.func, seen),
            Expr::Attribute(attr) => self.infer_attr_type(attr, seen),
            _ => None,
        }
    }

    fn infer_name_type(
        &self,
        name: &str,
        pos: TextSize,
        seen: &mut HashSet<String>,
    ) -> Option<TypeRef> {
        if let Some(iter) = self.attr_uses.comp_iters.get(&pos) {
            return self.unwrap_element_type(iter, seen);
        }
        if let Some(ann) = self.bindings.param_annotations.get(name) {
            return self.resolve_type_expr(ann, self.module, self.annotation_hidden);
        }
        if self.bindings.first_param == Some(name) {
            if let Some(cls) = self.enclosing_class {
                return Some(TypeRef::Named(cls.to_owned()));
            }
        }
        if let Some(ann) = self.bindings.local_annotations.get(name) {
            return self.resolve_type_expr(ann, self.module, self.annotation_hidden);
        }
        if !seen.insert(name.to_owned()) {
            return None;
        }
        let found = if let Some(val) = self.bindings.local_values.get(name) {
            // An unannotated `x = C()` keeps `x.m()` without a constructor-inferred target
            // (`python_tests.rs`); direct `C().m()`, `x: C = C()`, and typed returns still resolve.
            if self.is_direct_class_constructor(val) {
                None
            } else {
                self.infer_expr_type(val, seen)
            }
        } else if let Some(iter) = self.bindings.loop_iters.get(name) {
            self.unwrap_element_type(iter, seen)
        } else {
            None
        };
        seen.remove(name);
        found
    }

    fn is_direct_class_constructor(&self, expr: &Expr) -> bool {
        let Expr::Call(call) = expr else {
            return false;
        };
        match &*call.func {
            Expr::Name(name) => self
                .context
                .resolve(name.id.as_str(), self.module, self.hidden)
                .is_some_and(|(_, sym)| sym.class),
            Expr::Attribute(attr) => self
                .resolve_module_expr(&attr.value)
                .and_then(|m| {
                    let fqn = format!("{}.{}", m.local_name()?, attr.attr.as_str());
                    self.context.symbols.get(&fqn).map(|sym| sym.class)
                })
                .unwrap_or(false),
            _ => false,
        }
    }

    fn unwrap_element_type(&self, iter: &Expr, seen: &mut HashSet<String>) -> Option<TypeRef> {
        match self.infer_expr_type(iter, seen)? {
            TypeRef::Container { elem, .. } => Some(*elem),
            _ => None,
        }
    }

    fn infer_call_type(&self, func: &Expr, seen: &mut HashSet<String>) -> Option<TypeRef> {
        match func {
            Expr::Name(name) => self.infer_named_call(name.id.as_str()),
            Expr::Attribute(attr) => self.infer_attr_call(attr, seen),
            _ => None,
        }
    }

    fn infer_named_call(&self, name: &str) -> Option<TypeRef> {
        if let Some((target, sym)) = self.context.resolve(name, self.module, self.hidden) {
            if sym.class && !self.context.members.unconstructible.contains(&target) {
                return Some(TypeRef::Named(target));
            }
            if sym.function {
                let (ret_ann, decl_mod) = self.context.members.function_returns.get(&target)?;
                return self.resolve_type_text(ret_ann, decl_mod, &HashSet::new());
            }
            return None;
        }
        if self.hidden.contains(name) {
            return None;
        }
        if let Some(builtin) = builtin_type_name(name) {
            return Some(TypeRef::Builtin(builtin));
        }
        let ext = match self
            .context
            .members
            .module_bindings
            .get(self.module)?
            .get(name)?
        {
            ModuleBinding::ExternalSymbol(ext) => ext,
            _ => return None,
        };
        matches!(
            ext.as_str(),
            "pathlib.Path" | "pathlib.PosixPath" | "pathlib.PurePosixPath"
        )
        .then(|| TypeRef::External(ext.clone()))
    }

    fn infer_attr_call(&self, attr: &ExprAttribute, seen: &mut HashSet<String>) -> Option<TypeRef> {
        let member = attr.attr.as_str();
        if let Some(module_ref) = self.resolve_module_expr(&attr.value) {
            return self.infer_module_attr_call(&module_ref, member);
        }
        if let Expr::Name(base) = &*attr.value {
            if let Some(ret) = self.infer_class_method_call(base.id.as_str(), member) {
                return Some(ret);
            }
        }
        match self.infer_expr_type(&attr.value, seen)? {
            TypeRef::Named(cls) => {
                let (ret_ann, decl_mod) = self
                    .context
                    .members
                    .class_methods
                    .get(&cls)?
                    .get(member)?
                    .as_ref()?;
                self.resolve_type_text(ret_ann, decl_mod, &HashSet::new())
            }
            TypeRef::External(ext) | TypeRef::ExternalResult(ext) => {
                Some(TypeRef::ExternalResult(format!("{ext}.{member}")))
            }
            TypeRef::Builtin(_) | TypeRef::Container { .. } => None,
        }
    }

    fn infer_attr_type(&self, attr: &ExprAttribute, seen: &mut HashSet<String>) -> Option<TypeRef> {
        let member = attr.attr.as_str();
        if let Some(module_ref) = self.resolve_module_expr(&attr.value) {
            let module_name = module_ref.local_name()?;
            let fqn = format!("{module_name}.{member}");
            if self.context.symbols.get(&fqn).is_some_and(|sym| sym.class)
                && !self.context.members.unconstructible.contains(&fqn)
            {
                return Some(TypeRef::Named(fqn));
            }
            return None;
        }
        match self.infer_expr_type(&attr.value, seen)? {
            TypeRef::Named(cls) => {
                let (ann, decl_mod) = self
                    .context
                    .members
                    .class_field_types
                    .get(&cls)?
                    .get(member)?;
                self.resolve_type_text(ann, decl_mod, &HashSet::new())
            }
            TypeRef::External(ext) | TypeRef::ExternalResult(ext) => {
                Some(TypeRef::ExternalResult(format!("{ext}.{member}")))
            }
            TypeRef::Builtin(_) | TypeRef::Container { .. } => None,
        }
    }

    fn resolve_type_expr(
        &self,
        expr: &Expr,
        decl_mod: &str,
        hidden: &HashSet<String>,
    ) -> Option<TypeRef> {
        match expr {
            Expr::Name(name) => self.resolve_type_name(name.id.as_str(), decl_mod, hidden),
            Expr::Attribute(attr) => {
                let prefix = self.resolve_module_in(decl_mod, &attr.value, hidden)?;
                let full = format!("{prefix}.{}", attr.attr.as_str());
                if self.context.symbols.get(&full).is_some_and(|sym| sym.class) {
                    Some(TypeRef::Named(full))
                } else {
                    Some(TypeRef::External(full))
                }
            }
            Expr::Subscript(sub) => {
                let Expr::Name(head) = &*sub.value else {
                    return None;
                };
                let kind = container_kind(head.id.as_str())?;
                let elem_expr = container_element_expr(kind, &sub.slice)?;
                let elem = self.resolve_type_expr(elem_expr, decl_mod, hidden)?;
                Some(TypeRef::Container {
                    kind,
                    elem: Box::new(elem),
                })
            }
            _ => None,
        }
    }

    fn resolve_module_in(
        &self,
        decl_mod: &str,
        expr: &Expr,
        hidden: &HashSet<String>,
    ) -> Option<String> {
        match expr {
            Expr::Name(name) if !hidden.contains(name.id.as_str()) => {
                match self
                    .context
                    .members
                    .module_bindings
                    .get(decl_mod)?
                    .get(name.id.as_str())?
                {
                    ModuleBinding::LocalModule(m) | ModuleBinding::ExternalModule(m) => {
                        Some(m.clone())
                    }
                    ModuleBinding::ExternalSymbol(_) => None,
                }
            }
            Expr::Attribute(attr) => {
                let prefix = self.resolve_module_in(decl_mod, &attr.value, hidden)?;
                Some(format!("{prefix}.{}", attr.attr.as_str()))
            }
            _ => None,
        }
    }

    fn resolve_type_text(
        &self,
        text: &str,
        decl_mod: &str,
        hidden: &HashSet<String>,
    ) -> Option<TypeRef> {
        self.context.members.resolve_type_text(
            text,
            decl_mod,
            hidden,
            &self.context.symbols,
            &self.context.imports,
        )
    }

    fn resolve_type_name(
        &self,
        name: &str,
        decl_mod: &str,
        hidden: &HashSet<String>,
    ) -> Option<TypeRef> {
        self.context.members.resolve_type_name(
            name,
            decl_mod,
            hidden,
            &self.context.symbols,
            &self.context.imports,
        )
    }

    fn resolve_named_attr_prefix(&self, name: &str, member: &str) -> Option<ResolvedAttr> {
        if self.hidden.contains(name) {
            return None;
        }
        if let Some((class_name, sym)) = self.context.resolve(name, self.module, self.hidden) {
            if sym.class {
                return self
                    .has_declared_member(&class_name, member)
                    .then(|| ResolvedAttr::Local(format!("{class_name}.{member}")));
            }
        }
        let ModuleBinding::ExternalSymbol(ext) = self
            .context
            .members
            .module_bindings
            .get(self.module)?
            .get(name)?
        else {
            return None;
        };
        Some(ResolvedAttr::NonLocal(format!("{ext}.{member}")))
    }

    fn infer_module_attr_call(&self, module_ref: &ResolvedModule, member: &str) -> Option<TypeRef> {
        let ResolvedModule::Local(module_name) = module_ref else {
            return None;
        };
        let fqn = format!("{module_name}.{member}");
        let sym = self.context.symbols.get(&fqn)?;
        if sym.class && !self.context.members.unconstructible.contains(&fqn) {
            return Some(TypeRef::Named(fqn));
        }
        if !sym.function {
            return None;
        }
        let (ret_ann, decl_mod) = self.context.members.function_returns.get(&fqn)?;
        self.resolve_type_text(ret_ann, decl_mod, &HashSet::new())
    }

    fn infer_class_method_call(&self, name: &str, member: &str) -> Option<TypeRef> {
        if self.hidden.contains(name) {
            return None;
        }
        let (cls, sym) = self.context.resolve(name, self.module, self.hidden)?;
        if !sym.class {
            return None;
        }
        let (ret_ann, decl_mod) = self
            .context
            .members
            .class_methods
            .get(&cls)?
            .get(member)?
            .as_ref()?;
        self.resolve_type_text(ret_ann, decl_mod, &HashSet::new())
    }
}

fn container_element_expr<'a>(kind: &'static str, slice: &'a Expr) -> Option<&'a Expr> {
    if kind != "tuple" {
        return Some(slice);
    }
    let Expr::Tuple(tuple) = slice else {
        return None;
    };
    match tuple.elts.as_slice() {
        [elem, Expr::EllipsisLiteral(_)] => Some(elem),
        _ => None,
    }
}
