// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Collect declarations for each class, function, method and class attribute bound once (AD-518).
//! The reader writes nothing that it cannot prove. A name that another statement binds, a
//! decorator that may replace the object, a base that may change the kind and a text that native
//! cannot write give no record: the model then reads the name as absent, which decides nothing
//! (AD-512).

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::{ClassData, Declared};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::BaseDeclaration;
use archkeel_facts::vocab::{ClassKind, InheritanceKind, MemberKind, MethodKind, Status};
use archkeel_facts::{Record, SymbolFact};
use ruff_python_ast::{Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::Ranged;

use super::binders::Binders;
use super::bound::{overload_target, Bound, OverloadImports};
use super::class_writes::{future_annotations, ClassWrites};
use crate::declare::definition_id;
use crate::module::definition::Def;
use crate::module::{EvidenceMap, Module};
#[cfg(test)]
use kind::project;
pub(crate) use kind::Project;
use kind::{keep, nested, BaseSite, Frame, Kind, Local, Reading};
use members::inventory;
use reader::{header, Reader, Unwritable};

mod dataclass;
pub(super) mod found;
mod kind;
mod literals;
mod members;
mod operands;
mod parameters;
pub(in crate::survey) mod placeholder;
pub(super) mod project_annotations;
pub(crate) mod pytest;
mod reader;
pub(in crate::survey) mod scope;
pub(super) mod shape_names;
pub(super) mod shapes;
mod sites;
pub(super) mod standard;
mod values;
pub(crate) use found::{Found, Source};
pub(super) use shapes::attach as attach_shapes;
pub(crate) use sites::{site_records, Context};
pub(super) use values::classify_aliases;

/// The declarations of one module. A module that native cannot read completely has none.
pub(crate) fn records<'m>(
    module: &'m Module,
    binders: &Binders,
    bound: &Bound,
    writes: Option<(&'m ClassWrites, bool)>,
    (evidence, project, pytest): (&mut EvidenceMap, &Project, Option<&pytest::Imports<'_>>),
) -> Found<'m> {
    let mut scratch = EvidenceMap::new();
    // A project that permits 3.14 can still evaluate annotations eagerly on earlier versions.
    let postponed = future_annotations(&module.tree);
    let mut writer = Writer {
        scan: Reader {
            module,
            evidence_map: &mut scratch,
            shadowed: Reader::shadowed(binders),
            writes: writes.and_then(|(stores, lazy_314)| (lazy_314 || postponed).then_some(stores)),
        },
        postponed,
        stores: writes.map(|(stores, _)| stores),
        binders,
        bound,
        project,
        // Code reuses Base declarations. Plain tests must agree before marker analysis.
        tests: pytest::ModuleTests::of(module, bound, pytest),
        code: pytest.map(|_| found::CodeBodies::default()),
        overload_imports: pytest
            .map(|_| bound.overload_imports(&module.tree.body))
            .unwrap_or_default(),
        out: Vec::new(),
        fields: Vec::new(),
        aliases: Vec::new(),
        sources: Vec::new(),
    };
    let done = writer.run();
    let Writer {
        mut out,
        code,
        sources,
        fields,
        aliases,
        ..
    } = writer;
    if done.is_err() {
        return Found::default();
    }
    evidence.extend(scratch);
    out.sort_by(|left, right| left.fact_id().as_str().cmp(right.fact_id().as_str()));
    Found {
        index: 0,
        records: out,
        code,
        sources,
        fields,
        aliases,
    }
}

struct Writer<'m, 'b> {
    scan: Reader<'m, 'b>,
    postponed: bool,
    stores: Option<&'m ClassWrites>,
    binders: &'b Binders,
    bound: &'b Bound,
    project: &'b Project,
    tests: Option<pytest::ModuleTests<'m>>,
    code: Option<found::CodeBodies>,
    overload_imports: OverloadImports<'m>,
    out: Vec<Record<SymbolFact>>,
    sources: Vec<Source<'m>>,
    fields: Vec<found::ClassFields<'m>>,
    aliases: Vec<found::Alias<'m>>,
}

impl<'m> Writer<'m, '_> {
    fn run(&mut self) -> Result<(), Unwritable> {
        let module: &'m Module = self.scan.module;
        let body = &module.tree.body;
        let bound = self.bound;
        let overloads = bound.overloads_with_imports(body, &self.overload_imports);
        let mut pending = Vec::new();
        // The classes of the module body with a record, by name.
        let mut local: HashMap<String, Local> = HashMap::new();
        for statement in body {
            let start = statement.range().start();
            match statement {
                Stmt::FunctionDef(node) if bound.sole(node.name.as_str(), start) => {
                    self.function(node);
                }
                Stmt::FunctionDef(node) if bound.repeated_callable(node.name.as_str()) => {
                    let name = node.name.as_str();
                    let can_link =
                        overload_target(node, overloads.get(name), &self.overload_imports);
                    self.decorated(node, None, can_link);
                    let mut header = self.header(name, &module.name, None);
                    header.unique = false;
                    let data = archkeel_facts::data::ValueData::declared(header, None, None);
                    self.out.push(self.scan.record(
                        Def::Function(node),
                        (&module.name, name),
                        SymbolFact::Binding(data),
                    ));
                }
                Stmt::ClassDef(node) if bound.sole(node.name.as_str(), start) => {
                    let reading = Reading::top(
                        (&module.name, body),
                        bound,
                        self.binders,
                        (&local, self.project),
                    );
                    let found = self.class(node, &reading, None)?;
                    keep(found, node.name.as_str(), &mut local, &mut pending);
                }
                Stmt::Assign(_) | Stmt::AnnAssign(_) | Stmt::TypeAlias(_) => {
                    let reading = Reading::top(
                        (&module.name, body),
                        bound,
                        self.binders,
                        (&local, self.project),
                    );
                    let found = values::records(
                        &mut self.scan,
                        statement,
                        &reading,
                        &self.out,
                        &mut self.aliases,
                    );
                    self.out.extend(found);
                }
                _ => {}
            }
            let exported = &self.binders.all_exports;
            let extra = values::extra(&mut self.scan, statement, bound, exported, &self.out);
            self.out.extend(extra);
        }
        while let Some(frame) = pending.pop() {
            let reading = Reading::top(
                (&module.name, body),
                bound,
                self.binders,
                (&local, self.project),
            )
            .within(&frame.bound);
            let inside = if frame.open {
                Vec::new()
            } else {
                nested(&frame)
            };
            for node in inside {
                let found = self.class(node, &reading, Some(&frame))?;
                pending.extend(found.map(|(next, _)| next));
            }
        }
        Ok(())
    }

    fn decorated(&mut self, node: &StmtFunctionDef, owner: Option<(&str, &str)>, can_link: bool) {
        if let Some(code) = &mut self.code {
            code.decorated(&mut self.scan, node, owner, can_link);
        }
    }

    /// Keep a decorated body separate from the function that the module binds.
    fn function(&mut self, node: &'m StmtFunctionDef) {
        let is_test = self
            .tests
            .as_ref()
            .is_some_and(|tests| tests.function(node, None));
        if !node.decorator_list.is_empty() && (self.code.is_none() || !is_test) {
            self.decorated(node, None, true);
            return;
        }
        let holder = &self.scan.module.name;
        let header = self.header(node.name.as_str(), holder, None);
        let fact = self.scan.callable(node, header, None, is_test);
        let qualname = format!("{holder}.{}", node.name.as_str());
        let record = self
            .scan
            .record(Def::Function(node), (holder, node.name.as_str()), fact);
        self.sources.push(Source {
            node,
            qualname,
            id: record.fact_id().as_str().to_owned(),
            is_method: false,
            annotation_hidden: scope::type_names(node),
            slots: Some(HashSet::new()),
        });
        self.out.push(record);
    }

    /// The header of a declaration: where it is and how its name reads.
    fn header(&self, name: &str, holder: &str, parent: Option<(&str, &str)>) -> Declared {
        header(self.scan.module, (name, holder), parent)
    }

    /// The written class and its methods; an unproved kind stays absent from the record.
    fn class(
        &mut self,
        node: &'m StmtClassDef,
        reading: &Reading<'_>,
        owner: Option<&Frame<'_>>,
    ) -> Result<Option<(Frame<'m>, Local)>, Unwritable> {
        let known = kind::of(node, reading);
        if !node.keywords().is_empty() && known.is_none() {
            return Ok(None);
        }
        let kind_known = known.is_some();
        let found = known.unwrap_or(kind::Class {
            foreign: true,
            kind: Kind::Plain,
            bases: Vec::new(),
        });
        let class_kind = found.kind;
        let module: &'m Module = self.scan.module;
        let name = node.name.as_str();
        let holder = owner.map_or(module.name.as_str(), |frame| frame.qualname.as_str());
        let qualname = format!("{holder}.{name}");
        let id = definition_id(module, Def::Class(node), &qualname);
        let bound = Bound::of(&node.body);
        let attributes =
            members::attributes(&mut self.scan, node, &bound, class_kind, self.postponed)?;
        let test_class =
            self.tests.is_some() && owner.is_none() && pytest::test_class(node, &bound);
        let stable_owner = self.stores.is_some_and(|stores| {
            stores.stable_owner(node.name.as_str())
                && ((node.decorator_list.is_empty()
                    && node.bases().is_empty()
                    && node.keywords().is_empty()
                    && node.type_params.is_none())
                    || self.project.plain_class(&qualname, stores))
        });
        if let Some(code) = &mut self.code {
            code.method_headers(&mut self.scan, (&qualname, &id), node);
        }
        let methods = self.methods(node, &bound, (&qualname, &id), test_class, stable_owner);
        let closed = (stable_owner || self.project.enum_owners.contains(&qualname))
            && self
                .stores
                .is_some_and(|stores| stores.closed_inventory(name))
            && members::closed(node, &attributes, methods.len(), self.postponed);
        if !attributes.annotations.is_empty() {
            self.fields.push(found::ClassFields {
                owner: qualname.clone(),
                hidden: bound.names(),
                annotations: attributes.annotations,
            });
        }
        let parent = owner.map(|frame| (frame.qualname.as_str(), frame.id.as_str()));
        let header = self.header(name, holder, parent);
        let word = match class_kind {
            Kind::Plain => ClassKind::Class,
            Kind::Protocol => ClassKind::Protocol,
            Kind::Enum => ClassKind::Enum,
        };
        let mut data = ClassData::declared(header, word);
        if !kind_known {
            data.class_kind = None;
        }
        data.source_member_owner_static = Some(stable_owner);
        data.enum_members = attributes.literals;
        data.member_inventories = vec![
            inventory(
                MemberKind::Attribute,
                attributes
                    .declarations
                    .iter()
                    .map(|item| item.definition_id.clone())
                    .collect(),
                closed,
            ),
            inventory(
                MemberKind::Method,
                methods
                    .iter()
                    .map(|(_, id)| FactId::new(id.as_str()))
                    .collect(),
                closed,
            ),
        ];
        data.attribute_declarations = attributes.declarations;
        data.base_declarations = self.bases(&id, class_kind, &found.bases)?;
        self.out.push(
            self.scan
                .record(Def::Class(node), (holder, name), SymbolFact::Class(data)),
        );
        for (record, _) in methods {
            self.out.push(record);
        }
        let frame = Frame {
            node,
            qualname,
            id,
            bound,
            open: false,
        };
        let local = Local {
            kind: class_kind,
            kind_known,
            foreign: found.foreign,
        };
        Ok(Some((frame, local)))
    }

    /// `_base_declaration`: one resolved declaration for each base of a class. The list is the
    /// class statement, so a base that it does not name is a base that the class lacks.
    fn bases(
        &mut self,
        class: &str,
        class_kind: Kind,
        bases: &[BaseSite<'_>],
    ) -> Result<Vec<BaseDeclaration>, Unwritable> {
        let module = self.scan.module;
        let mut found = Vec::new();
        for base in bases {
            let expression = self.scan.text(Some(base.expr))?.unwrap_or_default();
            let crate::module::Location { line, column, .. } = module.location(base.expr);
            let relationship_kind = if base.protocol && class_kind != Kind::Protocol {
                InheritanceKind::Realizes
            } else {
                InheritanceKind::Inherits
            };
            let id = stable_id(
                "BASE",
                &[
                    Part::Text(class),
                    Part::Number(line),
                    Part::Number(column),
                    Part::Text(&expression),
                ],
            );
            found.push(BaseDeclaration {
                candidate_count: 1,
                candidates_truncated: Some(false),
                evidence_ids: vec![EvidenceId::new(self.scan.evidence(base.expr))],
                expression,
                id: FactId::new(id),
                reason: Some("explicit base with a proven binding".to_owned()),
                relationship_kind,
                status: Status::Resolved,
                targets: vec![base.target.clone()],
            });
        }
        Ok(found)
    }

    /// The methods of a class body that bind their name once, each with its record and id.
    fn methods(
        &mut self,
        node: &'m StmtClassDef,
        bound: &Bound,
        (qualname, id): (&str, &str),
        test_class: bool,
        stable_owner: bool,
    ) -> Vec<(Record<SymbolFact>, String)> {
        let mut found = Vec::new();
        let imports = self
            .overload_imports
            .iter()
            .filter(|((name, _), _)| bound.unbound(name))
            .map(|(key, start)| (*key, *start))
            .collect();
        let overloads = bound.overloads_with_imports(&node.body, &imports);
        for statement in &node.body {
            if let (Stmt::If(branch), Some(code)) = (statement, &mut self.code) {
                code.conditional_methods(&mut self.scan, (qualname, id), branch, bound, &imports);
            }
            let Stmt::FunctionDef(function) = statement else {
                continue;
            };
            let name = function.name.as_str();
            if members::mangled(name) {
                continue;
            }
            let sole = bound.sole(name, statement.range().start());
            if !sole
                && self.code.is_some()
                && (overload_target(function, overloads.get(name), &imports)
                    || members::property_accessors(&node.body, name, bound, self.binders))
            {
                self.decorated(function, Some((qualname, id)), true);
            }
            if !sole {
                continue;
            }
            let marked = || {
                self.tests
                    .as_ref()
                    .filter(|tests| test_class && tests.function(function, Some(bound)))
                    .map(|_| MethodKind::Instance)
            };
            let Some(method) = members::method_kind(function, self.binders).or_else(marked) else {
                self.decorated(function, Some((qualname, id)), true);
                continue;
            };
            // The constructor is its own kind: its signature has no return position (AD-550).
            let method = match (name, method) {
                ("__init__", MethodKind::Instance) => MethodKind::Constructor,
                (_, kind) => kind,
            };
            let header = self.header(name, qualname, Some((qualname, id)));
            let is_test = test_class && name.starts_with("test_");
            let mut fact = self.scan.callable(function, header, Some(method), is_test);
            // Keep the written method and its call sites even when the binding can change.
            if let SymbolFact::Method(data) = &mut fact {
                data.source_member_binding_static = Some(
                    stable_owner
                        && !self
                            .stores
                            .is_some_and(|stores| stores.can_replace_binding(name)),
                );
            }
            let record = self
                .scan
                .record(Def::Function(function), (qualname, name), fact);
            let own = record.fact_id().as_str().to_owned();
            self.sources.push(Source {
                node: function,
                qualname: format!("{qualname}.{name}"),
                id: own.clone(),
                is_method: true,
                annotation_hidden: bound
                    .names()
                    .into_iter()
                    .chain(scope::type_names(function))
                    .collect(),
                slots: members::slots(&node.body),
            });
            found.push((record, own));
        }
        found
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/survey/declared/declared_tests.rs"]
mod tests;
