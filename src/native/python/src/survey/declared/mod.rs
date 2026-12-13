// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Collect declarations for each class, function, method and class attribute bound once (AD-518).
//! The reader writes nothing that it cannot prove. A name that another statement binds, a
//! decorator that may replace the object, a base that may change the kind and a text that native
//! cannot write give no record: the model then reads the name as absent, which decides nothing
//! (AD-512).

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::{CallableData, ClassData, Declared};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::nested::{BaseDeclaration, Parameter};
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, MemberKind, MethodKind, RelationshipKind, Status,
};
use archkeel_facts::{Record, SymbolFact};
use ruff_python_ast::{Expr, Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::Ranged;
use serde_json::{Map, Value};

use super::binders::Binders;
use super::bound::Bound;
use super::class_writes::ClassWrites;
use crate::declare::{definition_id, signature};
use crate::module::definition::Def;
use crate::module::{EvidenceMap, Module};
use kind::{keep, nested, BaseSite, Frame, Kind, Local, Reading};
pub(crate) use kind::{project, Project};
use members::inventory;
use reader::{header, Reader, Unwritable};

pub(super) mod found;
mod kind;
mod members;
pub(in crate::survey) mod placeholder;
pub(crate) mod pytest;
mod reader;
pub(in crate::survey) mod scope;
mod shape_names;
mod shape_text;
mod shapes;
mod sites;
mod values;
pub(crate) use found::{Found, Source};
pub(crate) use shapes::attach as attach_shapes;
pub(crate) use sites::{site_records, Context};

/// The declarations of one module. A module that native cannot read completely has none.
pub(crate) fn records<'m>(
    module: &'m Module,
    binders: &Binders,
    bound: &Bound,
    writes: Option<&'m ClassWrites>,
    (evidence, project, pytest): (&mut EvidenceMap, &Project, Option<&pytest::Imports<'_>>),
) -> Found<'m> {
    let mut scratch = EvidenceMap::new();
    let mut writer = Writer {
        scan: Reader {
            module,
            evidence_map: &mut scratch,
            shadowed: Reader::shadowed(binders),
            writes,
        },
        binders,
        bound,
        project,
        tests: pytest.and_then(|imports| pytest::ModuleTests::of(module, bound, imports)),
        code_index: pytest.is_some(),
        out: Vec::new(),
        fields: Vec::new(),
        sources: Vec::new(),
    };
    let done = writer.run();
    let Writer {
        mut out,
        sources,
        fields,
        ..
    } = writer;
    if done.is_err() {
        return Found::default();
    }
    evidence.extend(scratch);
    out.sort_by(|left, right| left.id.as_str().cmp(right.id.as_str()));
    Found {
        index: 0,
        records: out,
        sources,
        fields,
    }
}

struct Writer<'m, 'b> {
    scan: Reader<'m, 'b>,
    binders: &'b Binders,
    bound: &'b Bound,
    project: &'b Project,
    tests: Option<pytest::ModuleTests<'m>>,
    code_index: bool,
    out: Vec<Record<SymbolFact>>,
    sources: Vec<Source<'m>>,
    fields: Vec<found::ClassFields<'m>>,
}

impl<'m> Writer<'m, '_> {
    fn run(&mut self) -> Result<(), Unwritable> {
        let module: &'m Module = self.scan.module;
        let body = &module.tree.body;
        let bound = self.bound;
        let mut pending = Vec::new();
        // The classes of the module body with a record, by name.
        let mut local: HashMap<String, Local> = HashMap::new();
        for statement in body {
            let start = statement.range().start();
            match statement {
                Stmt::FunctionDef(node) if bound.sole(node.name.as_str(), start) => {
                    self.function(node)?;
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
                    let found = values::records(&mut self.scan, statement, &reading, &self.out);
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

    /// A function of the module body that no decorator can replace.
    fn function(&mut self, node: &'m StmtFunctionDef) -> Result<(), Unwritable> {
        let is_test = self
            .tests
            .as_ref()
            .is_some_and(|tests| tests.function(node, None))
            || (!self.code_index
                && node.name.as_str().starts_with("test_")
                && crate::discover::is_test_source(&self.scan.module.rel));
        if !node.decorator_list.is_empty() && (!self.code_index || !is_test) {
            return Ok(());
        }
        let holder = &self.scan.module.name;
        let header = self.header(node.name.as_str(), holder, None);
        let fact = self.callable(node, header, None, is_test)?;
        let qualname = format!("{holder}.{}", node.name.as_str());
        let id = definition_id(self.scan.module, Def::Function(node), &qualname);
        self.sources.push(Source {
            node,
            qualname,
            id,
            is_method: false,
            annotation_hidden: scope::type_names(node),
            slots: Some(HashSet::new()),
        });
        self.push(Def::Function(node), (holder, node.name.as_str()), fact)
    }

    /// The header of a declaration: where it is and how its name reads.
    fn header(&self, name: &str, holder: &str, parent: Option<(&str, &str)>) -> Declared {
        header(self.scan.module, (name, holder), parent)
    }

    /// A function or a method with the text of its signature.
    fn callable(
        &mut self,
        node: &StmtFunctionDef,
        header: Declared,
        method: Option<MethodKind>,
        is_test: bool,
    ) -> Result<SymbolFact, Unwritable> {
        let mut map = Map::new();
        // A text that native cannot write leaves the signature unread, not the module: the names
        // and kinds of the parameters stay, `signature_complete` is false (AD-550) and the written
        // types ride in the shapes.
        let text = |expr: Option<&Expr>| self.scan.written_text(expr);
        let complete = signature(&text, node, &mut map).is_ok();
        if !complete {
            map.clear();
            let lenient = |expr: Option<&Expr>| -> Result<Option<String>, Unwritable> {
                Ok(self.scan.text(expr).ok().flatten())
            };
            signature(&lenient, node, &mut map)?;
        }
        let mut data = CallableData::declared(header, method);
        data.parameters = serde_json::from_value::<Vec<Parameter>>(
            map.remove("parameters").unwrap_or(Value::Null),
        )
        .map_err(|_| Unwritable)?;
        data.returns = match map.remove("returns") {
            Some(Value::String(text)) => Some(text),
            _ => None,
        };
        data.is_async = node.is_async.then_some(true);
        data.is_test = is_test.then_some(true);
        data.signature_complete = Some(complete);
        // The first positional parameter of an instance method, a class method or a constructor is its receiver.
        // The collector states it, so that no later step reads a parameter name as a receiver.
        let has_receiver = matches!(
            method,
            Some(
                archkeel_facts::vocab::MethodKind::Instance
                    | archkeel_facts::vocab::MethodKind::Class
                    | archkeel_facts::vocab::MethodKind::Constructor
            )
        );
        if let (true, Some(Value::String(name))) = (has_receiver, map.remove("receiver_parameter"))
        {
            data.receiver_parameter = archkeel_facts::nullable::Nullable::Value(name);
        }
        if let Some(decorator) = node.decorator_list.first() {
            if let Expr::Name(name) = &decorator.expression {
                data.decorators = vec![name.id.to_string()];
            }
        }
        Ok(match method {
            Some(_) => SymbolFact::Method(data),
            None => SymbolFact::Function(data),
        })
    }

    /// The written class and its methods; an unproved kind stays absent from the record.
    fn class(
        &mut self,
        node: &'m StmtClassDef,
        reading: &Reading<'_>,
        owner: Option<&Frame<'_>>,
    ) -> Result<Option<(Frame<'m>, Local)>, Unwritable> {
        if node
            .arguments
            .as_ref()
            .is_some_and(|arguments| !arguments.keywords.is_empty())
        {
            return Ok(None);
        }
        let known = kind::of(node, reading);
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
        let attributes = members::attributes(&mut self.scan, node, &bound, class_kind)?;
        if !attributes.annotations.is_empty() {
            self.fields.push(found::ClassFields {
                owner: qualname.clone(),
                hidden: bound.names(),
                annotations: attributes.annotations,
            });
        }
        let test_class =
            self.tests.is_some() && owner.is_none() && pytest::test_class(node, &bound);
        let methods = self.methods(node, &bound, (&qualname, &id), test_class)?;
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
        data.enum_members = attributes.literals;
        data.member_inventories = vec![
            inventory(
                MemberKind::Attribute,
                attributes
                    .declarations
                    .iter()
                    .map(|item| item.definition_id.clone())
                    .collect(),
            ),
            inventory(
                MemberKind::Method,
                methods
                    .iter()
                    .map(|(_, id)| FactId::new(id.as_str()))
                    .collect(),
            ),
        ];
        data.attribute_declarations = attributes.declarations;
        data.base_declarations = self.bases(&id, class_kind, &found.bases)?;
        self.push(Def::Class(node), (holder, name), SymbolFact::Class(data))?;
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
                RelationshipKind::Realizes
            } else {
                RelationshipKind::Inherits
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
                candidates_truncated: None,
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
    ) -> Result<Vec<(Record<SymbolFact>, String)>, Unwritable> {
        let module: &'m Module = self.scan.module;
        let mut found = Vec::new();
        for statement in &node.body {
            let Stmt::FunctionDef(function) = statement else {
                continue;
            };
            let name = function.name.as_str();
            if members::mangled(name) || !bound.sole(name, statement.range().start()) {
                continue;
            }
            let marked = || {
                self.tests
                    .as_ref()
                    .filter(|tests| test_class && tests.function(function, Some(bound)))
                    .map(|_| MethodKind::Instance)
            };
            let Some(method) = members::method_kind(function, self.binders).or_else(marked) else {
                continue;
            };
            // The constructor is its own kind: its signature has no return position (AD-550).
            let method = match (name, method) {
                ("__init__", MethodKind::Instance) => MethodKind::Constructor,
                (_, kind) => kind,
            };
            let header = self.header(name, qualname, Some((qualname, id)));
            let is_test = test_class && name.starts_with("test_");
            let fact = self.callable(function, header, Some(method), is_test)?;
            let record = self.record(Def::Function(function), name, qualname, fact)?;
            let own = definition_id(
                module,
                Def::Function(function),
                &format!("{qualname}.{name}"),
            );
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
        Ok(found)
    }

    fn push(
        &mut self,
        def: Def<'_>,
        (holder, name): (&str, &str),
        fact: SymbolFact,
    ) -> Result<(), Unwritable> {
        let record = self.record(def, name, holder, fact)?;
        self.out.push(record);
        Ok(())
    }

    fn record(
        &mut self,
        def: Def<'_>,
        name: &str,
        holder: &str,
        fact: SymbolFact,
    ) -> Result<Record<SymbolFact>, Unwritable> {
        let module = self.scan.module;
        let qualname = format!("{holder}.{name}");
        let range = def.range(module.text());
        let evidence = self.scan.evidence(&range);
        let mut subjects = vec![qualname.clone(), module.name.clone()];
        subjects.sort();
        Ok(Record {
            id: FactId::new(definition_id(module, def, &qualname)),
            evidence_class: EvidenceClass::Fact,
            area: Area::RepositoryTopology,
            title: name.to_owned(),
            subjects,
            evidence_ids: vec![EvidenceId::new(evidence)],
            fact_ids: Vec::new(),
            data: fact,
        })
    }
}

#[cfg(test)]
#[path = "declared_tests.rs"]
mod tests;
