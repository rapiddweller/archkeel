// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Shared record, evidence, visibility, and unique-id sink for TypeScript symbol emission.

use std::collections::{BTreeMap, HashSet};

use archkeel_facts::data::{Declared, GapEffect, ValueData};
use archkeel_facts::envelope::{Evidence, FileFact};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::VisibilityDetail;
use archkeel_facts::vocab::{Area, EvidenceClass};
use archkeel_facts::{GapFact, Record, SymbolFact};

use crate::source::Span;
use crate::symbols_types::MemberAccess;

/// Accumulates emitted symbol records, cited evidence, and symbol-level gaps without duplicate ids.
pub(crate) struct EmitSink<'a> {
    pub evidence: &'a mut BTreeMap<String, Evidence>,
    pub gaps: &'a mut BTreeMap<String, Record<GapFact>>,
    pub records: Vec<Record<SymbolFact>>,
    seen_ids: HashSet<String>,
}

impl<'a> EmitSink<'a> {
    pub(crate) fn new(
        evidence: &'a mut BTreeMap<String, Evidence>,
        gaps: &'a mut BTreeMap<String, Record<GapFact>>,
    ) -> Self {
        Self {
            evidence,
            gaps,
            records: Vec::new(),
            seen_ids: HashSet::new(),
        }
    }

    pub(crate) fn cite(&mut self, rel: &str, span: &Span) -> String {
        let evd = Evidence::at(rel, span.line, span.end_line, span.column, &span.excerpt);
        let id = evd.id.as_str().to_owned();
        self.evidence.entry(id.clone()).or_insert(evd);
        id
    }

    pub(crate) fn cite_signature_span(&mut self, rel: &str, span: &Span) -> Option<EvidenceId> {
        let lines = i64::try_from(span.excerpt.bytes().filter(|b| *b == b'\n').count()).ok()?;
        (span.line.checked_add(lines) == Some(span.end_line))
            .then(|| EvidenceId::new(self.cite(rel, span)))
    }

    pub(crate) fn unique_id(
        &mut self,
        prefix: &str,
        module: &str,
        qualified: &str,
        line: i64,
        column: i64,
    ) -> FactId {
        let mut candidate = stable_id(
            prefix,
            &[
                Part::Text(module),
                Part::Text(qualified),
                Part::Number(line),
                Part::Number(column),
            ],
        );
        let mut ordinal = 1_i64;
        while !self.seen_ids.insert(candidate.clone()) {
            candidate = stable_id(
                prefix,
                &[
                    Part::Text(module),
                    Part::Text(qualified),
                    Part::Number(line),
                    Part::Number(column),
                    Part::Number(ordinal),
                ],
            );
            ordinal += 1;
        }
        FactId::new(candidate)
    }

    pub(crate) fn push_symbol(
        &mut self,
        id: FactId,
        qualified: String,
        evidence_id: String,
        data: SymbolFact,
    ) {
        self.records.push(Record {
            id,
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("{qualified} declaration"),
            subjects: vec![qualified],
            evidence_ids: vec![EvidenceId::new(evidence_id)],
            fact_ids: Vec::new(),
            data,
        });
    }

    pub(crate) fn push_alias(
        &mut self,
        file: &FileFact,
        name: &str,
        target: Option<String>,
        spelling: &str,
        span: &Span,
    ) {
        let module = file.module.as_str();
        let qualified = format!("{module}.{name}");
        let id = self.unique_id("TSDEF", module, &qualified, span.line, span.column);
        let evd = self.cite(&file.rel_path, span);
        let header = Declared {
            module: file.module.clone(),
            package: file.package.clone(),
            name: name.to_owned(),
            qualified_name: qualified.clone(),
            parent: None,
            lexical_parent_id: None,
            unique: true,
            visibility: public_vis(spelling),
        };
        let mut value = ValueData::declared(header, None);
        value.alias = target;
        self.push_symbol(id, qualified, evd, SymbolFact::Alias(value));
    }

    pub(crate) fn push_symbols_gap(&mut self, module: &str, reason: &str, evidence: &str) {
        let mut fact = GapFact::collection(reason, module);
        if let GapFact::CollectionGap(data) = &mut fact {
            data.effect = Some(GapEffect::Symbols {
                modules: vec![ModuleName::new(module)],
            });
        }
        let (id, record) = Record::unknown_gap(reason, Some(evidence), module, fact);
        self.gaps.entry(id).or_insert(record);
    }
}

pub(crate) fn public_vis(spelling: &str) -> VisibilityDetail {
    VisibilityDetail {
        basis: "declared".to_owned(),
        kind: "public".to_owned(),
        spelling: spelling.to_owned(),
    }
}

pub(crate) fn private_vis(name: &str) -> VisibilityDetail {
    VisibilityDetail {
        basis: "language".to_owned(),
        kind: "private".to_owned(),
        spelling: name.to_owned(),
    }
}

pub(crate) fn member_vis(access: &MemberAccess) -> VisibilityDetail {
    match access {
        MemberAccess::PublicDeclared => VisibilityDetail {
            basis: "declared".to_owned(),
            kind: "public".to_owned(),
            spelling: "public".to_owned(),
        },
        MemberAccess::ProtectedDeclared => VisibilityDetail {
            basis: "declared".to_owned(),
            kind: "protected".to_owned(),
            spelling: "protected".to_owned(),
        },
        MemberAccess::PrivateDeclared(spelling) => VisibilityDetail {
            basis: "declared".to_owned(),
            kind: "private".to_owned(),
            spelling: (*spelling).to_owned(),
        },
        MemberAccess::PublicDefault => VisibilityDetail {
            basis: "language".to_owned(),
            kind: "public".to_owned(),
            spelling: "public".to_owned(),
        },
    }
}

pub(crate) fn declared_header(
    file: &FileFact,
    name: &str,
    qualified: String,
    parent: Option<(String, FactId)>,
    visibility: VisibilityDetail,
) -> Declared {
    let (parent, lexical_parent_id) = match parent {
        Some((name, id)) => (Some(name), Some(id)),
        None => (None, None),
    };
    Declared {
        module: file.module.clone(),
        package: PackageName::new(file.package.as_str()),
        name: name.to_owned(),
        qualified_name: qualified,
        parent,
        lexical_parent_id,
        unique: true,
        visibility,
    }
}
