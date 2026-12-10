// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Deterministic attribute-access and receiver-type resolution for Python call and reference sites.
//!
//! Only statically certain receivers (plain classes, non-`TYPE_CHECKING` imports, class/method
//! annotations, proven constructor calls, sole local bindings, and proven builtin literals) yield
//! resolved targets. Unproven receivers emit `Status::Unresolved` honestly.

use std::collections::HashSet;

use archkeel_facts::data::ReferenceData;
use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, ReferenceContext, Status, Use};
use archkeel_facts::{Record, ReferenceFact};
use ruff_python_ast::{Expr, ExprAttribute};
use ruff_text_size::{Ranged, TextSize};

use super::super::reader::Reader;
use super::member_index::{builtin_type_name, container_kind, ModuleBinding, TypeRef};
use super::member_scope::{record, AttributeUses, Context, LocalBindings};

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

/// Build an `AttributeReference` fact for a non-call `ExprAttribute` read.
pub(super) fn build_attribute_reference(
    reader: &mut Reader<'_, '_>,
    resolver: &MemberResolver<'_>,
    source: (&str, &str),
    scope: (ModuleName, String),
    attr: &ExprAttribute,
) -> Record<ReferenceFact> {
    let expression = reader
        .module
        .source_of(attr)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("<attr>.{}", attr.attr.as_str()));
    let resolved = resolver.resolve_attr(attr, false);
    let status = if resolved.is_some() {
        Status::Resolved
    } else {
        Status::Unresolved
    };
    let targets: Vec<String> = resolved.into_iter().collect();
    let mut data = ReferenceData::new(expression.clone(), scope, (status, Use::Attribute), targets);
    data.source_definition_id = Nullable::Value(FactId::new(source.0));
    data.reference_context = Some(ReferenceContext::Value);
    data.reason = Some(if status == Status::Resolved {
        "attribute access with a deterministic receiver type or binding".to_owned()
    } else {
        "attribute receiver type or binding is not proven".to_owned()
    });
    let mut built = record(
        reader,
        source,
        attr,
        (expression, ReferenceFact::References(data)),
    );
    built.area = Area::Source;
    built
}

impl MemberResolver<'_> {
    /// Resolve `attr` (`recv.member`) deterministically when `recv` is a proven module, class,
    /// constructor, typed binding, literal, or unshadowed `self` receiver.
    pub(super) fn resolve_attr(&self, attr: &ExprAttribute, is_call: bool) -> Option<String> {
        let member = attr.attr.as_str();
        if let Some(module_ref) = self.resolve_module_expr(&attr.value) {
            return Some(format!("{module_ref}.{member}"));
        }
        if let Expr::Name(base) = &*attr.value {
            if let Some(target) = self.resolve_named_attr_prefix(base.id.as_str(), member) {
                return Some(target);
            }
        }
        let mut seen = HashSet::new();
        let receiver = self.infer_expr_type(&attr.value, &mut seen)?;
        match receiver {
            TypeRef::Named(cls) => {
                if is_call {
                    let methods = self.context.members.class_methods.get(&cls);
                    let attrs = self.context.members.class_attributes.get(&cls);
                    let known = methods.is_some_and(|map| map.contains_key(member))
                        || attrs.is_some_and(|set| set.contains(member));
                    known.then(|| format!("{cls}.{member}"))
                } else {
                    Some(format!("{cls}.{member}"))
                }
            }
            TypeRef::Builtin(builtin) => Some(format!("builtins.{builtin}.{member}")),
            TypeRef::Container { kind, .. } => Some(format!("builtins.{kind}.{member}")),
            TypeRef::External(ext) | TypeRef::ExternalResult(ext) => {
                Some(format!("{ext}.{member}"))
            }
        }
    }

    fn resolve_module_expr(&self, expr: &Expr) -> Option<String> {
        match expr {
            Expr::Name(name) if !self.hidden.contains(name.id.as_str()) => {
                match self
                    .context
                    .members
                    .module_bindings
                    .get(self.module)?
                    .get(name.id.as_str())?
                {
                    ModuleBinding::LocalModule(module) | ModuleBinding::ExternalModule(module) => {
                        Some(module.clone())
                    }
                    ModuleBinding::ExternalSymbol(_) => None,
                }
            }
            Expr::Attribute(attr) => {
                let prefix = self.resolve_module_expr(&attr.value)?;
                Some(format!("{prefix}.{}", attr.attr.as_str()))
            }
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
        if self.bindings.first_param == Some(name) {
            if let Some(cls) = self.enclosing_class {
                return Some(TypeRef::Named(cls.to_owned()));
            }
        }
        if let Some(ann) = self.bindings.param_annotations.get(name) {
            return self.resolve_type_expr(ann, self.module, self.annotation_hidden);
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
            Expr::Attribute(attr) => self.resolve_module_expr(&attr.value).is_some_and(|m| {
                let fqn = format!("{m}.{}", attr.attr.as_str());
                self.context.symbols.get(&fqn).is_some_and(|sym| sym.class)
            }),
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
            let fqn = format!("{module_ref}.{member}");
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

    fn resolve_named_attr_prefix(&self, name: &str, member: &str) -> Option<String> {
        if self.hidden.contains(name) {
            return None;
        }
        if let Some((class_name, sym)) = self.context.resolve(name, self.module, self.hidden) {
            if sym.class {
                return Some(format!("{class_name}.{member}"));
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
        Some(format!("{ext}.{member}"))
    }

    fn infer_module_attr_call(&self, module_ref: &str, member: &str) -> Option<TypeRef> {
        let fqn = format!("{module_ref}.{member}");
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
