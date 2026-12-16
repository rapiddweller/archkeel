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
    use crate::engine::tests::nodes_of;
    use archkeel_facts::language::Language;
    use serde_json::{json, Value};

    #[test]
    fn a_kind_word_outside_the_grammar_has_no_retirement_or_catalog_entry() {
        let word = "allowed_dependencies";
        let mut root = archkeel_contract::testing::node("shop");
        root["rules"] = serde_json::json!([{"kind": word}]);
        let error = archkeel_contract::testing::tree(&[("", root)]).unwrap_err();
        assert!(!error.is_retired(), "{error}");
        assert!(
            error.to_string().contains("rules[0].kind is unsupported"),
            "{error}"
        );
        let mut output = Vec::new();
        write(false, &mut output).unwrap();
        let catalog: serde_json::Value = serde_json::from_slice(&output).unwrap();
        let rules = catalog["rules"].as_array().unwrap();
        assert_eq!(rules.len(), rule_forms().count());
        assert!(rules.iter().all(|rule| rule["kind"] != word));
    }

    #[test]
    fn catalog_covers_every_language_for_each_rule_and_limit() {
        let catalog = Catalog::new();
        for profile in Language::ALL {
            let name = profile.as_str();
            assert!(catalog.languages.contains(&name));
            assert!(catalog.contract_limits.contains_key(name));
            for entry in &catalog.rules {
                assert!(
                    entry.status.get(name)
                        == Some(&Capability::rule_support(profile, entry.form.kind))
                );
            }
            for entry in &catalog.built_in {
                assert!(entry.status.get(name) == Some(&RuleSupport::Decided));
            }
        }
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
        assert!(
            rule(RuleKind::ForbiddenDependency).status["typescript"]
                == RuleSupport::WithoutTargetSymbol
        );
        assert!(
            rule(RuleKind::ForbiddenDependency).status["dart"] == RuleSupport::WithoutTargetSymbol
        );
        for language in ["typescript", "dart"] {
            assert!(rule(RuleKind::ForbiddenConstruct).status[language] == RuleSupport::Refused);
        }
        assert!(rule(RuleKind::ForbiddenConstruct).status["python"] == RuleSupport::Decided);
        assert!(rule(RuleKind::UnusedPublic).status["python"] == RuleSupport::Decided);
        assert!(rule(RuleKind::UnusedPublic).status["typescript"] == RuleSupport::Decided);
        assert!(rule(RuleKind::UnusedPublic).status["dart"] == RuleSupport::Refused);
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
        let mut contract = json!([{
            "id": "BOUNDARY", "kind": "forbidden_dependency", "source": "shop.a",
            "target": "shop.b", "include_type_checking": true,
            "rationale": "Keep the boundary.", "provenance": ["README.md"],
            "decided_by": "architect"
        }]);
        let load = |rules: &Value| {
            let mut root = archkeel_contract::testing::node("shop");
            root["rules"] = rules.clone();
            crate::contract::load(nodes_of(&[("", root)])).unwrap()
        };
        let import = load(&contract);
        contract[0]["target_symbol"] = json!("item");
        let symbol = load(&contract);

        assert_eq!(statuses["typescript"], "without_target_symbol");
        assert_eq!(catalog["contract_limits"]["typescript"], json!([]));
        let ts_refused =
            Capability::requirements(Language::TypeScript, &[&symbol.root], "").unwrap_err();
        assert!(ts_refused.contains("BOUNDARY"), "{ts_refused}");
        assert!(
            Capability::requirements(Language::TypeScript, &[&import.root], "")
                .unwrap()
                .is_empty()
        );

        assert_eq!(statuses["dart"], "without_target_symbol");
        assert_eq!(
            catalog["contract_limits"]["dart"],
            json!(["symbol_ports_refused", "symbol_uml_refused"])
        );
        let refused = Capability::requirements(Language::Dart, &[&symbol.root], "").unwrap_err();
        assert!(refused.contains("BOUNDARY"), "{refused}");
        assert!(
            Capability::requirements(Language::Dart, &[&import.root], "")
                .unwrap()
                .is_empty()
        );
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
            let mut root = archkeel_contract::testing::node("shop");
            root["rules"] = json!([{
                "id": id, "kind": "forbidden_dependency", "source": "shop.a",
                "target": "shop.b", "include_type_checking": true,
                "rationale": "Keep the boundary.", "provenance": ["README.md"],
                "decided_by": "architect"
            }]);
            crate::contract::load(nodes_of(&[("", root)])).unwrap()
        };
        let root = contract("ROOT");
        let second = contract("SECOND");
        let requirements =
            Capability::requirements(Language::Rust, &[&root.root, &second.root], "").unwrap();
        assert_eq!(requirements.len(), 2);
        assert!(requirements[0].contains("ROOT"));
        assert!(requirements[1].contains("SECOND"));
    }
}
