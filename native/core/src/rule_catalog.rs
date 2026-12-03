// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Static catalog of the rule grammar and the live profiles (AD-1830).

use std::collections::BTreeMap;
use std::io::{self, Write};

use crate::capability::{Capability, ContractLimit, RuleSupport};
use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_contract::{
    declaration_forms, rule_field_versions, rule_forms, ContractVersion, DeclarationForm,
    FieldVersion, RuleForm, RuleKind,
};
use archkeel_eval::{rule_window_kinds, WindowKind};
use archkeel_facts::language::Language;
use archkeel_model::WindowDiagnosis;
use serde::Serialize;

#[derive(Serialize)]
struct RuleEntry {
    #[serde(flatten)]
    form: RuleForm,
    status: BTreeMap<&'static str, RuleSupport>,
    decides_doors: bool,
    window_kinds: Vec<WindowKind>,
}

#[derive(Serialize)]
struct BuiltIn {
    id: String,
    kind: &'static str,
    need: &'static str,
    status: BTreeMap<&'static str, RuleSupport>,
    decides_doors: bool,
    window_kinds: [WindowKind; 1],
}

#[derive(Serialize)]
struct Catalog {
    version: u8,
    languages: Vec<&'static str>,
    statuses: [RuleSupport; 4],
    contract_limits: BTreeMap<&'static str, &'static [ContractLimit]>,
    contract_versions: &'static [ContractVersion],
    rule_field_versions: Vec<FieldVersion>,
    rules: Vec<RuleEntry>,
    built_in: [BuiltIn; 2],
    declarations: Vec<DeclarationForm>,
    window_diagnoses: &'static [WindowDiagnosis],
}

fn profiles<T>(support: impl Fn(Language) -> T) -> BTreeMap<&'static str, T> {
    Language::ALL
        .iter()
        .copied()
        .map(|profile| (profile.as_str(), support(profile)))
        .collect()
}

impl Catalog {
    fn new() -> Self {
        let builtin = FixedRuntimeLoadRule::Standalone;
        Self {
            version: 2,
            languages: Language::ALL
                .iter()
                .map(|profile| profile.as_str())
                .collect(),
            statuses: RuleSupport::ALL,
            contract_limits: profiles(Capability::contract_limits),
            contract_versions: ContractVersion::ALL,
            rule_field_versions: rule_field_versions().collect(),
            rules: rule_forms()
                .map(|form| RuleEntry {
                    status: profiles(|profile| Capability::rule_support(profile, form.kind)),
                    decides_doors: true,
                    window_kinds: rule_window_kinds(form.kind),
                    form,
                })
                .collect(),
            built_in: [
                BuiltIn {
                    id: builtin.id(),
                    kind: FixedRuntimeLoadRule::KIND,
                    need: "Reject a runtime loader with a proved fixed target.",
                    status: profiles(|_| RuleSupport::Decided),
                    decides_doors: true,
                    window_kinds: [WindowKind::RuntimeLoad],
                },
                BuiltIn {
                    id: builtin.windows_id(),
                    kind: FixedRuntimeLoadRule::WINDOWS_KIND,
                    need: "Require a complete inventory with no unapproved runtime window.",
                    status: profiles(|_| RuleSupport::Decided),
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
                .filter_map(|name| match rule.status.get(name)? {
                    RuleSupport::Decided => Some(name.to_owned()),
                    RuleSupport::Refused => None,
                    RuleSupport::WithoutTargetSymbol => {
                        Some(format!("{name} without target_symbol"))
                    }
                    RuleSupport::CompilerFactsRequired => {
                        Some(format!("{name} with compiler facts configured"))
                    }
                })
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
        write!(out, "Contract limits: ")?;
        serde_json::to_writer(&mut out, &self.contract_limits)?;
        writeln!(out, "\nBuilt-in rules:")?;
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
    use crate::contract::ContractInput;
    use serde_json::{json, Value};

    #[test]
    fn a_kind_word_outside_the_grammar_has_no_retirement_or_catalog_entry() {
        let word = "allowed_dependencies";
        let raw = serde_json::json!({
            "schema_version": "3.26.0", "components": [],
            "rules": [{"kind": word}]
        });
        let error = archkeel_contract::parse(raw.to_string().as_bytes()).unwrap_err();
        assert!(!error.is_retired(), "{error}");
        assert_eq!(error.to_string(), "rules[0].kind is unsupported");
        let mut output = Vec::new();
        write(false, &mut output).unwrap();
        let catalog: serde_json::Value = serde_json::from_slice(&output).unwrap();
        let rules = catalog["rules"].as_array().unwrap();
        assert_eq!(rules.len(), rule_forms().count());
        assert!(rules.iter().all(|rule| rule["kind"] != word));
    }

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
        assert!(rule(RuleKind::ForbiddenDependency).status["python"] == RuleSupport::Decided);
        for language in ["typescript", "dart"] {
            assert!(rule(RuleKind::ForbiddenConstruct).status[language] == RuleSupport::Refused);
        }
        assert!(rule(RuleKind::ForbiddenConstruct).status["python"] == RuleSupport::Decided);
        for language in ["python", "rust"] {
            assert!(rule(RuleKind::UnusedPublic).status[language] == RuleSupport::Decided);
        }
        assert!(rule(RuleKind::ForbiddenConstruct).status["rust"] == RuleSupport::Refused);
        assert!(catalog.rules.iter().all(|entry| entry
            .status
            .values()
            .any(|status| *status != RuleSupport::Refused)));
    }

    #[test]
    fn catalog_conditions_match_contract_admission() {
        let mut output = Vec::new();
        write(false, &mut output).unwrap();
        let catalog: Value = serde_json::from_slice(&output).unwrap();
        let statuses = &catalog["rules"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["kind"] == "forbidden_dependency")
            .unwrap()["status"];
        let mut contract = json!({
            "schema_version": "3.26.0", "components": [],
            "rules": [{
                "id": "BOUNDARY", "kind": "forbidden_dependency", "source": "shop.a",
                "target": "shop.b", "include_type_checking": true,
                "rationale": "Keep the boundary.", "provenance": ["README.md"],
                "decided_by": "architect"
            }]
        });
        let load = |body: &Value| {
            crate::contract::load(&ContractInput::root(body.to_string().into_bytes())).unwrap()
        };
        let import = load(&contract);
        contract["rules"][0]["target_symbol"] = json!("item");
        let symbol = load(&contract);

        for language in [Language::TypeScript, Language::Dart] {
            assert_eq!(statuses[language.as_str()], "without_target_symbol");
            assert_eq!(
                catalog["contract_limits"][language.as_str()],
                json!(["symbol_ports_refused", "symbol_uml_refused"])
            );
            let refused = Capability::requirements(language, &[&symbol.root]).unwrap_err();
            assert!(refused.contains("BOUNDARY"), "{refused}");
            assert!(Capability::requirements(language, &[&import.root])
                .unwrap()
                .is_empty());
        }
        assert_eq!(statuses["rust"], "compiler_facts_required");
        assert_eq!(
            catalog["contract_limits"]["rust"],
            json!(["symbol_uml_refused", "uml_imports_require_compiler_facts"])
        );
        let required = Capability::requirements(Language::Rust, &[&import.root]).unwrap();
        assert!(
            required.iter().any(|label| label.contains("BOUNDARY")),
            "{required:?}"
        );

        let mut text = Vec::new();
        write(true, &mut text).unwrap();
        let text = String::from_utf8(text).unwrap();
        let row = text
            .lines()
            .find(|line| line.contains("forbidden_dependency"))
            .unwrap();
        for condition in [
            "typescript without target_symbol",
            "dart without target_symbol",
            "rust with compiler facts configured",
        ] {
            assert!(row.contains(condition), "{row}");
        }
    }

    #[test]
    fn compiler_requirements_keep_contract_order() {
        let contract = |id| {
            let body = json!({
                "schema_version": "3.26.0", "components": [],
                "rules": [{
                    "id": id, "kind": "forbidden_dependency", "source": "shop.a",
                    "target": "shop.b", "include_type_checking": true,
                    "rationale": "Keep the boundary.", "provenance": ["README.md"],
                    "decided_by": "architect"
                }]
            });
            crate::contract::load(&ContractInput::root(body.to_string().into_bytes())).unwrap()
        };
        let root = contract("ROOT");
        let inside = contract("INSIDE");
        let requirements =
            Capability::requirements(Language::Rust, &[&root.root, &inside.root]).unwrap();
        assert_eq!(requirements.len(), 2);
        assert!(requirements[0].contains("ROOT"));
        assert!(requirements[1].contains("INSIDE"));
    }
}
