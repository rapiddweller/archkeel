// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Source declarations and their lexical parents. The inventory stays partial (AD-351).

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::data::{CallableData, ClassData, Declared, ValueData};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName, PackageName};
use archkeel_facts::nested::{AttributeDeclaration, MemberInventory, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{
    Area, ClassKind, EvidenceClass, InventoryStatus, MemberKind, MethodKind, SymbolCategory,
};
use archkeel_facts::{Record, SymbolFact};

use crate::builder::Builder;
use crate::definitions::{Access, Definition, Form, Owner};
use crate::tree::Module;

mod declarations;
use declarations::{site_id, visibility_detail};

/// Where a definition stands: its qualified name and the definition that holds it.
struct Place {
    qualified: String,
    parent: Option<usize>,
}

/// The qualified name of a module item: the module, the inline modules and the name.
pub(crate) fn item_name(module: &str, def: &Definition) -> String {
    let path = def.scope.iter().chain([&def.name]);
    path.fold(module.to_owned(), |id, part| format!("{id}.{part}"))
}

/// Only a holder declared in the same scope gets a member in its inventory.
fn place(module: &str, defs: &[Definition]) -> Vec<Option<Place>> {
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
            let holder = match &def.owner {
                Owner::Module => {
                    return Some(Place {
                        qualified: item_name(module, def),
                        parent: None,
                    })
                }
                Owner::Trait(name) => held(def, &[Form::Trait], name),
                Owner::Impl(ty) => {
                    let holder = ty
                        .local_name
                        .as_deref()
                        .and_then(|name| held(def, &[Form::Struct, Form::Enum, Form::Alias], name));
                    if holder.is_none() && def.form == Form::Function {
                        let scope = def
                            .scope
                            .iter()
                            .fold(module.to_owned(), |path, part| format!("{path}.{part}"));
                        return Some(Place {
                            qualified: format!("{scope}.impl.{}.{}", ty.written, def.name),
                            parent: None,
                        });
                    }
                    holder
                }
            }?;
            Some(Place {
                qualified: format!("{}.{}", item_name(module, defs.get(holder)?), def.name),
                parent: Some(holder),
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
    let attr_receipt = MemberInventory {
        definition_ids: attributes.to_vec(),
        kind: MemberKind::Attribute,
        reason: fields_partial.map(str::to_owned),
        schema_version: "1.0.0".to_owned(),
        status: if fields_partial.is_none() {
            InventoryStatus::Complete
        } else {
            InventoryStatus::Partial
        },
    };
    let method_receipt = MemberInventory {
        definition_ids: methods.to_vec(),
        kind: MemberKind::Method,
        reason: Some(
            "Members of an impl block in another module and members that a macro generates are not read"
                .to_owned(),
        ),
        schema_version: "1.0.0".to_owned(),
        status: InventoryStatus::Partial,
    };
    vec![attr_receipt, method_receipt]
}

fn fact(
    def: &Definition,
    fields_partial: Option<&str>,
    header: Declared,
    attributes: Vec<AttributeDeclaration>,
    methods: &[FactId],
) -> SymbolFact {
    let value = |category| {
        let mut data = ValueData::declared(header.clone(), category, None);
        if let Some(annotation) = &def.annotation {
            data.annotation = Nullable::Value(annotation.clone());
        }
        data
    };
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
                data.enum_members = Some(def.variants.iter().map(|v| v.name.clone()).collect());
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
    /// The symbol records of one module. A definition that the scan cannot read gives no record
    /// and no gap (AD-351).
    pub(crate) fn symbols(&mut self, module: &Module) {
        let defs = &module.scan.definitions;
        let places = place(&module.module, defs);
        let ids: Vec<Option<String>> = (defs.iter().zip(&places))
            .map(|(def, found)| {
                found
                    .as_ref()
                    .map(|at| id(&module.module, &at.qualified, def))
            })
            .collect();
        let parents = defs
            .iter()
            .zip(&places)
            .zip(&ids)
            .filter_map(|((def, place), id)| {
                Some((def, place.as_ref()?.qualified.as_str(), id.as_deref()?))
            });
        self.callable_bodies(module, parents);
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for found in places.iter().flatten() {
            *counts.entry(found.qualified.as_str()).or_default() += 1;
        }
        let mut methods: BTreeMap<usize, Vec<FactId>> = BTreeMap::new();
        for ((def, found), identity) in defs.iter().zip(&places).zip(&ids) {
            let held = found.as_ref().and_then(|at| at.parent);
            if let (Some(held), Some(identity), Form::Function) = (held, identity, def.form) {
                methods
                    .entry(held)
                    .or_default()
                    .push(FactId::new(identity.as_str()));
            }
        }
        for (index, (def, found)) in defs.iter().zip(&places).enumerate() {
            let (Some(at), Some(Some(identity))) = (found, ids.get(index)) else {
                continue;
            };
            let holder = at.parent.and_then(|held| places.get(held)?.as_ref());
            let lexical = at.parent.and_then(|held| ids.get(held)?.clone());
            let header = Declared {
                module: ModuleName::new(&module.module),
                package: PackageName::new(module.package()),
                name: def.name.clone(),
                qualified_name: at.qualified.clone(),
                parent: holder.map(|held| held.qualified.clone()),
                lexical_parent_id: lexical.map(FactId::new),
                unique: (at.parent.is_some() || def.owner == Owner::Module)
                    && counts.get(at.qualified.as_str()) == Some(&1),
                visibility: visibility_detail(&def.access, &def.name),
            };
            let signature = def
                .signature
                .as_ref()
                .filter(|_| header.unique && !module.gated);
            let evidence = self.cite(&module.rel, &def.site);
            let attributes = self.struct_attributes(module, &at.qualified, def);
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
                self.write_signature(&module.rel, signature, call);
            }
            let id = FactId::new(identity.as_str());
            self.declaration(id, &at.qualified, evidence, data);
        }
    }

    fn struct_attributes(
        &mut self,
        module: &Module,
        owner_qualified: &str,
        def: &Definition,
    ) -> Vec<AttributeDeclaration> {
        if def.form == Form::Enum {
            let vis = visibility_detail(&def.access, &def.name);
            return def
                .variants
                .iter()
                .map(|variant| {
                    self.attribute_declaration(
                        module,
                        owner_qualified,
                        &variant.name,
                        &variant.site,
                        variant.payload.clone(),
                        vis.clone(),
                    )
                })
                .collect();
        }
        def.fields
            .iter()
            .map(|field| {
                self.attribute_declaration(
                    module,
                    owner_qualified,
                    &field.name,
                    &field.site,
                    field.ty.clone(),
                    visibility_detail(&field.access, &field.name),
                )
            })
            .collect()
    }

    fn attribute_declaration(
        &mut self,
        module: &Module,
        owner_qualified: &str,
        name: &str,
        site: &crate::site::Site,
        annotation: Option<String>,
        visibility: VisibilityDetail,
    ) -> AttributeDeclaration {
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
        let evd = self.cite(&module.rel, site);
        AttributeDeclaration {
            shape: None,
            annotation,
            constant: Nullable::Absent,
            decorator_evidence_ids: None,
            decorators: None,
            definition_id: FactId::new(field_id),
            evidence_ids: vec![EvidenceId::new(evd)],
            inferred_builtin_type: None,
            literal_value: None,
            name: name.to_owned(),
            is_static: None,
            visibility,
        }
    }

    fn write_signature(
        &mut self,
        rel: &str,
        signature: &crate::definitions::Signature,
        call: &mut CallableData,
    ) {
        call.signature_complete = Some(true);
        call.signature_evidence_id = Some(self.cite_span(rel, &signature.site));
        call.parameter_list_evidence_id = Some(self.cite_span(rel, &signature.list));
        call.parameters = signature
            .parameters
            .iter()
            .map(|(name, position, ty)| archkeel_facts::nested::Parameter {
                name: name.clone(),
                kind: "positional".to_owned(),
                annotation: ty.as_ref().map(|site| site.excerpt.clone()),
                annotation_evidence_id: ty.as_ref().map(|site| self.cite_span(rel, site)),
                position_evidence_id: Some(self.cite_span(rel, position)),
                default: None,
                default_known: true,
                shape: None,
            })
            .collect();
        if let Some(ty) = &signature.return_type {
            call.returns = Some(ty.excerpt.clone());
            call.returns_evidence_id = Some(self.cite_span(rel, ty));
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
                public.contains(name) || (call.writes_pub && names.contains(name))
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
        visibility.basis = "macro_call".to_owned();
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
