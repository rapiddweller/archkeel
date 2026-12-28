// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Translate compiler targets and bound names into architecture identities.

use archkeel_facts::data::{
    GapEffect, ImportData, RuntimeSiteKind, TrojanHorseForm, TrojanHorseSite,
};
use archkeel_facts::envelope::Target;
use archkeel_facts::identity::{Part, module_identity, package_of, stable_id};
use archkeel_facts::ids::{FactId, ModuleName, PackageName};
use archkeel_facts::vocab::{Area, EvidenceClass, Kind};
use archkeel_facts::{GapFact, ImportFact, Record};
use serde::Serialize;

use crate::records::{Place, Plan};
use crate::runtime::Operation;

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Form {
    Import,
    Reexport,
    ImportEquals,
    DynamicImport,
    ImportType,
    Require,
}

impl Form {
    pub(crate) fn name(self) -> &'static str {
        self.as_str()
    }

    pub(crate) fn runtime_call(self) -> bool {
        matches!(self, Self::DynamicImport | Self::Require)
    }

    /// The record kind of the form (archkeel-facts, AD-345).
    fn kind(self) -> Kind {
        match self {
            Form::Import => Kind::Import,
            Form::Reexport => Kind::Reexport,
            Form::ImportEquals => Kind::ImportEquals,
            Form::DynamicImport => Kind::DynamicImport,
            Form::ImportType => Kind::ImportType,
            Form::Require => Kind::Require,
        }
    }

    fn as_str(self) -> &'static str {
        self.kind().as_str()
    }
}

/// The import fact of the form of a reference.
fn fact(form: Form, data: ImportData) -> ImportFact {
    match form {
        Form::Import => ImportFact::Import(data),
        Form::Reexport => ImportFact::Reexport(data),
        Form::ImportEquals => ImportFact::ImportEquals(data),
        Form::DynamicImport => ImportFact::DynamicImport(data),
        Form::ImportType => ImportFact::ImportType(data),
        Form::Require => ImportFact::Require(data),
    }
}

#[derive(Clone, Serialize)]
pub(crate) struct Hop {
    pub(crate) file: String,
    pub(crate) symbol: String,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Resolution {
    Local {
        file: String,
        runtime_file: Option<String>,
        declaration_file: Option<String>,
    },
    External {
        package: String,
    },
    Builtin {
        name: String,
    },
    Unresolved {
        reason: String,
    },
}

impl Resolution {
    fn target(self, namespace: &str, import_id: FactId, specifier: &str) -> Result<Target, String> {
        Ok(match self {
            Self::Local {
                file,
                runtime_file,
                declaration_file,
            } => Target::Local {
                import_id,
                module: ModuleName::new(
                    module_identity(namespace, &file)
                        .map_err(|_| format!("invalid compiler target: {file}"))?,
                ),
                file,
                runtime_file,
                declaration_file,
            },
            Self::External { package } => Target::External {
                import_id,
                package: PackageName::new(package),
            },
            Self::Builtin { name } => Target::Builtin { import_id, name },
            Self::Unresolved { reason } => Target::Unresolved {
                import_id,
                reason,
                specifier: specifier.to_owned(),
            },
        })
    }
}

#[derive(Serialize)]
pub(crate) struct Import {
    pub(crate) form: Form,
    pub(crate) site: Place,
    pub(crate) specifier: Option<String>,
    pub(crate) type_only: bool,
    #[serde(skip)]
    pub(crate) named_type_import: bool,
    pub(crate) module_level: bool,
    pub(crate) fixed_runtime_load: bool,
    pub(crate) target: Resolution,
    /// Each written name of the built-in module of the specifier (`ImportData::builtin_names`).
    pub(crate) builtin_names: Vec<String>,
    pub(crate) symbol: Option<String>,
    pub(crate) binding: Option<String>,
    pub(crate) symbols_known: bool,
    pub(crate) reexport_chain: Option<Vec<Hop>>,
    pub(crate) route_complete: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) operation: Option<Operation>,
}

impl Import {
    fn computed(&self, module: &str) -> Result<GapFact, String> {
        let reason = format!("Computed {} cannot be resolved", self.form.as_str());
        let mut fact = GapFact::resolution(&reason, module);
        if let GapFact::SourceResolutionGap(data) = &mut fact {
            let site = self
                .operation
                .as_ref()
                .and_then(|op| op.site(&self.site.file, module));
            data.effect = Some(GapEffect::EveryModule);
            data.window_inventory_incomplete = site.is_none();
            data.runtime_site_kind = site.as_ref().map(|_| RuntimeSiteKind::DynamicImport);
            data.runtime_site = site;
            let line = u32::try_from(self.site.line).map_err(|e| e.to_string())?;
            data.trojan_horse = data.runtime_site.as_ref().map(|_| TrojanHorseSite {
                form: Some(TrojanHorseForm::Loader),
                site_name: None,
                line,
                line_only: true,
                scope: None,
                statement: None,
                binding: None,
                exposed_to: Vec::new(),
            });
        }
        Ok(fact)
    }

    pub(crate) fn record(
        self,
        namespace: &str,
        path: &str,
        module: &str,
        plan: &mut Plan,
        targets: &mut Vec<Target>,
    ) -> Result<(), String> {
        if self.site.file != path {
            return Err("incorrect compiler import location".to_owned());
        }
        let row = self.site.evidence();
        let evidence = row.id.clone();
        plan.evidence.push(row);
        let Some(specifier) = self.specifier else {
            let reason = format!("Computed {} cannot be resolved", self.form.as_str());
            plan.gaps.push(
                Record::unknown_gap(
                    &reason,
                    Some(evidence.as_str()),
                    module,
                    self.computed(module)?,
                )
                .1,
            );
            return Ok(());
        };
        let identity = FactId::new(stable_id(
            "IMP",
            &[
                Part::Text(module),
                Part::Number(self.site.line),
                Part::Number(self.site.column),
                Part::Text(self.form.as_str()),
                Part::Text(self.symbol.as_deref().unwrap_or("")),
                Part::Text(self.binding.as_deref().unwrap_or("")),
            ],
        ));
        let target = self
            .target
            .target(namespace, identity.clone(), &specifier)?;
        let (target_module, target_package) = match &target {
            Target::Local { module, .. } => {
                let module = module.as_str();
                (module.to_owned(), package_of(module).to_owned())
            }
            Target::Builtin { name, .. } => (name.clone(), name.clone()),
            Target::External { package, .. } => {
                (package.as_str().to_owned(), package.as_str().to_owned())
            }
            Target::Unresolved { specifier, .. } => (specifier.clone(), specifier.clone()),
        };
        let mut subjects: Vec<String> = [module, &target_module]
            .into_iter()
            .filter(|subject| !subject.is_empty())
            .map(str::to_owned)
            .collect();
        subjects.sort();

        let reexport_chain = self
            .reexport_chain
            .map(|hops| {
                hops.into_iter()
                    .map(|hop| {
                        module_identity(namespace, &hop.file)
                            .map(|name| format!("{name}.{}", hop.symbol))
                            .map_err(|_| format!("invalid re-export target: {}", hop.file))
                    })
                    .collect::<Result<Vec<_>, String>>()
            })
            .transpose()?;
        let data = ImportData {
            source_module: ModuleName::new(module),
            source_package: PackageName::new(package_of(module)),
            target_module: ModuleName::new(target_module),
            target_package: PackageName::new(target_package),
            symbol: self.symbol,
            binding: self.binding,
            symbols_known: self.symbols_known,
            specifier: Some(specifier.clone()),
            type_only: Some(self.type_only),
            named_type_import: self.named_type_import,
            fixed_runtime_load: self.fixed_runtime_load,
            under_type_checking: self.type_only,
            reexport: self.form == Form::Reexport,
            module_level_import: self.module_level,
            reexport_chain,
            route_complete: self.route_complete,
            builtin_names: Some(self.builtin_names),
            ..ImportData::statement()
        };
        targets.push(target);
        plan.imports.push(Record {
            id: identity,
            evidence_class: EvidenceClass::Fact,
            area: Area::Source,
            title: format!("{module} imports {specifier}"),
            subjects,
            evidence_ids: vec![evidence],
            fact_ids: Vec::new(),
            data: fact(self.form, data),
        });
        Ok(())
    }
}
