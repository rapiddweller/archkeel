// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Static catalog of the rule grammar and the live profiles (AD-1830).

use std::io::{self, Write};

use crate::capability::{Catalog, RuleSupport};
#[cfg(test)]
use archkeel_contract::rule_forms;
use archkeel_contract::RuleKind;

impl Catalog {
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
    use crate::capability::Capability;
    use crate::contract::ContractInput;
    use archkeel_facts::language::Language;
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
        assert!(rule(RuleKind::UnusedPublic).status["python"] == RuleSupport::Decided);
        assert!(rule(RuleKind::UnusedPublic).status["rust"] == RuleSupport::CompilerFactsRequired);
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
            let refused = Capability::requirements(language, &[&symbol.root], "").unwrap_err();
            assert!(refused.contains("BOUNDARY"), "{refused}");
            assert!(Capability::requirements(language, &[&import.root], "")
                .unwrap()
                .is_empty());
        }
        assert_eq!(statuses["rust"], "compiler_facts_required");
        assert_eq!(
            catalog["contract_limits"]["rust"],
            json!(["symbol_uml_refused", "uml_imports_require_compiler_facts"])
        );
        let required = Capability::requirements(Language::Rust, &[&import.root], "").unwrap();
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
            Capability::requirements(Language::Rust, &[&root.root, &inside.root], "").unwrap();
        assert_eq!(requirements.len(), 2);
        assert!(requirements[0].contains("ROOT"));
        assert!(requirements[1].contains("INSIDE"));
    }
}
