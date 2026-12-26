// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Publish named declarations and source-anchored closures with the same identity rules.

use std::collections::BTreeMap;

use archkeel_facts::data::{CallableData, Declared};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::VisibilityDetail;
use archkeel_facts::vocab::{Area, EvidenceClass, MethodKind};
use archkeel_facts::{Record, SymbolFact};

use crate::builder::Builder;
use crate::definitions::{Access, Definition, Form};
use crate::site::Site;
use crate::tree::Module;

pub(super) fn visibility_detail(access: &Access, name: &str) -> VisibilityDetail {
    let (kind, basis, spelling) = match access {
        Access::Public => ("public", "declared", "pub".to_owned()),
        Access::Package(text) => ("package", "declared", text.clone()),
        Access::Private => ("private", "language", name.to_owned()),
    };
    VisibilityDetail {
        basis: basis.to_owned(),
        kind: kind.to_owned(),
        spelling,
    }
}

pub(super) fn site_id(module: &str, qualified: &str, site: &Site) -> String {
    let parts = [
        Part::Text(module),
        Part::Text(qualified),
        Part::Number(site.line),
        Part::Number(site.column),
    ];
    stable_id("RSDEF", &parts)
}

impl Builder {
    pub(super) fn declaration(
        &mut self,
        id: FactId,
        name: &str,
        evidence: String,
        data: SymbolFact,
    ) {
        self.symbols.push(Record {
            id,
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("{name} declaration"),
            subjects: vec![name.to_owned()],
            evidence_ids: vec![EvidenceId::new(evidence)],
            fact_ids: Vec::new(),
            data,
        });
    }

    fn body_symbol(
        &mut self,
        module: &Module,
        name: &str,
        qualified: &str,
        site: &Site,
        parent: Option<(&String, &FactId)>,
        (is_async, method_kind): (bool, Option<MethodKind>),
    ) -> FactId {
        let id = FactId::new(site_id(&module.module, qualified, site));
        let header = Declared {
            module: ModuleName::new(&module.module),
            package: PackageName::new(module.package()),
            name: name.to_owned(),
            qualified_name: qualified.to_owned(),
            parent: parent.map(|(holder, _)| holder.clone()),
            lexical_parent_id: parent.map(|(_, id)| id.clone()),
            unique: method_kind.is_none(),
            visibility: visibility_detail(&Access::Private, name),
        };
        let is_method = method_kind.is_some();
        let mut data = CallableData::declared(header, method_kind);
        data.body_end_line = Some(site.end_line);
        data.is_async = is_async.then_some(true);
        let evidence = self.cite(&module.rel, site);
        let symbol = if is_method {
            SymbolFact::Method(data)
        } else {
            SymbolFact::Function(data)
        };
        self.declaration(id.clone(), qualified, evidence, symbol);
        id
    }

    pub(super) fn callable_bodies<'a>(
        &mut self,
        module: &Module,
        named: impl Iterator<Item = (&'a Definition, &'a str, &'a str)>,
    ) {
        let closures = &module.scan.calls.closures;
        let mut parents = BTreeMap::new();
        for body in &module.scan.calls.trait_bodies {
            let crate::definitions::TraitBody {
                scope,
                name,
                label,
                site,
                is_async,
                receiver,
            } = body;
            let scope = std::iter::once(module.module.as_str())
                .chain(scope.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(".");
            let qualified = format!("{scope}.{label}.{name}");
            let kind = if *receiver {
                MethodKind::Instance
            } else {
                MethodKind::Static
            };
            let id = self.body_symbol(
                module,
                name,
                &qualified,
                site,
                None,
                (*is_async, Some(kind)),
            );
            self.body_callers.insert(id.clone());
            parents
                .entry((site.line, site.column, name.as_str()))
                .and_modify(|entry| *entry = None)
                .or_insert(Some((qualified, id)));
        }
        if closures.is_empty() {
            return;
        }
        for (def, qualified, id) in named {
            if def.form == Form::Function {
                parents
                    .entry((def.site.line, def.site.column, def.name.as_str()))
                    .and_modify(|entry| *entry = None)
                    .or_insert(Some((qualified.to_owned(), FactId::new(id))));
            }
        }
        // The syntax walk visits each enclosing closure before its children.
        for closure in closures {
            let (parent, at) = &closure.parent;
            let Some(Some((holder, lexical))) = parents.get(&(at.line, at.column, parent.as_str()))
            else {
                continue;
            };
            let (name, site) = &closure.anchor;
            let qualified = format!("{holder}.{name}");
            let id = self.body_symbol(
                module,
                name,
                &qualified,
                site,
                Some((holder, lexical)),
                (closure.is_async, None),
            );
            if self.body_callers.contains(lexical) {
                self.body_callers.insert(id.clone());
            }
            parents.insert(
                (site.line, site.column, name.as_str()),
                Some((qualified, id)),
            );
        }
    }
}
