// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Source-level same-class `self.<method>()` navigation (`NavigationBinding::Receiver`).
//!
//! Kept alongside `ty_navigation` for cases where syntactic receiver binding applies without a
//! mutation-free class proof (`AD-4407` / `S-03`).

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::SourceCallCandidate;
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::{vocab::Status, CallFact, FactData, Record, SymbolFact};
use ruff_python_ast::{Expr, ExprCall, Identifier, Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::Ranged;

use super::bound::Bound;
use super::declared::scope::Uses;
use crate::module::{EvidenceMap, Module};

fn receiver(node: &StmtFunctionDef) -> Option<&str> {
    let first = node
        .parameters
        .posonlyargs
        .iter()
        .chain(&node.parameters.args)
        .next()?;
    let name = first.parameter.name.as_str();
    let instance_method = node.decorator_list.is_empty()
        && !matches!(
            node.name.as_str(),
            "__init_subclass__" | "__class_getitem__" | "__new__"
        )
        && !Bound::of(&node.body).names().contains(name);
    instance_method.then_some(name)
}

pub(super) fn collect(
    modules: &[Module],
    index: &super::declared::found::CallIndex<'_>,
    symbols: &[Record<SymbolFact>],
    evidence: &mut EvidenceMap,
) -> (Vec<SourceCallCandidate>, bool) {
    let sites = index.sites;
    let definition_ids: HashMap<_, _> = symbols
        .iter()
        .filter(|row| {
            matches!(
                row.payload(),
                SymbolFact::Class(_) | SymbolFact::Function(_) | SymbolFact::Method(_)
            )
        })
        .filter_map(|row| Some((row.payload().fields().qualified_name?, row.fact_id())))
        .collect();
    let mut candidates = Vec::new();
    let mut complete = true;
    for module in modules {
        let bound = Bound::of(&module.tree.body);
        let mut walk = Calls {
            module,
            index,
            definition_ids: &definition_ids,
            complete: &mut complete,
            evidence,
            candidates: &mut candidates,
        };
        for statement in &module.tree.body {
            let Stmt::ClassDef(class) = statement else {
                continue;
            };
            if bound.sole(class.name.as_ref(), statement.start()) {
                walk.methods(class);
            }
        }
    }
    let direct: HashSet<_> = sites.direct.iter().map(|(site, _, _)| site).collect();
    let proven: HashSet<_> = sites
        .calls
        .iter()
        .filter_map(|record| {
            if !direct.contains(record.fact_id()) {
                return None;
            }
            let CallFact::Calls(data) = record.payload() else {
                return None;
            };
            let [target] = &data.targets[..] else {
                return None;
            };
            (data.status == Status::Resolved).then_some((record.evidence_ids.first()?, target))
        })
        .collect();
    candidates.retain(|c| !proven.contains(&(&c.call_evidence, &c.target)));
    (candidates, complete)
}

struct Calls<'m, 'a> {
    module: &'m Module,
    index: &'a super::declared::found::CallIndex<'a>,
    definition_ids: &'a HashMap<&'a str, &'a FactId>,
    complete: &'a mut bool,
    evidence: &'a mut EvidenceMap,
    candidates: &'a mut Vec<SourceCallCandidate>,
}

impl<'m> Calls<'m, '_> {
    fn methods(&mut self, class: &StmtClassDef) {
        if !matches!(&class.decorator_list[..], [])
            || class
                .arguments
                .as_ref()
                .is_some_and(|args| !matches!(&args.keywords[..], []))
        {
            return;
        }
        let bound = Bound::of(&class.body);
        let methods: HashMap<&str, _> = class
            .body
            .iter()
            .filter_map(|stmt| match stmt {
                Stmt::FunctionDef(method)
                    if matches!(&method.decorator_list[..], [])
                        && bound.sole(method.name.as_ref(), method.start()) =>
                {
                    Some((method.name.as_ref(), method))
                }
                _ => None,
            })
            .collect();
        // Walk in source order even when method lookup uses a hash table.
        for stmt in &class.body {
            let Stmt::FunctionDef(method) = stmt else {
                continue;
            };
            if !methods.contains_key(method.name.as_ref()) {
                continue;
            }
            let Some(receiver) = receiver(method) else {
                continue;
            };
            self.method_calls(class, receiver, Uses::of(method), &methods);
        }
    }

    fn method_calls(
        &mut self,
        class: &StmtClassDef,
        receiver: &str,
        uses: Uses<'_>,
        methods: &HashMap<&str, &StmtFunctionDef>,
    ) {
        for (call, dead) in uses.calls {
            let Expr::Attribute(attr) = &*call.func else {
                continue;
            };
            if dead || !matches!(&*attr.value, Expr::Name(name) if name.id == receiver) {
                continue;
            }
            let Some(target) = methods.get(attr.attr.as_ref()) else {
                continue;
            };
            let expression = format!("{receiver}.{}", attr.attr);
            let qualified = format!("{}.{}.{}", self.module.name, class.name, target.name);
            let Some(class_id) = self
                .definition_ids
                .get(format!("{}.{}", self.module.name, class.name).as_str())
            else {
                *self.complete = false;
                continue;
            };
            self.emit(
                call,
                expression,
                self.module,
                qualified,
                &target.name,
                NavigationBinding::Receiver {
                    class_id: (*class_id).clone(),
                },
            );
        }
    }

    fn emit(
        &mut self,
        call: &ExprCall,
        expression: String,
        target_module: &Module,
        target: String,
        declaration: &Identifier,
        binding: NavigationBinding,
    ) {
        let call_evidence = EvidenceId::new(self.module.evidence(self.evidence, call));
        if self.index.sites.dead.contains(call_evidence.as_str()) {
            return;
        }
        let (Some(record), Some(declaration_id)) = (
            self.index
                .by_evidence
                .get(call_evidence.as_str())
                .filter(|row| {
                    // Nested calls can share a start column and end line.
                    matches!(row.payload(), CallFact::Calls(data) if data.expression == expression)
                }),
            self.definition_ids.get(target.as_str()),
        ) else {
            *self.complete = false;
            return;
        };
        self.candidates.push(SourceCallCandidate {
            source_module: self.module.name.clone(),
            target_module: target_module.name.clone(),
            target,
            expression,
            call_evidence,
            declaration_evidence: EvidenceId::new(
                target_module.evidence(self.evidence, declaration),
            ),
            call_id: record.fact_id().clone(),
            declaration_id: (*declaration_id).clone(),
            binding,
            trust: NavigationTrust::Linked,
        });
    }
}

#[cfg(test)]
#[path = "../../tests/unit/survey/call_navigation_tests.rs"]
mod tests;
