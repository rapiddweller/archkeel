// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Source anchors and written declarations shared by the two syntax profiles.
use super::declaration::Declaration;
use super::imports::Reference;
use archkeel_facts::data::{CallData, CallableData, ClassData, Declared, GapData, GapEffect};
use archkeel_facts::envelope::{Evidence, ExcludedSource, FileFact};
use archkeel_facts::identity::{package_of, stable_id, Part};
use archkeel_facts::ids::{FactId, ModuleName, PackageName};
use archkeel_facts::nested::{MemberInventory, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{
    Area, ExceptionName, InventoryStatus, MemberKind, MethodKind, Status, SymbolCategory,
};
use archkeel_facts::{CallFact, GapFact, Record, SymbolFact};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Inventory {
    pub(super) imports: super::imports::Imports,
    pub(super) files: Vec<FileFact>,
    pub(super) symbols: Vec<Record<SymbolFact>>,
    /// Present only when the request collects for the code index (AD-4465).
    pub(super) calls: Option<Vec<Record<CallFact>>>,
    pub(super) gaps: Vec<Record<GapFact>>,
    /// The declaration gaps so far. Parser recovery can repeat one at the same place.
    pub(super) declaration_gaps: BTreeSet<String>,
    pub(super) evidence: BTreeMap<String, Evidence>,
    /// The files that the scope leaves out on purpose.
    pub(super) excluded: Vec<ExcludedSource>,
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
        let mut place = vec![Part::Text(path), Part::Number(line), Part::Number(col)];
        // A gap that withholds symbols only must not stand for one without a limit.
        place.extend(symbols_in.map(Part::Text));
        let id = stable_id("COVERAGE", &place);
        if !self.declaration_gaps.insert(id.clone()) {
            return;
        }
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
            FactId::new(id),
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

    /// Keep an observation that publishes no symbol. Return the evidence of a symbol.
    fn note(
        &mut self,
        (path, module): (&str, &str),
        site: &Declaration,
        name: &str,
        evidence: Evidence,
    ) -> Option<Evidence> {
        let reference = match site {
            Declaration::Import(_) => Reference::Import(name.to_owned()),
            Declaration::ImplicitName(_, candidate) => Reference::Implicit(candidate.clone()),
            Declaration::ImportGap(_, reason) => Reference::Gap(reason.clone()),
            Declaration::SymbolGap(_) => {
                self.declaration_gap(path, evidence, Some(module));
                return None;
            }
            Declaration::Gap(_) => {
                self.declaration_gap(path, evidence, None);
                return None;
            }
            _ => return Some(evidence),
        };
        self.imports.observe(module, reference, evidence);
        None
    }

    /// Keep a written call for the code index. A call in a published function,
    /// method or constructor names it. Any other call belongs to its module.
    fn call(
        &mut self,
        (path, module, text): (&str, &str, &str),
        starts: &[usize],
        expression: &str,
        caller: Option<&(FactId, String)>,
        site: &std::ops::Range<usize>,
    ) -> Result<(), String> {
        let Some(calls) = &mut self.calls else {
            return Ok(());
        };
        let cited = super::cite(&mut self.evidence, anchor(path, text, starts, site)?);
        let scope = caller.map_or(module, |(_, name)| name).to_owned();
        let mut data = CallData::new(
            expression.to_owned(),
            (ModuleName::new(module), scope.clone()),
            Status::Unresolved,
            Vec::new(),
        );
        data.source_file = Some(path.to_owned());
        data.source_definition_id =
            caller.map_or(Nullable::Absent, |(id, _)| Nullable::Value(id.clone()));
        data.reason = Some("no call resolver ran".into());
        let number = |n| Part::Number(i64::try_from(n).unwrap_or(i64::MAX));
        calls.push(Record::fact(
            FactId::new(stable_id(
                "CALL",
                &[Part::Text(path), number(site.start), number(site.end)],
            )),
            Area::Source,
            format!("Unresolved call to {expression}"),
            vec![scope],
            vec![cited],
            CallFact::Calls(data),
        ));
        Ok(())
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
        test: bool,
        names: &mut super::imports::Names,
    ) -> Result<(), String> {
        self.register_file(path, module, text);
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        let mut methods = BTreeMap::<usize, Vec<FactId>>::new();
        for site in &sites {
            if let Declaration::Method { name, owner } | Declaration::Constructor { name, owner } =
                site
            {
                methods
                    .entry(owner.start)
                    .or_default()
                    .push(identity(path, name.start));
            }
        }
        // An owner or a caller always precedes its members or calls in source order.
        let mut published = BTreeMap::<usize, (FactId, String)>::new();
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
                | Declaration::Class { name, .. }
                | Declaration::Method { name, .. }
                | Declaration::Constructor { name, .. }
                | Declaration::Function(name)
                | Declaration::Call { callee: name, .. }
                | Declaration::SymbolGap(name)
                | Declaration::Gap(name) => name,
            };
            let offset = range.start;
            let name = text.get(range.clone()).ok_or("invalid declaration span")?;
            if let Declaration::Call { site, caller, .. } = &site {
                let caller = caller.as_ref().and_then(|at| published.get(&at.start));
                self.call((path, module, text), &starts, name, caller, site)?;
                continue;
            }
            let evidence = anchor(path, text, &starts, range)?;
            let Some(evidence) = self.note((path, module), &site, name, evidence) else {
                continue;
            };
            let cited = super::cite(&mut self.evidence, evidence);
            let owner = match &site {
                Declaration::Class { owner, .. } => owner.as_ref(),
                Declaration::Method { owner, .. } | Declaration::Constructor { owner, .. } => {
                    Some(owner)
                }
                _ => None,
            };
            let (lexical_parent_id, parent) = owner
                .map(|at| published.get(&at.start).cloned().ok_or("unknown owner"))
                .transpose()?
                .unzip();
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
            published.insert(offset, (identity(path, offset), qualified.clone()));
            let data = symbol(path, site, header, methods.remove(&offset), test);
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
    test: bool,
) -> SymbolFact {
    if let Declaration::Class { kind, .. } = site {
        let mut class = ClassData::declared(header, kind);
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
        // The grammar does not say how a method binds. Only a constructor is certain.
        let constructor = matches!(site, Declaration::Constructor { .. });
        let mut callable =
            CallableData::declared(header, constructor.then_some(MethodKind::Constructor));
        callable.source_file = Some(path.to_owned());
        // A definition of a test source is test code, so `code_search scope=tests` finds it.
        callable.is_test = test.then_some(true);
        if constructor || matches!(site, Declaration::Method { .. }) {
            callable.symbol_category = SymbolCategory::Method;
            SymbolFact::Method(callable)
        } else {
            SymbolFact::Function(callable)
        }
    }
}
