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

use super::member_annotations::TypeRef;
use super::member_index::Context;
use super::member_scope::{AttributeUses, LocalBindings, ScopedBinding};
use crate::survey::imports::ModuleBinding;

type Inference = Result<TypeRef, &'static str>;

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
    WrittenLocal(String),
    Local(String),
    NonLocal(String),
}

impl ResolvedAttr {
    pub(super) fn into_target(self) -> String {
        match self {
            Self::WrittenLocal(target) | Self::Local(target) | Self::NonLocal(target) => target,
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
            || self.attr_uses.mappings.replaced(receiver, member)
    }

    fn receiver_type(&self, attr: &ExprAttribute, seen: &mut HashSet<String>) -> Inference {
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
                    || imports.any(|(name, import)| &import.target == target && written(name))
            }
            TypeRef::Builtin(name) => written(name),
            _ => false,
        };
        (!replaced)
            .then_some(ty)
            .ok_or("a write can replace the member through its class binding")
    }

    /// Resolve `attr` (`recv.member`) deterministically when `recv` is a proven module, class,
    /// constructor, typed binding, literal, or unshadowed `self` receiver.
    pub(super) fn resolve_attr(
        &self,
        attr: &ExprAttribute,
        usage: Access,
    ) -> Result<ResolvedAttr, &'static str> {
        let member = attr.attr.as_str();
        if self.replaced(&attr.value, member) {
            return Err("a write can replace the member on this receiver");
        }
        if let Some(module_ref) = self.resolve_module_expr(&attr.value) {
            return match module_ref {
                ResolvedModule::Local(module_name) => {
                    let fqn = format!("{module_name}.{member}");
                    self.context
                        .symbols
                        .contains_key(&fqn)
                        .then_some(ResolvedAttr::WrittenLocal(fqn))
                        .ok_or("module member has no indexed symbol")
                }
                ResolvedModule::External(module_name) => {
                    Ok(ResolvedAttr::NonLocal(format!("{module_name}.{member}")))
                }
            };
        }
        let prefix = attr
            .value
            .as_name_expr()
            .and_then(|base| self.resolve_named_attr_prefix(base.id.as_str(), member, &usage));
        if let Some(Ok(target)) = prefix {
            return Ok(target);
        }
        let receiver = self
            .receiver_type(attr, &mut HashSet::new())
            .map_err(|why| prefix.and_then(Result::err).unwrap_or(why))?;
        match receiver {
            TypeRef::Named(cls) => {
                if self.context.writes.projected_write(&cls, member) {
                    return Err("a projected write can replace the declared member");
                }
                let target = format!("{cls}.{member}");
                // A property identifies a read, not the callable returned by its getter.
                (self.has_declared_member(&cls, member)
                    || (matches!(usage, Access::Read)
                        && self.context.instance_reads.contains(&target)))
                .then_some(ResolvedAttr::Local(target))
                .ok_or("class has no proven member for this access kind")
            }
            TypeRef::Builtin(builtin) => Ok(ResolvedAttr::NonLocal(format!(
                "builtins.{builtin}.{member}"
            ))),
            TypeRef::Container { kind, .. } => {
                Ok(ResolvedAttr::NonLocal(format!("builtins.{kind}.{member}")))
            }
            TypeRef::Mapping { owner: ext, .. }
            | TypeRef::External(ext)
            | TypeRef::ExternalResult(ext) => Ok(ResolvedAttr::NonLocal(format!("{ext}.{member}"))),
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

    fn infer_expr_type(&self, expr: &Expr, seen: &mut HashSet<String>) -> Inference {
        match expr {
            Expr::Name(name) => self.infer_name_type(name.id.as_str(), name.range().start(), seen),
            Expr::StringLiteral(_) | Expr::FString(_) => Ok(TypeRef::Builtin("str")),
            Expr::List(_) | Expr::ListComp(_) => Ok(TypeRef::Builtin("list")),
            Expr::Dict(_) | Expr::DictComp(_) => Ok(TypeRef::Builtin("dict")),
            Expr::Tuple(_) => Ok(TypeRef::Builtin("tuple")),
            Expr::Set(_) | Expr::SetComp(_) => Ok(TypeRef::Builtin("set")),
            Expr::BooleanLiteral(_) => Ok(TypeRef::Builtin("bool")),
            Expr::NumberLiteral(num) => Ok(match num.value {
                ruff_python_ast::Number::Float(_) => TypeRef::Builtin("float"),
                _ => TypeRef::Builtin("int"),
            }),
            Expr::Subscript(_) => self.mapping_value(expr, seen),
            Expr::Call(call) => match self.attr_uses.mappings.owner(expr) {
                Some(owner) => self
                    .mapped_type(owner, seen)
                    .or_else(|why| self.infer_call_type(call, seen).map_err(|_| why)),
                None => self.infer_call_type(call, seen),
            },
            Expr::Attribute(attr) => self.infer_attr_type(attr, seen),
            _ => Err("unsupported receiver expression"),
        }
    }

    fn infer_name_type(&self, name: &str, pos: TextSize, seen: &mut HashSet<String>) -> Inference {
        if let Some(binding) = self.attr_uses.scoped.get(&pos) {
            return match binding {
                ScopedBinding::Hidden => Err("a scoped binding hides the receiver"),
                ScopedBinding::Lookup(expr) => self.infer_expr_type(expr, seen),
                ScopedBinding::Element(iter) => self.unwrap_element_type(iter, seen),
                ScopedBinding::PairValue(iter) => self.mapping_value(iter, seen),
            };
        }
        if let Some(ann) = self.bindings.param_annotations.get(name) {
            return self
                .context
                .annotation(ann, self.module, self.annotation_hidden);
        }
        if self.bindings.first_param == Some(name) {
            if let Some(cls) = self.enclosing_class {
                return Ok(TypeRef::Named(cls.to_owned()));
            }
        }
        // A sole assignment cannot supply a receiver before its initializer finishes.
        let value = self.bindings.local_values.get(name);
        if value.is_some_and(|expr| expr.end() > pos) {
            return Err("receiver initializer has not finished");
        }
        if let Some(ann) = self.bindings.local_annotations.get(name) {
            if ann.end() > pos {
                return Err("local annotation follows the receiver");
            }
            return self.context.annotation(ann, self.module, self.hidden);
        }
        if !seen.insert(name.to_owned()) {
            return Err("receiver bindings form a cycle");
        }
        let found = if let Some(val) = value {
            // Keep imported constructors unbound. A sole plain class in this
            // module can establish that its method stays inside the component.
            if self.unproven_constructor(pos, val) {
                Err("constructor does not prove a stable local instance")
            } else {
                self.infer_expr_type(val, seen)
            }
        } else if let Some(iter) = self.bindings.loop_iters.get(name) {
            self.unwrap_element_type(iter, seen)
        } else {
            Err("receiver has no stable annotation or sole local binding")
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

    fn unwrap_element_type(&self, iter: &Expr, seen: &mut HashSet<String>) -> Inference {
        if let Ok(value) = self.mapping_value(iter, seen) {
            return Ok(value);
        }
        match self.infer_expr_type(iter, seen)? {
            TypeRef::Container { elem, .. } => elem
                .map(|ty| *ty)
                .ok_or("container element type is not proven"),
            _ => Err("iteration has no proven element type"),
        }
    }

    fn mapping_value(&self, expr: &Expr, seen: &mut HashSet<String>) -> Inference {
        let owner = self
            .attr_uses
            .mappings
            .owner(expr)
            .ok_or("lookup has no closed mapping owner")?;
        self.mapped_type(owner, seen)
    }

    fn mapped_type(&self, owner: &Expr, seen: &mut HashSet<String>) -> Inference {
        match self.infer_expr_type(owner, seen)? {
            TypeRef::Mapping { value, .. } => value
                .map(|ty| *ty)
                .ok_or("mapping value type is not proven"),
            _ => Err("lookup owner has no proven mapping type"),
        }
    }

    fn infer_call_type(&self, call: &ExprCall, seen: &mut HashSet<String>) -> Inference {
        match &*call.func {
            Expr::Name(name) => self
                .infer_named_call(name.id.as_str())
                .ok_or("named call has no proven result type"),
            Expr::Attribute(attr) => self.infer_attr_call(attr, seen),
            _ => Err("computed call has no proven result type"),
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

    fn infer_attr_call(&self, attr: &ExprAttribute, seen: &mut HashSet<String>) -> Inference {
        let member = attr.attr.as_str();
        if self.replaced(&attr.value, member) {
            return Err("a write can replace the intermediate method");
        }
        if let Some(module_ref) = self.resolve_module_expr(&attr.value) {
            return self
                .infer_module_attr_call(&module_ref, member)
                .ok_or("module call has no proven result type");
        }
        if let Expr::Name(base) = &*attr.value {
            if let Some(ret) = self.infer_class_method_call(base.id.as_str(), member) {
                return Ok(ret);
            }
        }
        match self.receiver_type(attr, seen)? {
            TypeRef::Mapping { .. } => None,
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
        .ok_or("method has no proven result type")
    }

    fn infer_attr_type(&self, attr: &ExprAttribute, seen: &mut HashSet<String>) -> Inference {
        let member = attr.attr.as_str();
        if self.replaced(&attr.value, member) {
            return Err("a write can replace the intermediate attribute");
        }
        if let Some(module_ref) = self.resolve_module_expr(&attr.value) {
            let module_name = module_ref
                .local_name()
                .ok_or("external module attribute has no local type")?;
            let fqn = format!("{module_name}.{member}");
            if self.context.symbols.get(&fqn).is_some_and(|sym| sym.class)
                && !self.context.unconstructible.contains(&fqn)
            {
                return Ok(TypeRef::Named(fqn));
            }
            return Err("module attribute has no proven class binding");
        }
        match self.receiver_type(attr, seen)? {
            TypeRef::Named(cls) => self
                .context
                .fields
                .get(&cls)
                .and_then(|fields| fields.get(member))
                .cloned()
                .ok_or("intermediate field has no proven type"),
            TypeRef::External(ext) | TypeRef::ExternalResult(ext) => {
                Ok(TypeRef::ExternalResult(format!("{ext}.{member}")))
            }
            TypeRef::Builtin(_) | TypeRef::Container { .. } | TypeRef::Mapping { .. } => {
                Err("container or builtin attribute has no proven type")
            }
        }
    }

    fn resolve_named_attr_prefix(
        &self,
        name: &str,
        member: &str,
        usage: &Access,
    ) -> Option<Result<ResolvedAttr, &'static str>> {
        if self.hidden.contains(name) {
            return None;
        }
        if let Some((class_name, _)) = self
            .context
            .resolve(name, self.module, self.hidden)
            .filter(|(_, sym)| sym.class)
        {
            // A class read needs the class object, not just an annotated instance type.
            let target = format!("{class_name}.{member}");
            let indexed = self.has_declared_member(&class_name, member);
            if !indexed && !self.context.class_reads.contains(&target) {
                return Some(Err("class has no proven member for this access kind"));
            }
            if !indexed && matches!(usage, Access::Call) {
                return Some(Err(
                    "class member has read evidence only, not a stable call target",
                ));
            }
            return Some(if self.context.writes.projected_class(&class_name) {
                Err("a class projection prevents proof of a stable class binding")
            } else {
                Ok(ResolvedAttr::WrittenLocal(target))
            });
        }
        let ModuleBinding::ExternalSymbol(ext) =
            self.context.module_bindings.get(self.module)?.get(name)?
        else {
            return None;
        };
        Some(Ok(ResolvedAttr::NonLocal(format!("{ext}.{member}"))))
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
