// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Direct lexical calls to module functions: inside one crate target, and into the library of
//! the reason when a call names a function of another crate (AD-3425).

use std::collections::BTreeMap;

use archkeel_facts::data::CallData;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::nested::{CallOperation, WrittenCallTarget};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, EvidenceClass, Status};
use archkeel_facts::{CallFact, Record, SymbolFact};

use crate::builder::Builder;
use crate::definitions::{Call, Definition, Form, Owner};
use crate::resolve::{classify, Found, Named};
use crate::scan::{Site, Via};
use crate::site::call_line_matches;
use crate::symbols::{id, item_name};
use crate::tree::Module;
use crate::workspace::Workspace;

struct Function<'a> {
    module: &'a Module,
    definition: &'a Definition,
    name: String,
}

fn inherent_methods<'a>(module: &'a Module, call: &Call) -> Option<(Function<'a>, Function<'a>)> {
    let proof = call.self_method.as_ref()?;
    if module.gated || !module.scan.has_exact_item(&call.scope, &proof.type_name) {
        return None;
    }
    let mut types = module.scan.definitions.iter().filter(|definition| {
        definition.owner == Owner::Module
            && definition.scope == call.scope
            && definition.name == proof.type_name
            && matches!(definition.form, Form::Struct | Form::Enum | Form::Alias)
    });
    let ty = types.next()?;
    if types.next().is_some() || !matches!(ty.form, Form::Struct | Form::Enum) {
        return None;
    }
    let type_path = item_name(&module.module, ty);
    let definition = |site: &Site| {
        let def = module.scan.definitions.iter().find(|def| {
            def.form == Form::Function
                && def.receiver
                && def.scope == call.scope
                && def.site == *site
                && matches!(&def.owner, Owner::Impl(Some(ty)) if ty == &proof.type_name)
        })?;
        Some(Function {
            module,
            definition: def,
            name: format!("{type_path}.{}", def.name),
        })
    };
    Some((definition(&proof.source)?, definition(&proof.target)?))
}

type Functions<'a> = BTreeMap<(usize, String, String), Function<'a>>;
type Uses<'a> = BTreeMap<(&'a [String], &'a str), Option<&'a [String]>>;

impl Builder {
    pub(crate) fn calls(&mut self, workspace: &Workspace, modules: &[Module]) {
        let unique = self
            .symbols
            .iter()
            .filter_map(|symbol| match symbol.payload() {
                SymbolFact::Function(data) if data.source_binding_unique == Some(true) => {
                    Some(FactId::as_str(symbol.fact_id()))
                }
                _ => None,
            })
            .collect::<std::collections::BTreeSet<_>>();
        let functions: Functions<'_> = modules
            .iter()
            .filter(|module| !module.gated)
            .flat_map(|module| functions_in(module, &unique))
            .collect();
        let mut module_counts = BTreeMap::new();
        for module in modules {
            *module_counts.entry(module.module.as_str()).or_insert(0) += 1;
        }
        for module in modules {
            let uses = direct_uses(module);
            let unique_root = module_counts.get(module.target.as_str()) == Some(&1);
            for call in module.scan.call_sites() {
                self.call(module, call, (&functions, &uses, workspace), unique_root);
            }
        }
        self.calls.sort_by(|a, b| a.fact_id().cmp(b.fact_id()));
    }

    fn call(
        &mut self,
        module: &Module,
        call: &Call,
        (functions, uses, workspace): (&Functions<'_>, &Uses<'_>, &Workspace),
        unique_root: bool,
    ) {
        let scope = qualified(&module.module, &call.scope);
        let methods = inherent_methods(module, call);
        let owner = methods
            .as_ref()
            .map(|(source, _)| source.name.clone())
            .or_else(|| {
                call.owner
                    .as_ref()
                    .map(|(name, _)| format!("{scope}.{name}"))
            });
        let source = methods.as_ref().map(|(source, _)| source).or_else(|| {
            owner
                .as_ref()
                .and_then(|name| functions.get(&key(module, name.clone())))
        });
        let target = match &methods {
            Some((_, target)) => Ok(target),
            None if call.self_method.is_some() => {
                Err("The inherent impl has no unique local nominal type")
            }
            None => target(module, call, (&scope, source), (functions, uses, workspace)),
        };
        let (status, targets, reason) = match target {
            Ok(found) => (Status::Resolved, vec![found.name.clone()], None),
            Err(reason) => (Status::Unresolved, Vec::new(), Some(reason.to_owned())),
        };
        let mut data = CallData::new(
            call.expression.clone(),
            (ModuleName::new(&module.module), owner.unwrap_or(scope)),
            status,
            targets,
        );
        data.reason = reason;
        data.source_file = Some(module.rel.clone());
        if let Some(source) = source {
            data.source_definition_id = Nullable::Value(FactId::new(id(
                &module.module,
                &source.name,
                source.definition,
            )));
        }
        if let Ok(target) = target {
            let evidence = self.cite(&target.module.rel, &target.definition.site);
            data.target_evidence_ids = Some(vec![EvidenceId::new(evidence)]);
        }
        let site = &call.site;
        let identity = call_id(&module.module, &module.rel, call);
        let anchor = if call.callee.is_some() {
            self.cite_span(&module.rel, site)
        } else {
            EvidenceId::new(self.cite(&module.rel, site))
        };
        let mut evidence_ids = vec![anchor];
        let operation = if methods.is_some() {
            CallOperation::SelfReceiver
        } else {
            CallOperation::FunctionPath
        };
        evidence_ids.extend(
            self.written_call(
                module,
                (&identity, call),
                (
                    target.ok().filter(|found| {
                        unique_root && found.module.crate_index == module.crate_index
                    }),
                    operation,
                ),
                &mut data,
            ),
        );
        self.calls.push(Record {
            id: identity,
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("Call to {}", call.expression),
            subjects: vec![module.module.clone()],
            evidence_ids,
            fact_ids: Vec::new(),
            data: CallFact::Calls(data),
        });
    }

    fn written_call(
        &mut self,
        module: &Module,
        (identity, call): (&FactId, &Call),
        (target, operation): (Option<&Function<'_>>, CallOperation),
        data: &mut CallData,
    ) -> Option<EvidenceId> {
        let callee = call.callee.as_ref()?;
        if let Some(target) = target.filter(|found| {
            callee.line == call.site.line
                && callee.end_line == call.site.line
                && call_line_matches(&call.site.excerpt, callee.column, &callee.excerpt)
                && operation_matches(
                    operation,
                    &callee.excerpt,
                    (&data.expression, &data.source_scope, &module.target),
                    &found.name,
                )
        }) {
            let definition_id =
                FactId::new(id(&target.module.module, &target.name, target.definition));
            let source_root = ModuleName::new(&module.target);
            let expression_evidence_id = self.cite_call_span(
                &module.rel,
                callee,
                identity,
                (&definition_id, &source_root, operation),
            );
            data.written_target = Some(WrittenCallTarget {
                definition_id,
                expression_evidence_id: expression_evidence_id.clone(),
                source_root,
                operation,
            });
            return Some(expression_evidence_id);
        }
        Some(self.cite_span(&module.rel, callee))
    }
}

pub(crate) fn call_id(module: &str, path: &str, call: &Call) -> FactId {
    FactId::new(stable_id(
        "RSCALL",
        &[
            Part::Text(module),
            Part::Text(path),
            Part::Number(call.site.line),
            Part::Number(call.site.column),
            Part::Number(call.site.end_line),
            Part::Number(call.end_column),
        ],
    ))
}

/// Bind the written operation to the published callee without looking up a name.
pub(crate) fn operation_matches(
    operation: CallOperation,
    text: &str,
    (expression, source, root): (&str, &str, &str),
    target: &str,
) -> bool {
    let Some((_, name)) = target.rsplit_once('.') else {
        return false;
    };
    match operation {
        CallOperation::FunctionPath => {
            let Some(path) = text.strip_suffix('(') else {
                return false;
            };
            let written = path.split("::").map(identifier);
            path.rsplit("::").next().map(identifier) == Some(name)
                && written.eq(expression.split("::"))
                && function_path_matches(expression, source, root, target)
        }
        CallOperation::SelfReceiver => text.split_once('.').is_some_and(|(receiver, method)| {
            receiver.trim() == "self" && identifier(method) == name && name == expression
        }),
    }
}

fn function_path_matches(expression: &str, source: &str, root: &str, target: &str) -> bool {
    let Some((scope, _)) = source.rsplit_once('.') else {
        return false;
    };
    let path: Vec<_> = expression.split("::").map(str::to_owned).collect();
    rooted(root, scope, &path)
        .map_or_else(|| qualified(scope, &path) == target, |path| path == target)
}

fn identifier(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix("r#").unwrap_or(text)
}

fn functions_in<'m, 'a>(
    module: &'m Module,
    unique: &'a std::collections::BTreeSet<&str>,
) -> impl Iterator<Item = ((usize, String, String), Function<'m>)> + 'a
where
    'm: 'a,
{
    module
        .scan
        .definitions
        .iter()
        .filter_map(move |definition| {
            if definition.form != Form::Function
                || definition.owner != Owner::Module
                || !module
                    .scan
                    .has_function(&definition.scope, &definition.name)
            {
                return None;
            }
            let name = item_name(&module.module, definition);
            unique
                .contains(id(&module.module, &name, definition).as_str())
                .then(|| {
                    (
                        key(module, name.clone()),
                        Function {
                            module,
                            definition,
                            name,
                        },
                    )
                })
        })
}

fn key(module: &Module, name: String) -> (usize, String, String) {
    (module.crate_index, module.target.clone(), name)
}

fn qualified(base: &str, names: &[String]) -> String {
    names
        .iter()
        .fold(base.to_owned(), |base, name| format!("{base}.{name}"))
}

fn rooted(target: &str, scope: &str, path: &[String]) -> Option<String> {
    let (first, rest) = path.split_first()?;
    if rest.is_empty() {
        return None;
    }
    match first.as_str() {
        "crate" => Some(qualified(target, rest)),
        "self" => Some(qualified(scope, rest)),
        "super" => {
            let mut rest = path;
            let mut parent = scope;
            while let [name, remaining @ ..] = rest {
                if name != "super" {
                    return Some(qualified(parent, rest));
                }
                if parent == target {
                    return None;
                }
                parent = parent.rsplit_once('.')?.0;
                rest = remaining;
            }
            None
        }
        _ => None,
    }
}

fn target<'a, 'm>(
    module: &'m Module,
    call: &Call,
    (scope, source): (&str, Option<&Function<'_>>),
    (functions, uses, workspace): (&'a Functions<'m>, &Uses<'_>, &Workspace),
) -> Result<&'a Function<'m>, &'static str> {
    if let Some(reason) = call.reason {
        return Err(reason);
    }
    if source.is_none() {
        return Err("The enclosing function has no unique unconditional definition");
    }
    let missing = "The path does not name one unconditional function in this crate target";
    let local = if let [name] = &call.path[..] {
        functions
            .get(&key(module, format!("{scope}.{name}")))
            .or_else(|| {
                let alias = uses
                    .get(&(Vec::as_slice(&call.scope), name.as_str()))
                    .and_then(|path| rooted(&module.target, scope, (*path)?))?;
                functions.get(&key(module, alias))
            })
    } else {
        rooted(&module.target, scope, &call.path)
            .or_else(|| relative(module, scope, call, uses))
            .and_then(|path| functions.get(&key(module, path)))
    };
    match local {
        Some(function) => Ok(function),
        None if through_dependency(module, call, uses, workspace) => Err(CROSS_CRATE),
        None => Err(missing),
    }
}

/// The reason of a call into another crate. A name does not prove the target there: a glob, a
/// macro, an attribute or a manifest path can bind the name to another item. A target in another
/// crate is published only when the compiler evidence proves it (AD-3425).
const CROSS_CRATE: &str =
    "cross_crate_target_not_proven: the target is in another crate and no compiler evidence proves it";

/// Whether the call starts with a dependency of the manifest, written or reached by a `use`.
fn through_dependency(
    module: &Module,
    call: &Call,
    uses: &Uses<'_>,
    workspace: &Workspace,
) -> bool {
    let Some(krate) = workspace.crates.get(module.crate_index) else {
        return false;
    };
    let Some(head) = call.path.first() else {
        return false;
    };
    let first = match uses.get(&(Vec::as_slice(&call.scope), head.as_str())) {
        Some(Some(path)) => path.first(),
        Some(None) => None,
        None if call.path.len() > 1 => Some(head),
        None => None,
    };
    first.is_some_and(|name| {
        matches!(
            classify(name, krate, &module.scan.shadows, false),
            Some(Found::Edge(Named::Package { .. } | Named::Registry(_)))
        )
    })
}

fn relative(module: &Module, scope: &str, call: &Call, uses: &Uses<'_>) -> Option<String> {
    let [head, rest @ ..] = Vec::as_slice(&call.path) else {
        return None;
    };
    if matches!(String::as_str(head), "crate" | "self" | "super")
        || module.scan.conditional_bindings.contains(head)
        || module
            .scan
            .module_counts
            .get(&(call.scope.clone(), head.clone()))
            != Some(&1)
    {
        return None;
    }
    let prefix = match uses.get(&(Vec::as_slice(&call.scope), String::as_str(head))) {
        Some(path) => rooted(&module.target, scope, (*path)?)?,
        None => format!("{scope}.{head}"),
    };
    Some(qualified(&prefix, rest))
}

fn direct_uses(module: &Module) -> Uses<'_> {
    let scan = &module.scan;
    let mut uses = Uses::new();
    for reference in &scan.references {
        let Via::Use {
            binding: Some(binding),
            block: false,
            ..
        } = &reference.via
        else {
            continue;
        };
        if reference.absolute
            || reference.in_macro.is_some()
            || scan.conditional_bindings.contains(binding)
        {
            continue;
        }
        uses.entry((Vec::as_slice(&reference.scope), String::as_str(binding)))
            .and_modify(|path| *path = None)
            .or_insert(Some(Vec::as_slice(&reference.names)));
    }
    uses
}

#[cfg(test)]
#[path = "../tests/unit/cross_crate_calls_tests.rs"]
mod cross_crate_calls_tests;

#[cfg(test)]
#[path = "../tests/unit/calls_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/self_method_tests.rs"]
mod self_method_tests;
