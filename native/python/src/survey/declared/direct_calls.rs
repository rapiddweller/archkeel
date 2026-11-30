// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Calls on fresh Python objects: written member names and exact methods (AD-1027, AD-1780).

use std::collections::HashMap;

use archkeel_facts::envelope::{ConstructedCall, ConstructedMember};
use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{MethodKind, Status};
use archkeel_facts::{CallFact, ImportFact, Record, SymbolFact};
use ruff_python_ast::name::Name;
use ruff_python_ast::{Arguments, Expr, ExprCall, Identifier, Stmt, StmtClassDef, StmtFunctionDef};

use super::escapes::{EscapeSite, Escapes, NamedEscape};
use super::found::Found;
use crate::module::Module;
use crate::survey::class_writes::{may_write, ClassWrites};

pub(crate) struct DirectMethods {
    methods: HashMap<String, ClassMethods>,
    imports: HashMap<String, HashMap<String, (String, FactId)>>,
}

struct ClassMethods {
    members: HashMap<String, ConstructedMember>,
    late_escape: Option<EscapeSite>,
}

impl DirectMethods {
    pub(crate) fn empty() -> Self {
        Self {
            methods: HashMap::new(),
            imports: HashMap::new(),
        }
    }

    pub(crate) fn for_survey(
        found: &[Found<'_>],
        (modules, escapes): (&[Module], &[Escapes]),
        writes: &ClassWrites,
        imports: &[Record<ImportFact>],
        closed_initialization: bool,
    ) -> Self {
        let hooks = [
            "__bases__",
            "__class__",
            "__new__",
            "__init__",
            "__getattribute__",
            "__getattr__",
            "__setattr__",
            "__delattr__",
            "__build_class__",
            "__call__",
        ];
        if !closed_initialization || hooks.into_iter().any(|name| may_write(writes, name)) {
            return Self::empty();
        }
        let mut index = Self::empty();
        for declarations in found {
            let module = declarations.index;
            index.add_classes(declarations, &modules[module], &escapes[module], writes);
            index.add_exact(declarations, writes);
        }
        let bound_imports = imports.iter().filter_map(|record| {
            let ImportFact::Import(data) = &record.data else {
                return None;
            };
            archkeel_facts::data::ImportData::direct_symbol_route(data)
                .map(|route| (route, &record.id))
        });
        for ([source, provider, symbol, bound], id) in bound_imports {
            let class = format!("{provider}.{symbol}");
            if HashMap::contains_key(&index.methods, &class) {
                HashMap::entry(&mut index.imports, source.to_owned())
                    .or_insert_with(HashMap::new)
                    .insert(bound.to_owned(), (class, id.clone()));
            }
        }
        index
    }

    fn add_classes(
        &mut self,
        declarations: &Found<'_>,
        module: &Module,
        escapes: &Escapes,
        writes: &ClassWrites,
    ) {
        if escapes.open {
            return;
        }
        let plain: HashMap<_, _> = module
            .tree
            .body
            .iter()
            .filter_map(plain_class)
            .map(|class| (class.name.as_str(), class))
            .collect();
        for record in &declarations.records {
            let SymbolFact::Class(owner) = &record.data else {
                continue;
            };
            let Some(class) = plain.get(owner.name.as_str()) else {
                continue;
            };
            if owner.lexical_parent_id.is_some()
                || !owner.class_header_static
                || !owner.source_binding_unique
                || may_write(writes, &owner.name)
            {
                continue;
            }
            let late_escape = match escapes.named(&owner.name) {
                Some(NamedEscape::Several) => continue,
                Some(NamedEscape::One(site)) => Some(site),
                None => None,
            };
            let members = late_escape
                .iter()
                .flat_map(|_| &class.body)
                .filter_map(method_name)
                .filter(|name| !may_write(writes, name))
                .map(|name| {
                    (
                        name.to_owned(),
                        ConstructedMember::Written {
                            class: record.id.clone(),
                            name: name.to_owned(),
                        },
                    )
                })
                .collect();
            HashMap::insert(
                &mut self.methods,
                owner.qualified_name.clone(),
                ClassMethods {
                    members,
                    late_escape,
                },
            );
        }
    }

    fn add_exact(&mut self, declarations: &Found<'_>, writes: &ClassWrites) {
        for record in &declarations.records {
            let SymbolFact::Method(method) = &record.data else {
                continue;
            };
            let Some(class) = &method.parent else {
                continue;
            };
            if method.method_kind != Some(MethodKind::Instance)
                || may_write(writes, &method.name)
                || !declarations.constructible.contains(class)
            {
                continue;
            }
            if let Some(class) = HashMap::get_mut(&mut self.methods, class) {
                HashMap::insert(
                    &mut class.members,
                    method.name.clone(),
                    ConstructedMember::Exact(record.id.clone()),
                );
            }
        }
    }

    pub(crate) fn targets(&self) -> Vec<FactId> {
        let mut ids: Vec<_> = self
            .methods
            .values()
            .flat_map(|class| HashMap::values(&class.members))
            .filter_map(|member| match member {
                ConstructedMember::Exact(id) => Some(id.clone()),
                ConstructedMember::Written { .. } => None,
            })
            .collect();
        ids.sort_unstable();
        ids
    }

    pub(super) fn witness(
        &self,
        (source, module): (&StmtFunctionDef, usize),
        records: &[Record<CallFact>],
        sites: &[(&ExprCall, bool)],
    ) -> Option<ConstructedCall> {
        let Pair {
            method,
            constructor,
            local,
            name,
            tail,
        } = pair(source)?;
        let index = |node: &ExprCall| {
            sites
                .iter()
                .position(|(site, dead)| !dead && std::ptr::eq(*site, node))
        };
        let constructor = records.get(index(constructor)?)?;
        let CallFact::Calls(data) = &constructor.data else {
            return None;
        };
        let Nullable::Value(allocation) = &data.construction else {
            return None;
        };
        let [class] = Vec::as_slice(&allocation.targets) else {
            return None;
        };
        let inventory = HashMap::get(&self.methods, class)?;
        let member = HashMap::get(&inventory.members, name)?.clone();
        let closed_at_call = match inventory.late_escape {
            Some(site) => site.follows(module, tail),
            None => tail.is_empty() && allocation.status == Status::Resolved,
        };
        if !closed_at_call {
            return None;
        }
        let binding = match local {
            Some(name) => Some(
                data.result_bindings
                    .as_deref()?
                    .iter()
                    .find(|item| item.name == name)?
                    .id
                    .clone(),
            ),
            None => None,
        };
        let (provider, _) = class.rsplit_once('.')?;
        let source = ModuleName::as_str(&data.source_module);
        let import = if source == provider {
            None
        } else {
            let (target, id) = self.imports.get(source)?.get(&data.expression)?;
            if target != class {
                return None;
            }
            Some(id.clone())
        };
        let constructor_id = constructor.id.clone();
        let call = records.get(index(method)?)?;
        Some(ConstructedCall {
            call: call.id.clone(),
            constructor: constructor_id,
            member,
            binding,
            import,
        })
    }
}

fn plain_class(stmt: &Stmt) -> Option<&StmtClassDef> {
    let Stmt::ClassDef(class) = stmt else {
        return None;
    };
    (class.arguments.is_none()
        && class.type_params.is_none()
        && matches!(&class.decorator_list[..], [])
        && class.body.iter().all(|stmt| match stmt {
            Stmt::FunctionDef(method) => {
                !Identifier::as_str(&method.name).starts_with("__")
                    && matches!(&method.decorator_list[..], [])
                    && method.type_params.is_none()
                    && method.returns.is_none()
                    && method
                        .parameters
                        .posonlyargs
                        .iter()
                        .chain(&method.parameters.args)
                        .chain(&method.parameters.kwonlyargs)
                        .all(|item| item.default.is_none() && item.parameter.annotation.is_none())
                    && method.parameters.vararg.is_none()
                    && method.parameters.kwarg.is_none()
            }
            Stmt::Pass(_) => true,
            Stmt::Expr(stmt) => matches!(&*stmt.value, Expr::StringLiteral(_)),
            _ => false,
        }))
    .then_some(class)
}

fn method_name(stmt: &Stmt) -> Option<&str> {
    match stmt {
        Stmt::FunctionDef(method) => Some(method.name.as_str()),
        _ => None,
    }
}

struct Pair<'a> {
    method: &'a ExprCall,
    constructor: &'a ExprCall,
    local: Option<&'a str>,
    name: &'a str,
    tail: &'a [Stmt],
}

/// No statement runs before the constructor or between it and the member call.
fn pair(source: &StmtFunctionDef) -> Option<Pair<'_>> {
    let (first, tail) = source.body.split_first()?;
    let binding = constructor_binding(first);
    let (statement, tail) = if binding.is_some() {
        tail.split_first()?
    } else {
        (first, tail)
    };
    let value = match statement {
        Stmt::Return(returned) if tail.is_empty() => returned.value.as_deref()?,
        Stmt::Expr(item) if !tail.is_empty() => &item.value,
        Stmt::Assign(item) if !tail.is_empty() && matches!(&item.targets[..], [Expr::Name(_)]) => {
            &item.value
        }
        _ => return None,
    };
    let Expr::Call(method) = value else {
        return None;
    };
    let Expr::Attribute(member) = &*method.func else {
        return None;
    };
    let (constructor, local) = match (&*member.value, binding) {
        (Expr::Call(call), None) => (call, None),
        (Expr::Name(receiver), Some((name, call))) if Name::as_str(&receiver.id) == name => {
            (call, Some(name))
        }
        _ => return None,
    };
    (Arguments::is_empty(&method.arguments)
        && Arguments::is_empty(&constructor.arguments)
        && matches!(&*constructor.func, Expr::Name(_)))
    .then_some(Pair {
        method,
        constructor,
        local,
        name: member.attr.as_str(),
        tail,
    })
}

fn constructor_binding(stmt: &Stmt) -> Option<(&str, &ExprCall)> {
    let Stmt::Assign(assign) = stmt else {
        return None;
    };
    let ([Expr::Name(local)], Expr::Call(call)) = (&assign.targets[..], assign.value.as_ref())
    else {
        return None;
    };
    matches!(call.func.as_ref(), Expr::Name(_)).then_some((Name::as_str(&local.id), call))
}
