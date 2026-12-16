// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Identify test callbacks with compiler evidence for the test runner.

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;
use tsrs_ast::{
    Kind, Node, Symbol, get_source_file_of_node, is_string_literal_like,
    is_type_only_import_or_export_declaration,
};
use tsrs_core::P;

use super::session::{FileDeclarations, inline_function, unalias};
use crate::compiler::inputs::Result;
use crate::compiler::location::{Gap, place};
use crate::compiler::project::in_project;

#[derive(Default)]
pub(super) struct Runners(HashMap<String, Option<Manifest>>);

#[derive(Deserialize)]
struct Manifest {
    dependencies: Option<Dependencies>,
    #[serde(rename = "devDependencies")]
    dev_dependencies: Option<Dependencies>,
}

#[derive(Deserialize)]
struct Dependencies {
    vitest: Option<DeclaredVersion>,
    #[serde(rename = "@jest/globals")]
    jest: Option<DeclaredVersion>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum DeclaredVersion {
    Range(String),
    Other(serde::de::IgnoredAny),
}

impl Runners {
    pub(super) fn label(
        &mut self,
        file: &mut FileDeclarations<'_, '_>,
        node: P<Node>,
        gaps: &mut Vec<Gap>,
    ) -> Result<Option<&'static str>> {
        if inline_function(Some(node)).is_none() {
            return Ok(None);
        }
        let Some(call) = node.parent().filter(|p| p.kind() == Kind::CallExpression) else {
            return Ok(None);
        };
        let [title, callback] = call.arguments() else {
            return Ok(None);
        };
        if *callback != node
            || !is_string_literal_like(*title)
            || call.question_dot_token().is_some()
        {
            return Ok(None);
        }
        let Some(callee) = call.expression().filter(|n| n.kind() == Kind::Identifier) else {
            return Ok(None);
        };
        let symbol = file.checker.get_symbol_at_location_exported(callee);
        let decls = symbol.map_or(&[] as &[P<Node>], |s| s.declarations());
        let name = callee.text();
        let label = (!title.text().is_empty()).then(|| title.text());
        if matches!(name, "test" | "it") {
            if matches!(decls, [decl] if decl.kind() == Kind::VariableDeclaration && get_source_file_of_node(*decl).is_some_and(|s| s.is_declaration_file() && installed(s.file_name(), "vitest")))
            {
                return Ok(label);
            }
            if decls.is_empty()
                && file
                    .project
                    .program
                    .options()
                    .types
                    .as_ref()
                    .is_some_and(|types| types.iter().any(|t| t == "vitest/globals"))
            {
                gaps.push(Gap::resolution(
                    format!("Unresolved Vitest global: {name}"),
                    Some(place(callee)?),
                ));
                return Ok(None);
            }
        }
        Ok(symbol.filter(|&s| self.imported(file, s)).and(label))
    }

    fn imported(&mut self, file: &mut FileDeclarations<'_, '_>, symbol: P<Symbol>) -> bool {
        let [spec] = symbol.declarations() else {
            return false;
        };
        let Some(module) = import_reference(*spec) else {
            return false;
        };
        let runner = module.text();
        if let Some(resolved) = file
            .project
            .program
            .get_resolved_module_from_module_specifier(file.source, module)
            .filter(|r| r.is_resolved())
        {
            return installed(resolved.resolved_file_name, runner);
        }
        if runner == "node:test" {
            return true;
        }
        let declarations = unalias(file.checker, symbol).declarations();
        if !declarations.is_empty() {
            return declarations.iter().any(|&d| {
                get_source_file_of_node(d).is_some_and(|s| installed(s.file_name(), runner))
            });
        }
        self.declared(file, runner)
    }

    fn declared(&mut self, file: &FileDeclarations<'_, '_>, runner: &str) -> bool {
        let source = file.source.file_name();
        let Some((directory, _)) = source.rsplit_once('/') else {
            return false;
        };
        self.0.entry(directory.to_owned()).or_insert_with(|| {
            let fs = file.project.program.host().fs();
            let path = Path::new(directory).ancestors()
                .filter_map(Path::to_str)
                .take_while(|dir| *dir == file.project.root || in_project(dir))
                .map(|dir| format!("{dir}/package.json"))
                .find(|path| fs.file_exists(path))?;
            serde_json::from_str(&fs.read_file(&path)?).ok()
        }).as_ref().is_some_and(|manifest| {
            [&manifest.dev_dependencies, &manifest.dependencies].iter().filter_map(|deps| deps.as_ref()).any(|deps| {
                let version = match runner {
                    "vitest" => deps.vitest.as_ref(),
                    "@jest/globals" => deps.jest.as_ref(),
                    _ => None,
                };
                matches!(version, Some(DeclaredVersion::Range(range)) if range.strip_prefix(['~', '^']).unwrap_or(range).as_bytes().first().is_some_and(u8::is_ascii_digit))
            })
        })
    }
}

fn import_reference(spec: P<Node>) -> Option<P<Node>> {
    let clause = match spec.kind() {
        Kind::ImportSpecifier => {
            let imported = spec.property_name().or_else(|| spec.name())?;
            if !matches!(imported.kind(), Kind::Identifier | Kind::StringLiteral)
                || !matches!(imported.text(), "test" | "it")
            {
                return None;
            }
            spec.parent()?.parent()?
        }
        Kind::ImportClause => spec,
        _ => return None,
    };
    if is_type_only_import_or_export_declaration(spec) || clause.is_type_only() {
        return None;
    }
    let module = clause
        .parent()?
        .module_specifier()
        .filter(|n| n.kind() == Kind::StringLiteral)?;
    let runner = module.text();
    (runner == "node:test"
        || (spec.kind() == Kind::ImportSpecifier && matches!(runner, "@jest/globals" | "vitest")))
    .then_some(module)
}

fn installed(file: &str, runner: &str) -> bool {
    file.contains(&format!("/node_modules/{runner}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiler_metadata_rejects_an_unrelated_invalid_dependency() {
        let json = r#"{"devDependencies":{"vitest":"^2.0.0","other":7}}"#;
        let manifest: Manifest = serde_json::from_str(json).unwrap();
        assert!(matches!(
            manifest.dev_dependencies.unwrap().vitest,
            Some(DeclaredVersion::Range(range)) if range == "^2.0.0"
        ));
        let metadata = tsrs_module::packagejson::parse(json).unwrap();
        assert!(metadata.dev_dependencies.get_value().is_none());
    }
}
