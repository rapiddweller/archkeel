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
                    RuleSupport::DirectModuleImportsOnly => {
                        Some(format!("{name} direct module imports only"))
                    }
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
#[path = "../tests/unit/rule_catalog_tests.rs"]
mod tests;
