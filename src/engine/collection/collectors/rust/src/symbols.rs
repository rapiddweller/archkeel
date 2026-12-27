// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Source declarations and their lexical parents. The inventory stays partial (AD-351).

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::data::{CallableData, ClassData, Declared, ValueData};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::{AttributeDeclaration, MemberInventory};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::type_shape::TypeShape;
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, InventoryStatus, MemberKind, MethodKind, SymbolCategory,
};
use archkeel_facts::{Record, SymbolFact};

use crate::builder::{Builder, SignatureTypes};
use crate::definitions::{Access, Definition, Field, FieldKind, Form, Owner};
use crate::modules::Index;
use crate::tree::Module;
use crate::type_reach_written::Definitions;

mod declarations;
use declarations::{site_id, visibility_detail};

/// Where a definition stands: its qualified name and the definition that holds it.
struct Place {
    id: FactId,
    qualified: String,
    parent: Option<usize>,
}

/// The qualified name of a module item: the module, the inline modules and the name.
pub(crate) fn item_name(module: &str, def: &Definition) -> String {
    let path = def.scope.iter().chain([&def.name]);
    path.fold(module.to_owned(), |id, part| format!("{id}.{part}"))
}

/// The place of each definition. Only a holder declared in the same scope gets a member in its inventory.
fn place(source: &Module, definitions: &mut Definitions) -> Vec<Option<Place>> {
    let module = &source.module;
    let defs = &source.scan.definitions;
    let held = |def: &Definition, forms: &[Form], name: &str| {
        defs.iter().position(|other| {
            other.owner == Owner::Module
                && other.scope == def.scope
                && other.name == name
                && forms.contains(&other.form)
        })
    };
    defs.iter()
        .map(|def| {
            let method = def.owner != Owner::Module && def.form == Form::Function;
            let parent = match &def.owner {
                Owner::Module => None,
                Owner::Trait(name) => Some(held(def, &[Form::Trait], name)?),
                Owner::Impl(ty) => {
                    let forms = [Form::Struct, Form::Enum, Form::Alias];
                    let holder =
                        (ty.local_name.as_deref()).and_then(|name| held(def, &forms, name));
                    if holder.is_none() && !method {
                        return None;
                    }
                    holder
                }
            };
            let qualified = match (parent, &def.owner) {
                (Some(holder), _) => {
                    format!("{}.{}", item_name(module, defs.get(holder)?), def.name)
                }
                (None, Owner::Impl(ty)) => {
                    let scope = def.scope.iter();
                    let scope = scope.fold(module.clone(), |path, part| format!("{path}.{part}"));
                    format!("{scope}.impl.{}.{}", ty.written, def.name)
                }
                (None, _) => item_name(module, def),
            };
            let id = FactId::new(id(module, &qualified, def));
            if def.form != Form::Macro && !method {
                let at = (source.rel.clone(), def.site.line, def.site.column);
                let is_type = matches!(
                    def.form,
                    Form::Struct | Form::Enum | Form::Trait | Form::Alias
                );
                definitions
                    .entry((module.clone(), at))
                    .and_modify(|v| *v = None)
                    .or_insert_with(|| {
                        Some(crate::type_reach_written::Declaration {
                            id: id.clone(),
                            type_name: is_type.then(|| qualified.clone()),
                        })
                    });
            }
            Some(Place {
                id,
                qualified,
                parent,
            })
        })
        .collect()
}

/// The member receipts of a class-like definition. Method inventories stay partial because another
/// module or macro may add inherent methods (AD-351); struct field inventories are complete when
/// all named fields are read without non-inert attributes.
fn inventories(
    attributes: &[FactId],
    fields_partial: Option<&str>,
    methods: &[FactId],
) -> Vec<MemberInventory> {
    let receipt = |kind, ids: &[FactId], reason: Option<&str>| MemberInventory {
        definition_ids: ids.to_vec(),
        kind,
        reason: reason.map(str::to_owned),
        listed: None,
        schema_version: "1.0.0".to_owned(),
        status: if reason.is_none() {
            InventoryStatus::Complete
        } else {
            InventoryStatus::Partial
        },
    };
    let unread = "Members of an impl block in another module and members that a macro generates are not read";
    vec![
        receipt(MemberKind::Attribute, attributes, fields_partial),
        receipt(MemberKind::Method, methods, Some(unread)),
    ]
}

fn fact(
    def: &Definition,
    fields_partial: Option<&str>,
    header: Declared,
    attributes: Vec<AttributeDeclaration>,
    methods: &[FactId],
) -> SymbolFact {
    let value = |category| ValueData::declared(header.clone(), category, None);
    match def.form {
        Form::Function if def.owner == Owner::Module => {
            let mut data = CallableData::declared(header, None);
            data.is_async = def.is_async.then_some(true);
            data.is_test = def.is_test.then_some(true);
            data.body_end_line = def.body_end_line;
            SymbolFact::Function(data)
        }
        Form::Function => {
            let kind = if def.receiver {
                MethodKind::Instance
            } else {
                MethodKind::Static
            };
            let mut data = CallableData::declared(header, Some(kind));
            data.is_async = def.is_async.then_some(true);
            data.body_end_line = def.body_end_line;
            if def.receiver {
                data.receiver_parameter = Nullable::Value("self".to_owned());
            }
            SymbolFact::Method(data)
        }
        Form::Struct | Form::Enum | Form::Trait => {
            let kind = match def.form {
                Form::Struct => ClassKind::Class,
                Form::Enum => ClassKind::Enum,
                _ => ClassKind::Protocol,
            };
            let mut data = ClassData::declared(header, kind);
            let field_ids: Vec<FactId> = attributes
                .iter()
                .map(|field| field.definition_id.clone())
                .collect();
            data.member_inventories = inventories(&field_ids, fields_partial, methods);
            data.attribute_declarations = attributes;
            if def.form == Form::Enum {
                data.enum_members = Some(def.fields.iter().map(|v| v.name.clone()).collect());
            }
            SymbolFact::Class(data)
        }
        Form::Constant => SymbolFact::Constant(value(Some(SymbolCategory::Constant))),
        Form::Static => SymbolFact::StaticConstant(value(None)),
        Form::Alias => SymbolFact::TypeAlias(value(Some(SymbolCategory::TypeAlias))),
        Form::Macro => SymbolFact::Macro(value(Some(SymbolCategory::Macro))),
    }
}

pub(crate) fn id(module: &str, qualified: &str, def: &Definition) -> String {
    site_id(module, qualified, &def.site)
}

impl Builder {
    pub(crate) fn symbols(&mut self, index: &Index<'_>, modules: &[Module]) -> Definitions {
        let mut definitions = Definitions::new();
        let placed: Vec<_> = modules
            .iter()
            .map(|module| place(module, &mut definitions))
            .collect();
        let types = self.signature_types(index, &definitions);
        for (module, places) in modules.iter().zip(placed) {
            self.module_symbols(module, &places, &types);
        }
        definitions
    }

    /// The symbol records of one module. A definition that the scan cannot read gives no record
    /// and no gap (AD-351).
    fn module_symbols(
        &mut self,
        module: &Module,
        places: &[Option<Place>],
        types: &SignatureTypes<'_>,
    ) {
        let defs = &module.scan.definitions;
        let parents = defs.iter().zip(places).filter_map(|(def, place)| {
            let place = place.as_ref()?;
            Some((def, place.qualified.as_str(), place.id.as_str()))
        });
        self.callable_bodies(module, parents);
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for found in places.iter().flatten() {
            *counts.entry(found.qualified.as_str()).or_default() += 1;
        }
        let mut methods: BTreeMap<usize, Vec<FactId>> = BTreeMap::new();
        for (def, found) in defs.iter().zip(places) {
            let Some(at) = found else { continue };
            if let (Some(held), Form::Function) = (at.parent, def.form) {
                methods.entry(held).or_default().push(at.id.clone());
            }
        }
        for (index, (def, found)) in defs.iter().zip(places).enumerate() {
            let Some(at) = found else {
                continue;
            };
            let holder = at.parent.and_then(|held| places.get(held)?.as_ref());
            let header = Declared {
                module: ModuleName::new(&module.module),
                package: PackageName::new(module.package()),
                name: def.name.clone(),
                qualified_name: at.qualified.clone(),
                parent: holder.map(|held| held.qualified.clone()),
                lexical_parent_id: holder.map(|held| held.id.clone()),
                unique: (at.parent.is_some() || def.owner == Owner::Module)
                    && counts.get(at.qualified.as_str()) == Some(&1),
                visibility: visibility_detail(&def.access, &def.name),
            };
            let signature = def
                .signature
                .as_ref()
                .filter(|_| header.unique && !module.gated);
            let evidence = self.cite(&module.rel, &def.site);
            let attributes = def
                .fields
                .iter()
                .map(|field| self.attribute_declaration(module, &at.qualified, def, field, types))
                .collect();
            let mut data = fact(
                def,
                def.fields_partial,
                header,
                attributes,
                methods.get(&index).map_or(&[], Vec::as_slice),
            );
            if let (Some(signature), SymbolFact::Function(call) | SymbolFact::Method(call)) =
                (signature, &mut data)
            {
                self.write_signature(module, signature, call, types);
            }
            if let (Some(ty), SymbolFact::Constant(value) | SymbolFact::StaticConstant(value)) =
                (&def.annotation, &mut data)
            {
                value.annotation = Nullable::Value(ty.text().to_owned());
                value.annotation_shape = Some(types.at(module, &def.site, ty).0);
            }
            self.declaration(at.id.clone(), &at.qualified, evidence, data);
        }
    }

    fn attribute_declaration(
        &mut self,
        module: &Module,
        owner_qualified: &str,
        def: &Definition,
        field: &Field,
        types: &SignatureTypes<'_>,
    ) -> AttributeDeclaration {
        let Field { name, site, kind } = field;
        let evidence_ids = vec![EvidenceId::new(self.cite(&module.rel, site))];
        let (shape, visibility) = match kind {
            FieldKind::Struct { access, ty } => (
                ty.as_ref().map(|t| types.at(module, site, t).0),
                visibility_detail(access, name),
            ),
            FieldKind::Variant { payload } => {
                let shape = payload
                    .as_ref()
                    .map(|(shape, sites)| types.variant(module, shape, sites));
                (shape, visibility_detail(&def.access, &def.name))
            }
        };
        let qualified = format!("{owner_qualified}.{name}");
        let field_id = stable_id(
            "RSFLD",
            &[
                Part::Text(&module.module),
                Part::Text(&qualified),
                Part::Number(site.line),
                Part::Number(site.column),
            ],
        );
        AttributeDeclaration {
            annotation: shape
                .as_ref()
                .filter(|ty| !matches!(ty, TypeShape::Nothing {}))
                .map(|ty| ty.text().to_owned()),
            shape,
            constant: Nullable::Absent,
            decorator_evidence_ids: None,
            decorators: None,
            definition_id: FactId::new(field_id),
            evidence_ids,
            inferred_builtin_type: None,
            literal_value: None,
            name: name.to_owned(),
            is_static: None,
            visibility,
        }
    }

    fn write_signature(
        &mut self,
        module: &Module,
        signature: &crate::definitions::Signature,
        call: &mut CallableData,
        types: &SignatureTypes<'_>,
    ) {
        let rel = &module.rel;
        call.signature_complete = Some(true);
        call.signature_evidence_id = Some(self.cite_span(rel, &signature.site));
        call.parameter_list_evidence_id = Some(self.cite_span(rel, &signature.list));
        call.parameters = signature
            .parameters
            .iter()
            .map(|(name, position, ty)| archkeel_facts::nested::Parameter {
                name: name.clone(),
                kind: "positional".to_owned(),
                annotation: ty.as_ref().map(|ty| ty.site.excerpt.clone()),
                annotation_evidence_id: ty.as_ref().map(|ty| self.cite_span(rel, &ty.site)),
                position_evidence_id: Some(self.cite_span(rel, position)),
                default: None,
                default_known: true,
                omittable: Some(false),
                shape: ty
                    .as_ref()
                    .map(|ty| types.at(module, &ty.site, &ty.shape).0),
            })
            .collect();
        if let Some(ty) = &signature.return_type {
            call.returns = Some(ty.site.excerpt.clone());
            call.returns_evidence_id = Some(self.cite_span(rel, &ty.site));
            let (shape, error) = types.at(module, &ty.site, &ty.shape);
            call.returns_shape = Some(shape);
            call.returns_error_index = error;
        } else {
            call.returns_shape = Some(TypeShape::Primitive {
                text: "()".into(),
                name: "unit".into(),
            });
        }
    }
}

impl Builder {
    /// A module-level call of a workspace macro can publish an item (#1450). The scan does not
    /// expand the macro: one record without a name keeps `unused_public` open for the module.
    pub(crate) fn macro_publications(&mut self, modules: &[Module]) {
        let defs = || modules.iter().flat_map(|module| &module.scan.macro_defs);
        let names: BTreeSet<&str> = defs().map(|def| def.name.as_str()).collect();
        let mut public = BTreeSet::from(["pub"]);
        // A macro that names a publishing macro publishes too.
        loop {
            let before = public.len();
            let more = defs().filter(|def| def.words.iter().any(|w| public.contains(w.as_str())));
            public.extend(more.map(|def| def.name.as_str()).collect::<Vec<_>>());
            if public.len() == before {
                break;
            }
        }
        for module in modules {
            let publishes = |call: &&crate::scan::MacroCall| {
                let name = call.name.as_str();
                public.contains(name) || (call.words.contains("pub") && names.contains(name))
            };
            for call in module.scan.module_calls.iter().filter(publishes) {
                self.macro_publication(module, call);
            }
        }
    }

    fn macro_publication(&mut self, module: &Module, call: &crate::scan::MacroCall) {
        let scope = call.scope.iter();
        let holder = scope.fold(module.module.clone(), |id, part| format!("{id}.{part}"));
        let qualified = format!("{holder}.$item");
        let mut visibility = visibility_detail(&Access::Public, "$item");
        visibility.basis = archkeel_facts::nested::VisibilityDetail::UNREAD_NAME.to_owned();
        visibility.spelling = format!("{}!", call.name);
        let header = Declared {
            module: ModuleName::new(&module.module),
            package: PackageName::new(module.package()),
            name: "$item".to_owned(),
            qualified_name: qualified.clone(),
            parent: None,
            lexical_parent_id: None,
            unique: false,
            visibility,
        };
        let evidence = self.cite(&module.rel, &call.site);
        self.symbols.push(Record {
            id: FactId::new(site_id(&module.module, &qualified, &call.site)),
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("{qualified} declaration by {}!", call.name),
            subjects: vec![qualified],
            evidence_ids: vec![EvidenceId::new(evidence)],
            fact_ids: Vec::new(),
            data: SymbolFact::DynamicBinding(ValueData::declared(header, None, None)),
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/symbols_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/public_items_tests.rs"]
mod public_items;

#[cfg(test)]
#[path = "../tests/unit/symbols_enum_const_tests.rs"]
mod enum_const_tests;
