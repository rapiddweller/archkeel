// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind compiler quality evidence to written Rust syntax and emit construct facts.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::data::{PlainConstructData, RustConstructData, RustExpansionData};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::vocab::{Area, EvidenceClass, RustConstruct};
use archkeel_facts::{ConstructFact, Record};

use crate::builder::Builder;
use crate::scan::quality::{Form, Observation};
use crate::site::Site;
use crate::tree::Module;

pub(super) fn records(
    builder: &mut Builder,
    modules: &[Module],
    exclude_tests: bool,
) -> (Vec<Record<ConstructFact>>, bool) {
    let mut proofs = BTreeMap::<_, BTreeMap<_, BTreeSet<_>>>::new();
    for witness in builder.type_reach.iter().flat_map(|facts| &facts.quality) {
        if exclude_tests && witness.test {
            continue;
        }
        proofs
            .entry(witness.file.clone())
            .or_default()
            .entry(witness.span)
            .or_default()
            .insert(witness.kind);
    }
    let mut out = Vec::new();
    let mut used = false;
    for module in modules {
        let proofs = proofs.get(&module.rel);
        for observation in &module.scan.quality {
            let site = &observation.site;
            let span = (
                site.line,
                site.column,
                site.end_line,
                observation.end_column,
            );
            let known = proofs.and_then(|places| places.get(&span));
            used |= emit(builder, module, observation, known, &mut out);
        }
    }
    out.sort_by(|left, right| left.id.cmp(&right.id));
    out.dedup_by(|left, right| left.id == right.id);
    (out, used)
}

fn emit(
    builder: &mut Builder,
    module: &Module,
    observation: &Observation,
    known: Option<&BTreeSet<RustConstruct>>,
    out: &mut Vec<Record<ConstructFact>>,
) -> bool {
    let owner = if observation.inline.is_empty() {
        module.module.clone()
    } else {
        format!("{}.{}", module.module, observation.inline.join("."))
    };
    let site = &observation.site;
    match &observation.form {
        Form::Written(kind, lint) => {
            out.push(observed(builder, module, site, &owner, *kind, lint.clone()));
        }
        Form::Expansion => {
            out.push(record(
                builder,
                module,
                site,
                &owner,
                "macro expansion",
                format!("A Rust macro can add code in {owner}; its expansion is not recorded"),
                ConstructFact::RustExpansion(RustExpansionData {
                    owner: owner.clone(),
                }),
            ));
        }
        Form::Unread => unread(builder, module, site, &owner, out),
        form => {
            let site = match form {
                Form::Cast(operator) => operator,
                _ => site,
            };
            let before = out.len();
            for kind in known.into_iter().flatten().copied().filter(|kind| {
                matches!(
                    (form, *kind),
                    (
                        Form::Cast(_),
                        RustConstruct::NumericCast
                            | RustConstruct::PointerCast
                            | RustConstruct::OtherCast
                    ) | (Form::Value, RustConstruct::Transmute)
                        | (Form::Value | Form::Method, RustConstruct::Downcast)
                        | (Form::Type, RustConstruct::BoxDynAny)
                )
            }) {
                out.push(observed(builder, module, site, &owner, kind, None));
            }
            return out.len() > before;
        }
    }
    false
}

fn unread(
    builder: &mut Builder,
    module: &Module,
    site: &Site,
    owner: &str,
    out: &mut Vec<Record<ConstructFact>>,
) {
    for kind in RustConstruct::ALL.iter().filter(|kind| !kind.needs_types()) {
        let construct = kind.as_str().to_owned();
        out.push(record(
            builder,
            module,
            site,
            owner,
            &format!("unread {construct}"),
            format!("Unread Rust syntax in {owner} can hide {construct}"),
            ConstructFact::UnseenForm(PlainConstructData {
                construct,
                owner: owner.to_owned(),
            }),
        ));
    }
}

fn observed(
    builder: &mut Builder,
    module: &Module,
    site: &Site,
    owner: &str,
    kind: RustConstruct,
    lint: Option<String>,
) -> Record<ConstructFact> {
    let spelling = kind.as_str();
    let title = lint.as_ref().map_or_else(
        || format!("{owner} writes {spelling}"),
        |lint| format!("{owner} writes {spelling} for {lint}"),
    );
    record(
        builder,
        module,
        site,
        owner,
        spelling,
        title,
        ConstructFact::RustConstruct(RustConstructData {
            construct: kind,
            owner: owner.to_owned(),
            lint,
        }),
    )
}

fn record(
    builder: &mut Builder,
    module: &Module,
    site: &Site,
    owner: &str,
    kind: &str,
    title: String,
    data: ConstructFact,
) -> Record<ConstructFact> {
    let evidence = builder.cite(&module.rel, site);
    let id = stable_id(
        "RUSTCONSTRUCT",
        &[Part::Text(owner), Part::Text(kind), Part::Text(&evidence)],
    );
    Record {
        id: FactId::new(id),
        evidence_class: EvidenceClass::Fact,
        area: Area::Constructs,
        title,
        subjects: vec![owner.to_owned()],
        evidence_ids: vec![EvidenceId::new(evidence)],
        fact_ids: Vec::new(),
        data,
    }
}
