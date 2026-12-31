// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The record of each written call, and the match of its written operation with its callee.

use std::collections::BTreeSet;

use archkeel_facts::data::CallData;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::nested::{CallOperation, WrittenCallTarget};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{Area, EvidenceClass, Status};
use archkeel_facts::{CallFact, Record};

use crate::builder::Builder;
use crate::definitions::{Call, CallSyntax, Owner};
use crate::scan::{Site, UNREAD_INCLUDE};
use crate::site::call_line_matches;
use crate::tree::Module;
use crate::workspace::Workspace;
use crate::written_paths::{qualified, rooted, Function, ModulePaths, Resolution};

impl Builder {
    pub(crate) fn calls(&mut self, workspace: &Workspace, modules: &[Module]) {
        let paths = self.written_paths(workspace, modules);
        let defs = modules.iter().flat_map(|module| &module.scan.macro_defs);
        let macros: BTreeSet<_> = defs.map(|def| def.name.as_str()).collect();
        // Compiler facts decide each call that they hold: a written name stays open only without them.
        let written = self.facts_missing.is_some();
        let calls = modules.iter().map(|module| &module.scan.calls);
        let bodies = calls.flat_map(|calls| &calls.trait_bodies);
        let bodies = bodies.map(|body| body.name.as_str());
        let defs = || modules.iter().flat_map(|module| &module.scan.definitions);
        let members = defs().filter(|def| matches!(def.owner, Owner::Trait(_)));
        let traits: BTreeSet<_> = bodies.chain(members.map(|def| def.name.as_str())).collect();
        let mut named: BTreeSet<_> = defs().map(|def| def.name.as_str()).collect();
        named.extend(macros.iter().chain(&traits).copied());
        for module in modules {
            let names = paths.of(module);
            let open_name = |call: &'_ Call| match &call.syntax {
                CallSyntax::Function(name) => (name.clone())
                    .filter(|name| !names.outside(call) || traits.contains(name.as_str())),
                CallSyntax::Method(_) => Some(call.expression.clone()),
                CallSyntax::Macro(name) => name.clone().filter(|n| macros.contains(n.as_str())),
            };
            for call in module.scan.call_sites() {
                let found = names.resolve(call);
                let open = (written && found.target.is_err())
                    .then(|| open_name(call))
                    .flatten();
                self.call(&names, call, &found, open);
            }
            // No call of these is sure: only a name of the workspace is evidence.
            let unproven = |call| {
                let open = open_name(call).filter(|name| named.contains(name.as_str()));
                let found = names.resolve(call);
                (found.target.is_err() && open.is_some()).then_some((call, found, open))
            };
            let loose = module.scan.calls.loose.iter().filter(|_| written);
            for (call, found, open) in loose.filter_map(unproven) {
                self.call(&names, call, &found, open);
            }
        }
    }

    /// The scan cannot read a path with a parameter or a group in macro tokens. Only the compiler can,
    /// at each call that it expanded: the module of any other call and of its macro stay open.
    pub(crate) fn unread_macros(&mut self, modules: &[Module]) {
        let defs = modules.iter().flat_map(|module| {
            let defs = module.scan.macro_defs.iter();
            defs.map(move |def| (module, def))
        });
        let unread: Vec<_> = defs.filter(|(_, def)| def.unread_path).collect();
        let written = self.facts_missing.is_some();
        for (module, def) in unread.iter().filter(|(_, def)| written || def.unread_group) {
            self.unread_macro(&def.name, (module, &def.site), module);
        }
        let calls = modules.iter().flat_map(|module| {
            let calls = module.scan.call_sites().iter();
            let calls = calls.chain(&module.scan.calls.loose);
            calls.map(move |call| (module, call))
        });
        for (module, call) in calls {
            let CallSyntax::Macro(Some(name)) = &call.syntax else {
                continue;
            };
            if name == "include" {
                let evidence = self.cite(&module.rel, &call.site);
                self.gap(UNREAD_INCLUDE, Some(&evidence), &module.module);
            }
            let place = (module.rel.clone(), call.site.line, call.site.column);
            let mut saw_read = false;
            let mut vetoed = false;
            for state in self
                .type_reach
                .iter()
                .filter_map(|facts| facts.macro_states.get(&place))
            {
                saw_read |= *state;
                vetoed |= !*state;
            }
            if saw_read && !vetoed {
                continue;
            }
            let place = (call.site.line, call.site.column);
            if module.scan.unread_calls.contains(&place) {
                self.unread_macro(name, (module, &call.site), module);
            }
            for (owner, _) in unread.iter().filter(|(_, def)| def.name == *name) {
                self.unread_macro(name, (module, &call.site), owner);
            }
        }
    }

    fn unread_macro(&mut self, name: &str, (module, site): (&Module, &Site), owner: &Module) {
        let reason = format!("The scan cannot read all paths in macro {name}");
        let evidence = self.cite(&module.rel, site);
        let sources = [module.module.as_str(), &owner.module];
        self.edges_gap((&reason, &module.module), &sources, Some(&evidence));
    }

    pub(crate) fn call(
        &mut self,
        names: &ModulePaths<'_>,
        call: &Call,
        found: &Resolution<'_>,
        open_name: Option<String>,
    ) {
        let module = names.module;
        let (status, targets) = match &found.target {
            Ok(target) => (Status::Resolved, vec![target.name.clone()]),
            Err(_) => (Status::Unresolved, Vec::new()),
        };
        let mut data = CallData::new(
            call.expression.clone(),
            (ModuleName::new(&module.module), found.owner.clone()),
            status,
            targets,
        );
        let open = found.target.as_ref().err();
        data.reason = open.map(|why| why.reason().to_owned());
        data.open_name = open_name;
        data.source_file = Some(module.rel.clone());
        if let Some(source) = &found.source {
            data.source_definition_id = Nullable::Value(source.id());
        }
        if let Ok(target) = &found.target {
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
        evidence_ids.extend(self.written_call(
            module,
            (&identity, call),
            (proven_target(names, call, found), found.operation),
            &mut data,
        ));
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
        if let Some(target) = target {
            let definition_id = target.id();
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

/// The witness of a call whose written operation names the target.
pub(crate) fn proven_target<'r, 'a>(
    names: &ModulePaths<'a>,
    call: &Call,
    found: &'r Resolution<'a>,
) -> Option<&'r Function<'a>> {
    let callee = call.callee.as_ref()?;
    names.witness(found).filter(|target| {
        callee.line == call.site.line
            && callee.end_line == call.site.line
            && call_line_matches(&call.site.excerpt, callee.column, &callee.excerpt)
            && operation_matches(
                found.operation,
                &callee.excerpt,
                (&call.expression, &found.owner, &names.module.target),
                &target.name,
            )
    })
}

/// Open a call again when an analyzer contradicts its written path. The caller and the site stay.
pub(crate) fn withdraw_written_target(record: &mut Record<CallFact>) {
    let CallFact::Calls(data) = &mut record.data else {
        return;
    };
    let Some(written) = data.written_target.take() else {
        return;
    };
    record
        .evidence_ids
        .retain(|id| *id != written.expression_evidence_id);
    data.status = Status::Unresolved;
    data.targets.clear();
    data.candidate_count = 0;
    data.target_evidence_ids = None;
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

#[cfg(test)]
#[path = "../tests/unit/cross_crate_calls_tests.rs"]
mod cross_crate_calls_tests;

#[cfg(test)]
#[path = "../tests/unit/calls_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/self_method_tests.rs"]
mod self_method_tests;
