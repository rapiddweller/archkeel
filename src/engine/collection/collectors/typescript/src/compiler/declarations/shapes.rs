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
            Kind::UndefinedKeyword => Shape::Nothing,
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
            // `readonly` changes no element type: the operand decides.
            Kind::TypeOperator
                if node.as_type_operator_node().operator() == Kind::ReadonlyKeyword =>
            {
                return self.shape(node.as_type_operator_node().type_, next);
            }
            Kind::TupleType => Shape::Collection {
                text: written,
                family: Family::Tuple,
                name: "Tuple",
                args: self.shapes(node.as_tuple_type_node().elements().nodes(), next)?,
                open_end: false,
            },
            Kind::TypeReference => return self.reference(node, written, next),
            _ => Shape::unsupported(written),
        };
        Ok(shape)
    }

    fn reference(&mut self, node: P<Node>, written: String, depth: usize) -> Result<Shape> {
        let head = node.as_type_reference_node().type_name();
        let binding = self.binding(head)?;
        if node.type_arguments().is_empty() {
            return Ok(Shape::Named {
                text: written,
                binding,
            });
        }
        let args = self.shapes(node.type_arguments(), depth)?;
        if let Some((family, name)) = collection(&binding, args.len()) {
            return Ok(Shape::Collection {
                text: written,
                family,
                name,
                args,
                open_end: false,
            });
        }
        let head = Shape::Named {
            text: text(head)?,
            binding,
        };
        Ok(Shape::Applied {
            text: written,
            head: Box::new(head),
            args,
        })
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

/// A generic of the standard library that holds elements: the compiler proves that the name is the
/// library type, so a user type with the same name is no collection.
fn collection(binding: &Binding, arguments: usize) -> Option<(Family, &'static str)> {
    let Binding::Builtin { target } = binding else {
        return None;
    };
    match (*target, arguments) {
        ("Array", 1) => Some((Family::Sequence, "Array")),
        ("ReadonlyArray", 1) => Some((Family::Sequence, "ReadonlyArray")),
        ("Set" | "ReadonlySet", 1) => Some((Family::Sequence, target)),
        ("Record", 2) => Some((Family::Mapping, "Record")),
        ("Map", 2) => Some((Family::Mapping, "Map")),
        ("ReadonlyMap", 2) => Some((Family::Mapping, "ReadonlyMap")),
        _ => None,
    }
}

fn primitive(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::StringKeyword => Some("string"),
        Kind::NumberKeyword => Some("number"),
        Kind::BooleanKeyword => Some("boolean"),
        Kind::BigIntKeyword => Some("bigint"),
        Kind::SymbolKeyword => Some("symbol"),
        // `void` is no value: a union with it is not an optional value.
        Kind::VoidKeyword => Some("void"),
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
