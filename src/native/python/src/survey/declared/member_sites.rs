// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Deterministic attribute-access and receiver-type resolution for Python call and reference sites.
//!
//! Only statically certain receivers (plain classes, non-`TYPE_CHECKING` imports, class/method
//! annotations, proven constructor calls, sole local bindings, and proven builtin literals) yield
//! resolved targets. Unproven receivers emit `Status::Unresolved` honestly.

use std::collections::HashSet;

use ruff_python_ast::{Expr, ExprAttribute, ExprCall};
use ruff_text_size::{Ranged, TextSize};

use super::member_index::{Context, ModuleBinding, TypeRef};
use super::member_scope::{AttributeUses, LocalBindings, ScopedBinding};
use crate::survey::binders::Binders;

/// True when `call` invokes a plain unshadowed builtin or imported stdlib/external callable.
pub(super) fn is_unshadowed_non_local_call(
    (call, dead): (&ruff_python_ast::ExprCall, bool),
    (module, hidden): (&str, &HashSet<String>),
    binders: &Binders,
    index: &Context<'_>,
    has_local_sym: bool,
) -> bool {
    if dead || has_local_sym {
        return false;
    }
    let Expr::Name(name) = &*call.func else {
        return false;
    };
    let id = name.id.as_str();
    if hidden.contains(id) {
        return false;
    }
    if crate::survey::call_count::builtin(id)
        && binders.builtin_visible(id)
        && index
            .imports
            .get(module)
            .is_none_or(|map| !map.contains_key(id))
    {
        return true;
    }
    matches!(
        index
            .module_bindings
            .get(module)
            .and_then(|map| map.get(id)),
        Some(ModuleBinding::ExternalSymbol(_))
    )
}

/// Resolve deterministic member accesses and method calls within a module or function body.
pub(super) struct MemberResolver<'a> {
    pub context: &'a Context<'a>,
    pub module: &'a str,
    pub enclosing_class: Option<&'a str>,
    pub hidden: &'a HashSet<String>,
    pub annotation_hidden: &'a HashSet<String>,
    pub bindings: &'a LocalBindings<'a>,
    pub attr_uses: &'a AttributeUses<'a>,
    pub module_uses: &'a AttributeUses<'a>,
}

pub(super) enum Access {
    Read,
    Call,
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
            .names
            .get(cls)
            .is_some_and(|names| names.contains(member))
    }

    fn replaced(&self, receiver: &Expr, member: &str) -> bool {
        matches!(receiver, Expr::Name(n) if self.attr_uses.replaced(n.id.as_str(), member))
    }

    fn receiver_type(&self, attr: &ExprAttribute, seen: &mut HashSet<String>) -> Option<TypeRef> {
        let ty = self.infer_expr_type(&attr.value, seen)?;
        let member = attr.attr.as_str();
        let written =
            |name| self.attr_uses.replaced(name, member) || self.module_uses.replaced(name, member);
        // A write through any import of the declaring class also affects its mapped values.
        let replaced = match &ty {
            TypeRef::Named(target) | TypeRef::External(target) => {
                let mut imports = self.context.imports.get(self.module).into_iter().flatten();
                target
                    .rsplit_once('.')
                    .is_some_and(|(owner, name)| owner == self.module && written(name))
                    || imports.any(|(name, (class, _))| class == target && written(name))
            }
            TypeRef::Builtin(name) => written(name),
            _ => false,
        };
        (!replaced).then_some(ty)
    }

    /// Resolve `attr` (`recv.member`) deterministically when `recv` is a proven module, class,
    /// constructor, typed binding, literal, or unshadowed `self` receiver.
    pub(super) fn resolve_attr(&self, attr: &ExprAttribute, usage: Access) -> Option<ResolvedAttr> {
        let member = attr.attr.as_str();
        if self.replaced(&attr.value, member) {
            return None;
        }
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
        let receiver = self.receiver_type(attr, &mut seen)?;
        match receiver {
            TypeRef::Named(cls) => {
                let target = format!("{cls}.{member}");
                // A property identifies a read, not the callable returned by its getter.
                (self.has_declared_member(&cls, member)
                    || (matches!(usage, Access::Read)
                        && self.context.instance_reads.contains(&target)))
                .then_some(ResolvedAttr::Local(target))
            }
            TypeRef::Builtin(builtin) => Some(ResolvedAttr::NonLocal(format!(
                "builtins.{builtin}.{member}"
            ))),
            TypeRef::Container { kind, .. } => {
                Some(ResolvedAttr::NonLocal(format!("builtins.{kind}.{member}")))
            }
            TypeRef::Mapping { owner: ext, .. }
            | TypeRef::External(ext)
            | TypeRef::ExternalResult(ext) => {
                Some(ResolvedAttr::NonLocal(format!("{ext}.{member}")))
            }
        }
    }

    fn resolve_module_expr(&self, expr: &Expr) -> Option<ResolvedModule> {
        match expr {
            Expr::Name(name) if !self.hidden.contains(name.id.as_str()) => {
                match self
                    .context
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
            Expr::Subscript(sub) if !self.replaced(&sub.value, "__getitem__") => {
                self.mapping_value(&sub.value, seen)
            }
            Expr::Call(call) => self.infer_call_type(call, seen),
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
        if let Some(binding) = self.attr_uses.scoped.get(&pos) {
            return match binding {
                ScopedBinding::Hidden => None,
                ScopedBinding::Lookup(expr) => self.infer_expr_type(expr, seen),
                ScopedBinding::Element(iter) => self.unwrap_element_type(iter, seen),
                ScopedBinding::PairValue(iter) => self.view_value(iter, "items", seen),
            };
        }
        if let Some(ann) = self.bindings.param_annotations.get(name) {
            return self
                .context
                .annotation(ann, self.module, self.annotation_hidden);
        }
        if self.bindings.first_param == Some(name) {
            if let Some(cls) = self.enclosing_class {
                return Some(TypeRef::Named(cls.to_owned()));
            }
        }
        // A sole assignment cannot supply a receiver before its initializer finishes.
        let value = self.bindings.local_values.get(name);
        if value.is_some_and(|expr| expr.end() > pos) {
            return None;
        }
        if let Some(ann) = self.bindings.local_annotations.get(name) {
            if ann.end() > pos {
                return None;
            }
            return self.context.annotation(ann, self.module, self.hidden);
        }
        if !seen.insert(name.to_owned()) {
            return None;
        }
        let found = if let Some(val) = value {
            // Keep imported constructors unbound. A sole plain class in this
            // module can establish that its method stays inside the component.
            if self.unproven_constructor(pos, val) {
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

    fn unproven_constructor(&self, pos: TextSize, expr: &Expr) -> bool {
        let Expr::Call(call) = expr else {
            return false;
        };
        match &*call.func {
            Expr::Name(name) => self
                .context
                .resolve(name.id.as_str(), self.module, self.hidden)
                .is_some_and(|(target, sym)| {
                    sym.class
                        && (!sym.default_instance
                            || self.bindings.immediate_receiver != Some(pos)
                            || !call.arguments.is_empty()
                            || target != format!("{}.{}", self.module, name.id))
                }),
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
        if let Some(value) = self.view_value(iter, "values", seen) {
            return Some(value);
        }
        match self.infer_expr_type(iter, seen)? {
            TypeRef::Container { elem, .. } => elem.map(|ty| *ty),
            _ => None,
        }
    }

    fn mapping_value(&self, receiver: &Expr, seen: &mut HashSet<String>) -> Option<TypeRef> {
        match self.infer_expr_type(receiver, seen)? {
            TypeRef::Mapping { value, .. } => value.map(|ty| *ty),
            _ => None,
        }
    }

    fn view_value(&self, iter: &Expr, method: &str, seen: &mut HashSet<String>) -> Option<TypeRef> {
        let call = iter.as_call_expr()?;
        let attr = call.func.as_attribute_expr()?;
        if attr.attr.as_str() != method
            || !call.arguments.is_empty()
            || self.replaced(&attr.value, method)
        {
            return None;
        }
        self.mapping_value(&attr.value, seen)
    }

    fn infer_call_type(&self, call: &ExprCall, seen: &mut HashSet<String>) -> Option<TypeRef> {
        match &*call.func {
            Expr::Name(name) => self.infer_named_call(name.id.as_str()),
            Expr::Attribute(attr) => self.infer_attr_call(attr, call, seen),
            _ => None,
        }
    }

    fn infer_named_call(&self, name: &str) -> Option<TypeRef> {
        if let Some((target, sym)) = self.context.resolve(name, self.module, self.hidden) {
            if sym.class && !self.context.unconstructible.contains(&target) {
                return Some(TypeRef::Named(target));
            }
            if sym.function {
                return self.context.returns.get(&target).cloned();
            }
            return None;
        }
        if self.hidden.contains(name) {
            return None;
        }
        if let Some(builtin) = self.context.builtin(self.module, name) {
            return Some(TypeRef::Builtin(builtin));
        }
        let ext = match self.context.module_bindings.get(self.module)?.get(name)? {
            ModuleBinding::ExternalSymbol(ext) => ext,
            _ => return None,
        };
        matches!(
            ext.as_str(),
            "pathlib.Path" | "pathlib.PosixPath" | "pathlib.PurePosixPath"
        )
        .then(|| TypeRef::External(ext.clone()))
    }

    fn infer_attr_call(
        &self,
        attr: &ExprAttribute,
        call: &ExprCall,
        seen: &mut HashSet<String>,
    ) -> Option<TypeRef> {
        let member = attr.attr.as_str();
        if self.replaced(&attr.value, member) {
            return None;
        }
        if let Some(module_ref) = self.resolve_module_expr(&attr.value) {
            return self.infer_module_attr_call(&module_ref, member);
        }
        if let Expr::Name(base) = &*attr.value {
            if let Some(ret) = self.infer_class_method_call(base.id.as_str(), member) {
                return Some(ret);
            }
        }
        match self.receiver_type(attr, seen)? {
            TypeRef::Mapping { value, .. } => {
                // Only a one-key get has no alternative receiver except None.
                if member == "get"
                    && call.arguments.keywords.is_empty()
                    && matches!(call.arguments.args.as_ref(), [key] if !matches!(key, Expr::Starred(_)))
                {
                    value.map(|ty| *ty)
                } else {
                    None
                }
            }
            TypeRef::Named(cls) => self
                .context
                .returns
                .get(&format!("{cls}.{member}"))
                .cloned(),
            TypeRef::External(ext) | TypeRef::ExternalResult(ext) => {
                Some(TypeRef::ExternalResult(format!("{ext}.{member}")))
            }
            TypeRef::Builtin(_) | TypeRef::Container { .. } => None,
        }
    }

    fn infer_attr_type(&self, attr: &ExprAttribute, seen: &mut HashSet<String>) -> Option<TypeRef> {
        let member = attr.attr.as_str();
        if self.replaced(&attr.value, member) {
            return None;
        }
        if let Some(module_ref) = self.resolve_module_expr(&attr.value) {
            let module_name = module_ref.local_name()?;
            let fqn = format!("{module_name}.{member}");
            if self.context.symbols.get(&fqn).is_some_and(|sym| sym.class)
                && !self.context.unconstructible.contains(&fqn)
            {
                return Some(TypeRef::Named(fqn));
            }
            return None;
        }
        match self.receiver_type(attr, seen)? {
            TypeRef::Named(cls) => self.context.fields.get(&cls)?.get(member).cloned(),
            TypeRef::External(ext) | TypeRef::ExternalResult(ext) => {
                Some(TypeRef::ExternalResult(format!("{ext}.{member}")))
            }
            TypeRef::Builtin(_) | TypeRef::Container { .. } | TypeRef::Mapping { .. } => None,
        }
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
        let ModuleBinding::ExternalSymbol(ext) =
            self.context.module_bindings.get(self.module)?.get(name)?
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
        if sym.class && !self.context.unconstructible.contains(&fqn) {
            return Some(TypeRef::Named(fqn));
        }
        if !sym.function {
            return None;
        }
        self.context.returns.get(&fqn).cloned()
    }

    fn infer_class_method_call(&self, name: &str, member: &str) -> Option<TypeRef> {
        if self.hidden.contains(name) {
            return None;
        }
        let (cls, sym) = self.context.resolve(name, self.module, self.hidden)?;
        if !sym.class {
            return None;
        }
        self.context
            .returns
            .get(&format!("{cls}.{member}"))
            .cloned()
    }
}
