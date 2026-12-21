// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Source anchors and written declarations shared by the two syntax profiles.
use super::declaration::Declaration;
use archkeel_facts::data::{CallableData, ClassData, Declared, GapData};
use archkeel_facts::envelope::{Evidence, FileFact};
use archkeel_facts::identity::{package_of, stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::{MemberInventory, VisibilityDetail};
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, ExceptionName, InventoryStatus, MemberKind, SymbolCategory,
};
use archkeel_facts::{GapFact, Record, SymbolFact};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Inventory {
    pub(super) imports: super::imports::Imports,
    pub(super) files: Vec<FileFact>,
    pub(super) symbols: Vec<Record<SymbolFact>>,
    pub(super) gaps: Vec<Record<GapFact>>,
    pub(super) evidence: BTreeMap<String, Evidence>,
}

fn identity(path: &str, offset: usize) -> FactId {
    FactId::new(stable_id(
        "DECL",
        &[
            Part::Text(path),
            Part::Number(i64::try_from(offset).unwrap_or(i64::MAX)),
        ],
    ))
}

impl Inventory {
    fn cite(&mut self, evidence: Evidence) -> EvidenceId {
        let id = evidence.id.clone();
        self.evidence
            .entry(id.as_str().to_owned())
            .or_insert(evidence);
        id
    }

    fn declaration_gap(&mut self, path: &str, line: i64, col: i64, cited: EvidenceId) {
        let mut data = GapData::at("", "");
        data.reason = None;
        data.module = None;
        data.file = Some(path.to_owned());
        data.line = Some(line);
        data.message =
            Some("The parser recovered or the declaration has no supported owner".into());
        self.gaps.push(Record {
            id: FactId::new(stable_id(
                "COVERAGE",
                &[Part::Text(path), Part::Number(line), Part::Number(col)],
            )),
            evidence_class: EvidenceClass::Unknown,
            area: Area::AnalysisCoverage,
            title: format!("{path}:{line} incomplete declaration"),
            subjects: vec![format!("{path}:{line}")],
            evidence_ids: vec![cited],
            fact_ids: vec![],
            data: GapFact::ExceptionGap {
                exception: ExceptionName::UnsupportedDeclaration,
                data,
            },
        });
    }

    pub(super) fn add(
        &mut self,
        path: &str,
        module: &str,
        text: &str,
        sites: Vec<Declaration>,
    ) -> Result<(), String> {
        let first = text.lines().next().unwrap_or_default().trim_end();
        let start = i64::from(!first.is_empty());
        let file_id = self.cite(Evidence::at(path, start, start, 0, first));
        self.files.push(FileFact::of(
            (path, module),
            text.trim().is_empty(),
            file_id.as_str().to_owned(),
        ));
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        let mut methods = BTreeMap::<usize, Vec<FactId>>::new();
        for site in &sites {
            if let Declaration::Method { name, owner } = site {
                methods
                    .entry(owner.start)
                    .or_default()
                    .push(identity(path, name.start));
            }
        }
        for site in sites {
            let range = match &site {
                Declaration::ModuleName(name) => {
                    self.imports.declare(name, module, path);
                    continue;
                }
                Declaration::IncompleteNames(package) => {
                    self.imports.incomplete_packages.insert(package.clone());
                    continue;
                }
                Declaration::Import(name)
                | Declaration::ImportGap(name)
                | Declaration::Class(name)
                | Declaration::Method { name, .. }
                | Declaration::Function(name)
                | Declaration::Gap(name) => name,
            };
            let offset = range.start;
            let name = text.get(range.clone()).ok_or("invalid declaration span")?;
            let index = starts.partition_point(|i| *i <= offset) - 1;
            let line = i64::try_from(index + 1).map_err(|e| e.to_string())?;
            let col = i64::try_from(offset - starts[index]).map_err(|e| e.to_string())?;
            let excerpt = text[starts[index]..]
                .lines()
                .next()
                .unwrap_or_default()
                .trim_end();
            let cited = self.cite(Evidence::at(path, line, line, col, excerpt));
            if matches!(site, Declaration::Import(_) | Declaration::ImportGap(_)) {
                let target = matches!(site, Declaration::Import(_)).then_some(name);
                self.imports.observe(module, target, cited);
                continue;
            }
            if matches!(site, Declaration::Gap(_)) {
                self.declaration_gap(path, line, col, cited);
                continue;
            }
            let (parent, lexical_parent_id) =
                if let Declaration::Method { owner: range, .. } = &site {
                    let id = identity(path, range.start);
                    let owner = text.get(range.clone()).ok_or("invalid class span")?;
                    (Some(format!("{module}.{owner}")), Some(id))
                } else {
                    (None, None)
                };
            let qualified = format!("{}.{name}", parent.as_deref().unwrap_or(module));
            let header = Declared {
                module: ModuleName::new(module),
                package: PackageName::new(package_of(module)),
                name: name.to_owned(),
                qualified_name: qualified.clone(),
                parent,
                lexical_parent_id,
                unique: false,
                visibility: VisibilityDetail {
                    kind: "unknown".into(),
                    basis: "syntax".into(),
                    spelling: name.to_owned(),
                },
            };
            let data = symbol(path, site, header, methods.remove(&offset));
            self.symbols.push(Record {
                id: identity(path, offset),
                evidence_class: EvidenceClass::Fact,
                area: Area::Source,
                title: format!("{qualified} declaration"),
                subjects: vec![qualified],
                evidence_ids: vec![cited],
                fact_ids: vec![],
                data,
            });
        }
        Ok(())
    }
}

fn symbol(
    path: &str,
    site: Declaration,
    header: Declared,
    mut method_ids: Option<Vec<FactId>>,
) -> SymbolFact {
    if matches!(site, Declaration::Class(_)) {
        let mut class = ClassData::declared(header, ClassKind::Class);
        class.source_file = Some(path.to_owned());
        class.class_header_static = false;
        class.source_member_binding_static = false;
        class.member_inventories = [MemberKind::Attribute, MemberKind::Method]
            .into_iter()
            .map(|kind| MemberInventory {
                definition_ids: if kind == MemberKind::Method {
                    method_ids.take().unwrap_or_default()
                } else {
                    vec![]
                },
                kind,
                reason: Some("Only selected written declarations are collected".into()),
                schema_version: "1.0.0".into(),
                status: InventoryStatus::Partial,
            })
            .collect();
        SymbolFact::Class(class)
    } else {
        let mut callable = CallableData::declared(header, None);
        callable.source_file = Some(path.to_owned());
        if matches!(site, Declaration::Method { .. }) {
            callable.symbol_category = SymbolCategory::Method;
            SymbolFact::Method(callable)
        } else {
            SymbolFact::Function(callable)
        }
    }
}
