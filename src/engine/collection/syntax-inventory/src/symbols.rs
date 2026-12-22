// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Source anchors and written declarations shared by the two syntax profiles.
use super::declaration::Declaration;
use super::imports::Reference;
use archkeel_facts::data::{CallableData, ClassData, Declared, GapData, GapEffect};
use archkeel_facts::envelope::{Evidence, FileFact};
use archkeel_facts::identity::{package_of, stable_id, Part};
use archkeel_facts::ids::{FactId, ModuleName, PackageName};
use archkeel_facts::nested::{MemberInventory, VisibilityDetail};
use archkeel_facts::vocab::{
    Area, ClassKind, ExceptionName, InventoryStatus, MemberKind, SymbolCategory,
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

fn anchor(
    path: &str,
    text: &str,
    starts: &[usize],
    span: &std::ops::Range<usize>,
) -> Result<Evidence, String> {
    let row = starts.partition_point(|&i| i <= span.start);
    // A missing token is a point, even at the start of a new line.
    let last = starts.partition_point(|&i| i < span.end).max(row);
    let start = starts[row - 1];
    let excerpt = text[start..].lines().next().unwrap_or_default().trim_end();
    let number = |n: usize| i64::try_from(n).map_err(|e| e.to_string());
    Ok(Evidence::at(
        path,
        number(row)?,
        number(last)?,
        number(span.start - start)?,
        excerpt,
    ))
}

impl Inventory {
    fn declaration_gap(&mut self, path: &str, evidence: Evidence, symbols_in: Option<&str>) {
        let (line, col) = (evidence.line, evidence.column);
        let cited = super::cite(&mut self.evidence, evidence);
        let mut data = GapData::at("", "");
        data.reason = None;
        data.module = None;
        data.file = Some(path.to_owned());
        data.line = Some(line);
        data.message = Some(match symbols_in {
            Some(module) => {
                data.effect = Some(GapEffect::Symbols {
                    modules: vec![ModuleName::new(module)],
                });
                "The symbol inventory cannot represent this declaration or its owner".into()
            }
            None => "The parser recovered or the declaration has no supported owner".into(),
        });
        self.gaps.push(Record::linked_gap(
            FactId::new(stable_id(
                "COVERAGE",
                &[Part::Text(path), Part::Number(line), Part::Number(col)],
            )),
            Area::AnalysisCoverage,
            format!("{path}:{line} incomplete declaration"),
            vec![format!("{path}:{line}")],
            vec![cited],
            vec![],
            GapFact::ExceptionGap {
                exception: ExceptionName::UnsupportedDeclaration,
                data,
            },
        ));
    }

    fn register_file(&mut self, path: &str, module: &str, text: &str) {
        let first = text.lines().next().unwrap_or_default().trim_end();
        let start = i64::from(!first.is_empty());
        let file_id = super::cite(
            &mut self.evidence,
            Evidence::at(path, start, start, 0, first),
        );
        self.files.push(FileFact::of(
            (path, module),
            text.trim().is_empty(),
            file_id.as_str().to_owned(),
        ));
    }

    pub(super) fn add(
        &mut self,
        path: &str,
        module: &str,
        text: &str,
        sites: Vec<Declaration>,
        names: &mut super::imports::Names,
    ) -> Result<(), String> {
        self.register_file(path, module, text);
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
                    names.declare(name, module, path);
                    continue;
                }
                Declaration::IncompleteNames(package) => {
                    names.incomplete_packages.insert(package.clone());
                    continue;
                }
                Declaration::Import(name)
                | Declaration::ImportGap(name, _)
                | Declaration::ImplicitName(name, _)
                | Declaration::Class(name)
                | Declaration::Method { name, .. }
                | Declaration::Function(name)
                | Declaration::SymbolGap(name)
                | Declaration::Gap(name) => name,
            };
            let offset = range.start;
            let name = text.get(range.clone()).ok_or("invalid declaration span")?;
            let evidence = anchor(path, text, &starts, range)?;
            match site {
                Declaration::Import(_) => {
                    self.imports
                        .observe(module, Reference::Import(name.to_owned()), evidence);
                    continue;
                }
                Declaration::ImplicitName(_, candidate) => {
                    self.imports
                        .observe(module, Reference::Implicit(candidate), evidence);
                    continue;
                }
                Declaration::ImportGap(_, reason) => {
                    self.imports
                        .observe(module, Reference::Gap(reason), evidence);
                    continue;
                }
                Declaration::SymbolGap(_) => {
                    self.declaration_gap(path, evidence, Some(module));
                    continue;
                }
                Declaration::Gap(_) => {
                    self.declaration_gap(path, evidence, None);
                    continue;
                }
                _ => {}
            }
            let cited = super::cite(&mut self.evidence, evidence);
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
            self.symbols.push(Record::fact(
                identity(path, offset),
                Area::Source,
                format!("{qualified} declaration"),
                vec![qualified],
                vec![cited],
                data,
            ));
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
