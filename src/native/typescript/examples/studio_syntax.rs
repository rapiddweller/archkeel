// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the literal Studio HTTP operations and relation vocabulary for parity tests.

use serde::Serialize;
use std::error::Error;
use std::sync::Arc;
use tsrs_ast::{Kind, Node, SourceFile, SourceFileParseOptions};
use tsrs_compiler::new_compiler_host;
use tsrs_core::{P, tspath::Path};

#[derive(Default, Serialize)]
struct Values {
    names: Vec<&'static str>,
    unreadable: usize,
}

impl Values {
    fn take(&mut self, value: Option<&'static str>) {
        match value {
            Some(name) => self.names.push(name),
            None => self.unreadable += 1,
        }
    }
}

fn literal(node: P<Node>) -> Option<&'static str> {
    match node.kind() {
        Kind::StringLiteral => Some(node.as_string_literal().text()),
        Kind::NoSubstitutionTemplateLiteral => {
            Some(node.as_no_substitution_template_literal().text())
        }
        _ => None,
    }
}

fn identifier(node: P<Node>) -> Option<&'static str> {
    (node.kind() == Kind::Identifier).then(|| node.as_identifier().text())
}

fn walk(node: P<Node>, visit: &mut impl FnMut(P<Node>)) {
    visit(node);
    node.for_each_child(&mut |child| {
        walk(child, visit);
        false
    });
}

fn operations(source: P<SourceFile>) -> Values {
    let mut values = Values::default();
    walk(source.as_node(), &mut |node| {
        if node.kind() == Kind::CallExpression {
            let call = node.as_call_expression();
            if identifier(call.expression()) == Some("request") {
                values.take(call.arguments().nodes().first().copied().and_then(literal));
            }
        }
    });
    values
}

fn union(source: P<SourceFile>, name: &str) -> Values {
    let mut values = Values::default();
    let alias = source.statements().nodes().iter().find_map(|node| {
        if node.kind() == Kind::TypeAliasDeclaration {
            let alias = node.as_type_alias_declaration();
            if identifier(alias.name()) == Some(name) {
                return alias.type_();
            }
        }
        None
    });
    if let Some(alias) = alias {
        let single = [alias];
        let members = if alias.kind() == Kind::UnionType {
            alias.as_union_type_node().types().nodes()
        } else {
            &single
        };
        for member in members {
            values.take(if member.kind() == Kind::LiteralType {
                literal(member.as_literal_type_node().literal())
            } else {
                None
            });
        }
    } else {
        values.take(None);
    }
    values
}

fn record(source: P<SourceFile>, name: &str) -> Values {
    let mut values = Values::default();
    let mut object = None;
    walk(source.as_node(), &mut |node| {
        if node.kind() == Kind::VariableDeclaration {
            let declaration = node.as_variable_declaration();
            if identifier(declaration.name()) == Some(name)
                && let Some(initializer) = declaration.initializer()
                && initializer.kind() == Kind::ObjectLiteralExpression
            {
                object = Some(initializer.as_object_literal_expression());
            }
        }
    });
    if let Some(object) = object {
        for property in object.properties().nodes() {
            let key = match property.kind() {
                Kind::PropertyAssignment => Some(property.as_property_assignment().name()),
                Kind::ShorthandPropertyAssignment => {
                    Some(property.as_shorthand_property_assignment().name())
                }
                _ => None,
            };
            values.take(key.and_then(|key| identifier(key).or_else(|| literal(key))));
        }
    } else {
        values.take(None);
    }
    values
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or("missing command")?;
    let file = args.next().ok_or("missing file")?;
    let contents = std::fs::read_to_string(file)?;
    let path = "/work/source.ts";
    let fs = tsrs_vfs::vfstest::from_map([(path, contents)], true);
    let host = new_compiler_host(
        "/work",
        Arc::new(fs),
        &tsrs_vfs::bundled::lib_path(),
        None,
        None,
        None,
    );
    let source = host
        .get_source_file(SourceFileParseOptions {
            file_name: path.to_owned(),
            path: Path::new(path),
            ..Default::default()
        })
        .ok_or("source could not be read")?;
    if !source.diagnostics().is_empty() {
        return Err("source has syntax errors".into());
    }
    let values = match command.as_str() {
        "operations" => operations(source),
        "union" => union(source, &args.next().ok_or("missing type name")?),
        "record" => record(source, &args.next().ok_or("missing variable name")?),
        _ => return Err(format!("unknown command {command}").into()),
    };
    serde_json::to_writer(std::io::stdout().lock(), &values)?;
    Ok(())
}
