// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What one module declares, for the writer of the declarations and the writer of the sites.

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::{DirectCall, ProcessLaunch};
use archkeel_facts::ids::FactId;
use archkeel_facts::{CallFact, FactData, Record, ReferenceFact, SymbolFact};
use ruff_python_ast::{Expr, StmtFunctionDef};

use ruff_python_ast::ExprCall;
use ruff_text_size::Ranged;

/// A function or method with a record: the scope of its sites (AD-520).
pub(crate) struct Source<'m> {
    pub node: &'m StmtFunctionDef,
    pub qualname: String,
    pub id: String,
    pub is_method: bool,
    /// Names hidden by the class body or by the callable's type parameters.
    pub annotation_hidden: HashSet<String>,
    /// The `__slots__` entries of the class of a method; `None` when the body computes them, and
    /// empty for a function (#1523).
    pub slots: Option<HashSet<String>>,
}

/// Sole annotated fields retained until imports are resolved across modules.
pub(super) struct ClassFields<'m> {
    pub owner: String,
    pub hidden: HashSet<String>,
    pub annotations: Vec<(&'m str, &'m Expr)>,
}

/// A written alias needs the imports and nested classes of the complete index.
pub(super) struct Alias<'m> {
    pub name: &'m str,
    pub value: &'m Expr,
}

/// What one module declares: its records and the sources of its sites.
#[derive(Default)]
pub(crate) struct Found<'m> {
    /// The index of the module in the survey.
    pub index: usize,
    pub records: Vec<Record<SymbolFact>>,
    pub sources: Vec<Source<'m>>,
    pub(super) fields: Vec<ClassFields<'m>>,
    pub(super) aliases: Vec<Alias<'m>>,
}

/// A class, function or value directly under its module.
pub(super) fn top_level(record: &Record<SymbolFact>) -> bool {
    let fields = record.payload().fields();
    let (Some(name), Some(Some(module))) = (fields.qualified_name, fields.module) else {
        return false;
    };
    name.strip_prefix(module)
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|rest| !rest.contains('.'))
}

#[derive(Default)]
pub(in crate::survey) struct Sites {
    pub calls: Vec<Record<CallFact>>,
    pub call_spans: Vec<(String, usize, usize)>,
    pub dead_calls: HashSet<FactId>,
    pub references: Vec<Record<ReferenceFact>>,
    pub dead: HashSet<String>,
    pub direct: Vec<DirectCall>,
    pub launches: Vec<ProcessLaunch>,
}

pub(in crate::survey) struct CallIndex<'a> {
    pub(in crate::survey) sites: &'a Sites,
    pub(in crate::survey) by_evidence: HashMap<&'a str, &'a Record<CallFact>>,
    pub(in crate::survey) by_span: HashMap<(&'a str, usize, usize), &'a Record<CallFact>>,
}

impl Sites {
    pub(in crate::survey) fn record_call(
        &mut self,
        rel: &str,
        call: &ExprCall,
        record: Record<CallFact>,
        dead: bool,
    ) {
        if dead {
            self.dead
                .extend(record.evidence_ids.iter().map(|id| id.as_str().to_owned()));
            self.dead_calls.insert(record.fact_id().clone());
        }
        self.call_spans.push((
            rel.to_owned(),
            call.start().to_usize(),
            call.end().to_usize(),
        ));
        self.calls.push(record);
    }

    pub(in crate::survey) fn extend(&mut self, more: Self) {
        self.calls.extend(more.calls);
        self.call_spans.extend(more.call_spans);
        self.dead_calls.extend(more.dead_calls);
        self.references.extend(more.references);
        self.dead.extend(more.dead);
        self.direct.extend(more.direct);
        self.launches.extend(more.launches);
    }

    pub(in crate::survey) fn index(&self) -> CallIndex<'_> {
        let by_evidence = self
            .calls
            .iter()
            .filter_map(|call| call.evidence_ids.first().map(|id| (id.as_str(), call)))
            .collect();
        let by_span = self
            .call_spans
            .iter()
            .zip(&self.calls)
            .map(|((rel, start, end), call)| ((rel.as_str(), *start, *end), call))
            .collect();
        CallIndex {
            sites: self,
            by_evidence,
            by_span,
        }
    }
}
