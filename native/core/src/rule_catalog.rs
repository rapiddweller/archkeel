// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Static catalog of the rule grammar and the live profiles (AD-1830).

use std::collections::BTreeMap;
use std::io::{self, Write};

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_contract::{
    declaration_forms, rule_field_versions, rule_forms, ContractVersion, DeclarationForm,
    FieldVersion, RuleForm, RuleKind,
};
use archkeel_facts::envelope::Profile;
use archkeel_model::{rule_window_kinds, WindowDiagnosis, WindowKind};
use serde::Serialize;

use crate::capability::Capability;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Decided,
    Refused,
}

impl Status {
    const ALL: [Self; 2] = [Self::Decided, Self::Refused];
}

type Profiles = BTreeMap<&'static str, Status>;

#[derive(Serialize)]
struct RuleEntry {
    #[serde(flatten)]
    form: RuleForm,
    status: Profiles,
    decides_doors: bool,
    window_kinds: Vec<WindowKind>,
}

#[derive(Serialize)]
struct BuiltIn {
    id: String,
    kind: &'static str,
    need: &'static str,
    status: Profiles,
    decides_doors: bool,
    window_kinds: [WindowKind; 1],
}

#[derive(Serialize)]
struct Catalog {
    version: u8,
    languages: Vec<&'static str>,
    statuses: [Status; 2],
    contract_versions: &'static [ContractVersion],
    rule_field_versions: Vec<FieldVersion>,
    rules: Vec<RuleEntry>,
    built_in: [BuiltIn; 2],
    declarations: Vec<DeclarationForm>,
    window_diagnoses: &'static [WindowDiagnosis],
}

fn profiles(support: impl Fn(Profile) -> Status) -> Profiles {
    Profile::ALL
        .iter()
        .copied()
        .map(|profile| (profile.language_name(), support(profile)))
        .collect()
}

impl Catalog {
    fn new() -> Self {
        let builtin = FixedRuntimeLoadRule::Standalone;
        Self {
            version: 1,
            languages: Profile::ALL
                .iter()
                .map(|profile| profile.language_name())
                .collect(),
            statuses: Status::ALL,
            contract_versions: ContractVersion::ALL,
            rule_field_versions: rule_field_versions().collect(),
            rules: rule_forms()
                .map(|form| RuleEntry {
                    status: profiles(|profile| {
                        if Capability::supports_kind(profile, form.kind) {
                            Status::Decided
                        } else {
                            Status::Refused
                        }
                    }),
                    decides_doors: !Capability::globally_refused(form.kind),
                    window_kinds: rule_window_kinds(form.kind),
                    form,
                })
                .collect(),
            built_in: [
                BuiltIn {
                    id: builtin.id(),
                    kind: FixedRuntimeLoadRule::KIND,
                    need: "Reject a runtime loader with a proved fixed target.",
                    status: profiles(|_| Status::Decided),
                    decides_doors: true,
                    window_kinds: [WindowKind::RuntimeLoad],
                },
                BuiltIn {
                    id: builtin.windows_id(),
                    kind: FixedRuntimeLoadRule::WINDOWS_KIND,
                    need: "Require a complete inventory with no unapproved runtime window.",
                    status: profiles(|_| Status::Decided),
                    decides_doors: false,
                    window_kinds: [WindowKind::All],
                },
            ],
            declarations: declaration_forms(),
            window_diagnoses: WindowDiagnosis::ALL,
        }
    }

    fn text(&self, mut out: impl Write) -> io::Result<()> {
        writeln!(
            out,
            "Contract rules (use --json for fields, window kinds and declarations):"
        )?;
        for rule in &self.rules {
            let languages = self
                .languages
                .iter()
                .copied()
                .filter(|name| rule.status.get(name) == Some(&Status::Decided))
                .collect::<Vec<_>>();
            let availability = if languages.is_empty() {
                "refused".to_owned()
            } else {
                languages.join(", ")
            };
            writeln!(
                out,
                "  {} ({availability}): {}",
                kind_word(rule.form.kind)?,
                rule.form.need
            )?;
        }
        writeln!(out, "Built-in rules:")?;
        for rule in &self.built_in {
            writeln!(out, "  {}: {}", rule.id, rule.need)?;
        }
        write!(out, "Window diagnoses: ")?;
        serde_json::to_writer(&mut out, self.window_diagnoses)?;
        writeln!(out)?;
        Ok(())
    }
}

fn kind_word(kind: RuleKind) -> io::Result<String> {
    match serde_json::to_value(kind)? {
        serde_json::Value::String(word) => Ok(word),
        _ => Err(io::Error::other("the rule kind is not a word")),
    }
}

pub(crate) fn write(text: bool, mut out: impl Write) -> io::Result<()> {
    let catalog = Catalog::new();
    if text {
        catalog.text(out)
    } else {
        serde_json::to_writer_pretty(&mut out, &catalog)?;
        writeln!(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_reports_the_committed_import_and_symbol_boundaries() {
        let catalog = Catalog::new();
        let rule = |kind| {
            catalog
                .rules
                .iter()
                .find(|entry| entry.form.kind == kind)
                .expect("the rule form exists")
        };
        for language in ["python", "rust", "typescript", "dart"] {
            assert!(rule(RuleKind::ForbiddenDependency).status[language] == Status::Decided);
        }
        for language in ["typescript", "dart"] {
            assert!(rule(RuleKind::ForbiddenConstruct).status[language] == Status::Refused);
        }
        assert!(rule(RuleKind::ForbiddenConstruct).status["python"] == Status::Decided);
        for language in ["python", "rust"] {
            assert!(rule(RuleKind::UnusedPublic).status[language] == Status::Decided);
        }
        for kind in [
            RuleKind::BoundaryTypes,
            RuleKind::CallOwner,
            RuleKind::ForbiddenCallArgument,
            RuleKind::SymbolPlacement,
            RuleKind::ProtocolDeclarations,
        ] {
            assert!(rule(kind).status["python"] == Status::Refused);
            assert!(rule(kind).status["rust"] == Status::Refused);
        }
        assert!(rule(RuleKind::ForbiddenConstruct).status["rust"] == Status::Refused);
        for kind in [
            RuleKind::SourceOwnership,
            RuleKind::BoundedNumericOperand,
            RuleKind::CatalogArgument,
            RuleKind::CatalogUse,
            RuleKind::ForbiddenEffectUnderCondition,
        ] {
            for language in ["python", "rust", "typescript", "dart"] {
                assert!(rule(kind).status[language] == Status::Refused);
            }
        }
    }
}
