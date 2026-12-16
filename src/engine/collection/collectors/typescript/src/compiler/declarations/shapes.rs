// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Record written type shapes and the compiler's binding for a type reference.

use archkeel_facts::type_shape::{Family, Unproven};
use tsrs_ast::{Kind, Node, SymbolFlags, get_source_file_of_node};
use tsrs_core::P;
use tsrs_modulespecifiers::get_node_module_path_parts;

use super::model::{Binding, Shape};
use super::session::{FileDeclarations, unalias};
use crate::compiler::inputs::{Result, relative};
use crate::compiler::location::text;
use crate::compiler::project::in_project;

impl FileDeclarations<'_, '_> {
    pub(super) fn shape(&mut self, node: P<Node>, depth: usize) -> Result<Shape> {
        let written = text(node)?;
        let next = depth + 1;
        if depth > 24 {
            return Ok(Shape::unsupported(written));
        }
        if let Some(name) = primitive(node.kind()) {
            return Ok(Shape::Primitive {
                text: written,
                name,
            });
        }
        let shape = match node.kind() {
            Kind::AnyKeyword => Shape::Dynamic {
                text: written,
                name: "any",
            },
            Kind::UnknownKeyword => Shape::Dynamic {
                text: written,
                name: "unknown",
            },
            Kind::VoidKeyword | Kind::UndefinedKeyword | Kind::NeverKeyword => Shape::Nothing,
            Kind::LiteralType
                if node.as_literal_type_node().literal().kind() == Kind::NullKeyword =>
            {
                Shape::Nothing
            }
            Kind::LiteralType => Shape::Literal {
                text: written,
                plain: true,
            },
            Kind::ParenthesizedType => {
                return self.shape(node.as_parenthesized_type_node().type_, next);
            }
            Kind::UnionType => Shape::Union {
                text: written,
                arms: self.shapes(node.as_union_type_node().types().nodes(), next)?,
            },
            Kind::ArrayType => Shape::Collection {
                text: written,
                family: Family::Sequence,
                name: "Array",
                args: vec![self.shape(node.as_array_type_node().element_type(), next)?],
                open_end: false,
            },
            Kind::TypeReference => {
                let head = node.as_type_reference_node().type_name();
                let binding = self.binding(head)?;
                if node.type_arguments().is_empty() {
                    Shape::Named {
                        text: written,
                        binding,
                    }
                } else {
                    let head = Shape::Named {
                        text: text(head)?,
                        binding,
                    };
                    Shape::Applied {
                        text: written,
                        head: Box::new(head),
                        args: self.shapes(node.type_arguments(), next)?,
                    }
                }
            }
            _ => Shape::unsupported(written),
        };
        Ok(shape)
    }

    fn shapes(&mut self, nodes: &[P<Node>], depth: usize) -> Result<Vec<Shape>> {
        nodes.iter().map(|&node| self.shape(node, depth)).collect()
    }

    fn binding(&mut self, node: P<Node>) -> Result<Binding> {
        let unproven = |cause| Ok(Binding::Unproven { cause });
        let Some(symbol) = self.checker.get_symbol_at_location_exported(node) else {
            return unproven(Unproven::Unbound);
        };
        let symbol = unalias(self.checker, symbol);
        let Some(&definition) = symbol.declarations().first() else {
            return unproven(Unproven::MissingCompilerEvidence);
        };
        if symbol.flags().contains(SymbolFlags::TypeParameter) {
            return unproven(Unproven::GenericParameter);
        }
        let Some(source) = get_source_file_of_node(definition) else {
            return unproven(Unproven::MissingDefinition);
        };
        let file = source.file_name();
        let name = symbol.name();
        if in_project(file) {
            Ok(Binding::Defined {
                target: format!("{}#{name}", relative(file)),
                definition: self.citation(definition)?,
            })
        } else if self
            .project
            .program
            .is_source_file_default_library(source.path())
        {
            Ok(Binding::Builtin { target: name })
        } else if let Some(package) = package_name(file) {
            Ok(Binding::Imported {
                target: format!("{package}#{name}"),
            })
        } else {
            unproven(Unproven::MissingDefinition)
        }
    }
}

fn primitive(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::StringKeyword => Some("string"),
        Kind::NumberKeyword => Some("number"),
        Kind::BooleanKeyword => Some("boolean"),
        Kind::BigIntKeyword => Some("bigint"),
        Kind::SymbolKeyword => Some("symbol"),
        Kind::ObjectKeyword => Some("object"),
        _ => None,
    }
}

fn package_name(file: &str) -> Option<&str> {
    let parts = get_node_module_path_parts(file)?;
    file.get(..parts.package_root_index?)?
        .rsplit_once("/node_modules/")
        .map(|(_, name)| name)
}
