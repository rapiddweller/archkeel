// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Source anchors and written declarations shared by the two syntax profiles.
use super::declaration::{CallForm, Declaration};
use super::evidence::cite;
use super::imports::Reference;
use super::links;
use super::written;
use archkeel_facts::data::{CallData, CallableData, ClassData, Declared, GapData, GapEffect};
use archkeel_facts::envelope::{Evidence, ExcludedSource, FileFact, SourceCallCandidate};
use archkeel_facts::identity::{package_of, stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::{MemberInventory, NavigationTrust, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{
    Area, ExceptionName, InventoryStatus, MemberKind, MethodKind, Status, SymbolCategory,
};
use archkeel_facts::{CallFact, GapFact, Record, SymbolFact};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

#[derive(Default)]
pub(super) struct Inventory {
    pub(super) imports: super::imports::Imports,
    pub(super) files: Vec<FileFact>,
    pub(super) symbols: Vec<Record<SymbolFact>>,
    /// Present only when the request collects for the code index (AD-4465).
    pub(super) calls: Option<Vec<Record<CallFact>>>,
    /// Calls that their written form links to one declaration of the type around them.
    pub(super) links: Vec<SourceCallCandidate>,
    /// The declarations and written calls of each file, until the part links its calls.
    pub(super) link_files: Vec<written::File>,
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

/// The line of the last byte before `end`.
fn last_line(starts: &[usize], end: usize) -> usize {
    starts.partition_point(|&i| i < end)
}

/// The last line of the body of `site`, when it ends below the line of its name.
fn body_end(site: &Declaration, starts: &[usize], name_line: i64) -> Result<Option<i64>, String> {
    let last = site.end().map(|end| i64::try_from(last_line(starts, end)));
    let last = last.transpose().map_err(|e| e.to_string())?;
    Ok(last.filter(|&last| last > name_line))
}

fn anchor(
    path: &str,
    text: &str,
    starts: &[usize],
    span: &std::ops::Range<usize>,
) -> Result<Evidence, String> {
    let row = starts.partition_point(|&i| i <= span.start);
    // A missing token is a point, even at the start of a new line.
    let last = last_line(starts, span.end).max(row);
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
        let cited = cite(&mut self.evidence, evidence);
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
            Declaration::TypeImport(_, reason) => Reference::Type(name.to_owned(), reason.clone()),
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
        (path, module): (&str, &str),
        call: &written::Pending,
        reason: String,
    ) -> Option<(FactId, EvidenceId)> {
        let calls = self.calls.as_mut()?;
        let cited = cite(&mut self.evidence, call.evidence.clone());
        let caller = call.published.as_ref();
        let scope = caller.map_or(module, |(_, name)| name).to_owned();
        let mut data = CallData::new(
            call.name.clone(),
            (ModuleName::new(module), scope.clone()),
            Status::Unresolved,
            Vec::new(),
        );
        data.source_file = Some(path.to_owned());
        data.source_definition_id =
            caller.map_or(Nullable::Absent, |(id, _)| Nullable::Value(id.clone()));
        data.reason = Some(reason);
        let number = |n| Part::Number(i64::try_from(n).unwrap_or(i64::MAX));
        let id = FactId::new(stable_id(
            "CALL",
            &[
                Part::Text(path),
                number(call.site.start),
                number(call.site.end),
            ],
        ));
        calls.push(Record::fact(
            id.clone(),
            Area::Source,
            format!("Unresolved call to {}", call.name),
            vec![scope],
            vec![cited.clone()],
            CallFact::Calls(data),
        ));
        Some((id, cited))
    }

    fn register_file(&mut self, path: &str, module: &str, text: &str) {
        let first = text.lines().next().unwrap_or_default().trim_end();
        let start = i64::from(!first.is_empty());
        let file_id = cite(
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
        let mut methods = member_ids(path, &sites);
        // An owner or a caller always precedes its members or calls in source order.
        let mut published = BTreeMap::<usize, (FactId, String)>::new();
        let mut file = written::File {
            path: path.to_owned(),
            module: module.to_owned(),
            ..Default::default()
        };
        for site in sites {
            let Some(range) = site.written() else {
                file.incomplete |= matches!(site, Declaration::IncompleteNames(_));
                names.observe(&site, module, path);
                continue;
            };
            let offset = range.start;
            let name = text.get(range.clone()).ok_or("invalid declaration span")?;
            // Without the code index, no call is kept.
            if self.calls.is_none() && matches!(site, Declaration::Call { .. }) {
                continue;
            }
            if file.keep(&site, name, || anchor(path, text, &starts, range))? {
                continue;
            }
            if let Declaration::Call {
                site, caller, form, ..
            } = site
            {
                let call = (name, site, caller, form);
                file.pending
                    .push(written_call((path, text, &starts), call, &published)?);
                continue;
            }
            let evidence = anchor(path, text, &starts, range)?;
            let body_end = body_end(&site, &starts, evidence.end_line)?;
            if let Declaration::Import(_) = &site {
                file.import(name, &evidence.id);
            }
            let Some(evidence) = self.note((path, module), &site, name, evidence) else {
                continue;
            };
            let cited = cite(&mut self.evidence, evidence);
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
            let header = declared(module, name, parent, lexical_parent_id);
            let qualified = header.qualified_name.clone();
            published.insert(offset, (identity(path, offset), qualified.clone()));
            if let Declaration::Class { .. } = &site {
                names.types.insert(name.to_owned());
            }
            let owner_at = owner.map(|range| range.start);
            file.record(
                text,
                &site,
                (offset, owner_at, name),
                &qualified,
                &cited,
                identity(path, offset),
            );
            file.supertype_sites(offset, &site, |at| anchor(path, text, &starts, at))?;
            let data = symbol(
                path,
                (site, body_end),
                header,
                methods.remove(&offset),
                test,
            );
            self.symbols.push(Record::fact(
                identity(path, offset),
                Area::Source,
                format!("{qualified} declaration"),
                vec![qualified],
                vec![cited],
                data,
            ));
        }
        self.observe_qualified(module, &mut file);
        if self.calls.is_some() {
            self.link_files.push(file);
        }
        Ok(())
    }

    /// Publish each type written in full, when every name of its file is known.
    fn observe_qualified(&mut self, module: &str, file: &mut written::File) {
        for (written, evidence) in std::mem::take(&mut file.qualified) {
            let reference = match file.hides_package(&written) {
                true => Reference::Gap(super::imports::unproven(&written)),
                false => Reference::Qualified(written),
            };
            self.imports.observe(module, reference, evidence);
        }
    }

    /// Keep each written call of the part. Link it when its written form selects one declaration.
    pub(super) fn link_calls(
        &mut self,
        names: &super::imports::Names,
        scope: (&[String], &[String]),
    ) -> Result<(), String> {
        let files = std::mem::take(&mut self.link_files);
        let mut index = links::Index::new(&files, names, scope);
        for (at, file) in files.iter().enumerate() {
            for call in &file.pending {
                self.link_call(&mut index, (at, file), call);
            }
        }
        Ok(())
    }

    /// Keep one written call, and its link if its written names select one declaration.
    fn link_call(
        &mut self,
        index: &mut links::Index<'_>,
        (at, file): (usize, &written::File),
        call: &written::Pending,
    ) {
        let choice = index.select(at, call);
        let reason = choice
            .as_ref()
            .map_or_else(Clone::clone, |link| link.reason.to_owned());
        let Some((call_id, call_evidence)) = self.call((&file.path, &file.module), call, reason)
        else {
            return;
        };
        let Ok(link) = choice else {
            return;
        };
        if let Some(written) = &link.written {
            cite(&mut self.evidence, written.clone());
        }
        self.links.push(SourceCallCandidate {
            source_module: file.module.clone(),
            target_module: link.target_module.to_owned(),
            target: link.member.qualified.clone(),
            expression: call.name.clone(),
            call_evidence,
            declaration_evidence: link.member.evidence.clone(),
            call_id,
            declaration_id: link.member.id.clone(),
            binding: link.binding,
            trust: NavigationTrust::Linked,
        });
    }
}

/// The header of a declaration that the syntax alone states.
fn declared(
    module: &str,
    name: &str,
    parent: Option<String>,
    lexical_parent_id: Option<FactId>,
) -> Declared {
    Declared {
        module: ModuleName::new(module),
        package: PackageName::new(package_of(module)),
        name: name.to_owned(),
        qualified_name: format!("{}.{name}", parent.as_deref().unwrap_or(module)),
        parent,
        lexical_parent_id,
        unique: false,
        visibility: VisibilityDetail {
            kind: "unknown".into(),
            basis: "syntax".into(),
            spelling: name.to_owned(),
        },
    }
}

/// A written call of a file, kept until the part links its calls.
fn written_call(
    (path, text, starts): (&str, &str, &[usize]),
    (name, site, caller, form): (&str, Range<usize>, Option<Range<usize>>, Option<CallForm>),
    published: &BTreeMap<usize, (FactId, String)>,
) -> Result<written::Pending, String> {
    let written = match &form {
        Some(CallForm::Type(at, _) | CallForm::Variable(at, _)) => Some(at.clone()),
        _ => None,
    };
    let receiver = written
        .as_ref()
        .and_then(|at| text.get(at.clone()))
        .map(str::to_owned);
    Ok(written::Pending {
        name: name.to_owned(),
        caller: caller.as_ref().map(|at| at.start),
        published: caller.and_then(|at| published.get(&at.start).cloned()),
        evidence: anchor(path, text, starts, &site)?,
        written: written
            .map(|at| anchor(path, text, starts, &at))
            .transpose()?,
        site,
        form,
        receiver,
    })
}

/// The ids of the methods and constructors of each type, by the offset of the type name.
fn member_ids(path: &str, sites: &[Declaration]) -> BTreeMap<usize, Vec<FactId>> {
    let mut methods = BTreeMap::<usize, Vec<FactId>>::new();
    for site in sites {
        if let Declaration::Method { name, owner, .. }
        | Declaration::Constructor { name, owner, .. } = site
        {
            methods
                .entry(owner.start)
                .or_default()
                .push(identity(path, name.start));
        }
    }
    methods
}

fn symbol(
    path: &str,
    (site, body_end): (Declaration, Option<i64>),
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
        callable.body_end_line = body_end;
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
