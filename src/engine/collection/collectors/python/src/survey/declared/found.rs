// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What one module declares, for the writer of the declarations and the writer of the sites.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::{CallData, ReferenceData};
use archkeel_facts::envelope::{DirectCall, FileFact, ProcessLaunch};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::vocab::Area;
use archkeel_facts::{FactData, Record, SymbolFact};
use ruff_python_ast::{Expr, ExprCall, StmtFunctionDef};
use ruff_text_size::{Ranged, TextRange};

/// A written call or read. It becomes a record when its target is known.
pub(in crate::survey) struct Site<D> {
    pub id: FactId,
    pub evidence: EvidenceId,
    pub data: D,
    pub(super) title: String,
    pub(super) subjects: Vec<String>,
}

impl<D> Site<D> {
    pub(in crate::survey) fn record<F>(self, fact: impl FnOnce(D) -> F) -> Record<F> {
        Record::fact(
            self.id,
            Area::Source,
            self.title,
            self.subjects,
            vec![self.evidence],
            fact(self.data),
        )
    }
}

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
    pub(in crate::survey) code: Option<CodeBodies>,
    pub(super) aliases: Vec<Alias<'m>>,
}

/// Keep navigation-only bodies out of the verified declaration and member indexes.
#[derive(Default)]
pub(in crate::survey) struct CodeBodies {
    pub symbols: Vec<Record<SymbolFact>>,
    pub sites: Sites,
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
    pub calls: Vec<Site<CallData>>,
    call_spans: Vec<CallSpan>,
    pub references: Vec<Site<ReferenceData>>,
    attribute_spans: Vec<(usize, String, TextRange)>,
    /// The members outside the project that written imports name, by call.
    pub outside: HashMap<FactId, String>,
    pub direct: Vec<DirectCall>,
    /// The written functions of each module, also those without a record.
    pub(super) functions: HashMap<String, Vec<String>>,
    pub launches: Vec<ProcessLaunch>,
}

struct CallSpan {
    file: String,
    callee: Option<TextRange>,
    dead: bool,
}

/// Records by the file and the byte range of a name.
type SpanIndex<'a, D> = HashMap<(&'a str, usize, usize), &'a Site<D>>;

pub(in crate::survey) struct CallIndex<'a> {
    pub(in crate::survey) sites: &'a Sites,
    /// `None` marks a recorded call in dead code: it has a record, but no link.
    pub(in crate::survey) by_callee: HashMap<(&'a str, usize, usize), Option<&'a Site<CallData>>>,
}

pub(super) fn written_name(call: &ExprCall) -> Option<String> {
    match call.func.as_ref() {
        Expr::Name(name) => Some(name.id.to_string()),
        Expr::Attribute(attr) => Some(attr.attr.to_string()),
        _ => None,
    }
}

pub(in crate::survey) fn callee_range(call: &ExprCall) -> Option<TextRange> {
    match call.func.as_ref() {
        Expr::Name(name) => Some(name.range()),
        Expr::Attribute(attr) => Some(attr.attr.range()),
        _ => None,
    }
}

/// The key of a written name: its file and its byte range.
pub(in crate::survey) fn place(file: &str, span: TextRange) -> (&str, usize, usize) {
    (file, span.start().to_usize(), span.end().to_usize())
}

impl Sites {
    pub(in crate::survey) fn record_call(
        &mut self,
        rel: &str,
        call: &ExprCall,
        record: Site<CallData>,
        dead: bool,
    ) {
        self.call_spans.push(CallSpan {
            file: rel.to_owned(),
            callee: callee_range(call),
            dead,
        });
        self.calls.push(record);
    }

    pub(super) fn record_attribute(
        &mut self,
        rel: &str,
        member: &impl Ranged,
        record: Site<ReferenceData>,
    ) {
        let index = self.references.len();
        self.attribute_spans
            .push((index, rel.to_owned(), member.range()));
        self.references.push(record);
    }

    pub(in crate::survey) fn extend(&mut self, more: Self) {
        self.calls.extend(more.calls);
        self.call_spans.extend(more.call_spans);
        let offset = self.references.len();
        self.attribute_spans.extend(
            more.attribute_spans
                .into_iter()
                .map(|(index, file, span)| (offset + index, file, span)),
        );
        self.references.extend(more.references);
        self.outside.extend(more.outside);
        self.direct.extend(more.direct);
        self.functions.extend(more.functions);
        self.launches.extend(more.launches);
    }

    /// State in each file the functions that have no record of a function, a method or a property.
    pub(in crate::survey) fn list_functions(
        &mut self,
        files: &mut [FileFact],
        records: &[Record<SymbolFact>],
    ) {
        let mut recorded = HashSet::new();
        for record in records {
            match record.payload() {
                SymbolFact::Function(row) | SymbolFact::Method(row) => {
                    recorded.insert(row.qualified_name.clone());
                }
                SymbolFact::Class(row) => {
                    let fields = row.attribute_declarations.iter();
                    recorded.extend(fields.map(|f| format!("{}.{}", row.qualified_name, f.name)));
                }
                _ => {}
            }
        }
        for file in files {
            let mut names = self
                .functions
                .remove(file.module.as_str())
                .unwrap_or_default();
            names.retain(|name| !recorded.contains(&format!("{}.{name}", file.module.as_str())));
            names.sort_unstable();
            names.dedup();
            file.unrecorded_functions = names;
        }
    }

    /// The calls, each with its file.
    pub(in crate::survey) fn calls_mut(
        &mut self,
    ) -> impl Iterator<Item = (&str, &mut Site<CallData>)> {
        let files = self.call_spans.iter().map(|span| span.file.as_str());
        files.zip(&mut self.calls)
    }

    /// Give each written attribute read and its file to `change`.
    pub(in crate::survey) fn change_attributes(
        &mut self,
        mut change: impl FnMut(&str, &mut Site<ReferenceData>),
    ) {
        for (index, file, _) in &self.attribute_spans {
            change(file, &mut self.references[*index]);
        }
    }

    pub(in crate::survey) fn callee_ranges(&self) -> impl Iterator<Item = TextRange> + '_ {
        self.call_spans.iter().filter_map(|span| span.callee)
    }

    pub(super) fn attribute_ranges(&self) -> impl Iterator<Item = TextRange> + '_ {
        self.attribute_spans.iter().map(|(_, _, span)| *span)
    }

    /// The written attribute reads by the file and the byte range of the member name.
    pub(in crate::survey) fn attributes(&self) -> SpanIndex<'_, ReferenceData> {
        self.attribute_spans
            .iter()
            .map(|(index, file, span)| (place(file, *span), &self.references[*index]))
            .collect()
    }

    pub(in crate::survey) fn index<'a>(&'a self, code: &'a CodeBodies) -> CallIndex<'a> {
        let by_callee = [self, &code.sites]
            .into_iter()
            .flat_map(|sites| sites.call_spans.iter().zip(&sites.calls))
            .filter_map(|(span, call)| {
                let key = place(&span.file, span.callee?);
                Some((key, (!span.dead).then_some(call)))
            })
            .collect();
        CallIndex {
            sites: self,
            by_callee,
        }
    }
}
