// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Record written type shapes and the compiler's binding for a type reference.

use archkeel_facts::type_shape::{Binding, Family, TypeShape, Unproven};
use tsrs_ast::{Kind, Node, SymbolFlags, get_source_file_of_node};
use tsrs_core::P;
use tsrs_modulespecifiers::get_node_module_path_parts;

use super::model::Shape;
use super::session::{FileDeclarations, unalias};
use crate::compiler::inputs::Result;
use crate::compiler::location::text;
use crate::compiler::project::in_project;

impl FileDeclarations<'_, '_> {
    pub(super) fn shape(&mut self, node: P<Node>, depth: usize) -> Result<Shape> {
        let written = text(node)?;
        let next = depth + 1;
        if depth > 24 {
            return Ok(unsupported(written));
        }
        if let Some(name) = primitive(node.kind()) {
            return Ok(Shape::Known(TypeShape::Primitive {
                text: written,
                name: name.into(),
            }));
        }
        let shape = match node.kind() {
            Kind::AnyKeyword | Kind::UnknownKeyword => Shape::Known(TypeShape::Dynamic {
                name: written.clone(),
                text: written,
            }),
            Kind::UndefinedKeyword => Shape::Known(TypeShape::Nothing {}),
            Kind::LiteralType
                if node.as_literal_type_node().literal().kind() == Kind::NullKeyword =>
            {
                Shape::Known(TypeShape::Nothing {})
            }
            Kind::LiteralType => Shape::Known(TypeShape::Literal {
                text: written,
                plain: true,
            }),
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
                name: "list",
                args: vec![self.shape(node.as_array_type_node().element_type(), next)?],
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
                name: "tuple",
                args: self.shapes(node.as_tuple_type_node().elements().nodes(), next)?,
            },
            Kind::TypeReference => return self.reference(node, written, next),
            _ => unsupported(written),
        };
        Ok(shape)
    }

    fn reference(&mut self, node: P<Node>, written: String, depth: usize) -> Result<Shape> {
        let node_name = node.as_type_reference_node().type_name();
        if node.type_arguments().is_empty() {
            return self.named(node_name, written, 0);
        }
        let args = self.shapes(node.type_arguments(), depth)?;
        let head = self.named(node_name, text(node_name)?, args.len())?;
        if let Some((family, name)) = collection(&head, args.len()) {
            return Ok(Shape::Collection {
                text: written,
                family,
                name,
                args,
            });
        }
        Ok(Shape::Applied {
            text: written,
            head: Box::new(head),
            args,
        })
    }

    fn shapes(&mut self, nodes: &[P<Node>], depth: usize) -> Result<Vec<Shape>> {
        nodes.iter().map(|&node| self.shape(node, depth)).collect()
    }

    fn named(&mut self, node: P<Node>, text: String, arity: usize) -> Result<Shape> {
        let named = |binding| {
            Ok(Shape::Known(TypeShape::Named {
                text: text.clone(),
                binding,
            }))
        };
        let unproven = |cause| named(Binding::Unproven { cause });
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
            Ok(Shape::Defined {
                text,
                name: name.into(),
                definition: self.citation(definition)?,
            })
        } else if self
            .project
            .program
            .is_source_file_default_library(source.path())
        {
            match (name, arity) {
                ("Uint8Array", 0) => Ok(Shape::Known(TypeShape::Primitive {
                    text,
                    name: "bytes".into(),
                })),
                ("Promise", 1) => named(Binding::Builtin {
                    target: "future".into(),
                }),
                _ => named(Binding::Builtin {
                    target: name.into(),
                }),
            }
        } else if let Some(package) = package_name(file) {
            named(Binding::Imported {
                target: format!("{package}#{name}"),
            })
        } else {
            unproven(Unproven::MissingDefinition)
        }
    }
}

/// A generic of the standard library that holds elements: the compiler proves that the name is the
/// library type, so a user type with the same name is no collection.
fn collection(head: &Shape, arguments: usize) -> Option<(Family, &'static str)> {
    let Shape::Known(TypeShape::Named {
        binding: Binding::Builtin { target },
        ..
    }) = head
    else {
        return None;
    };
    match (target.as_str(), arguments) {
        ("Array" | "ReadonlyArray", 1) => Some((Family::Sequence, "list")),
        ("Set" | "ReadonlySet", 1) => Some((Family::Sequence, "set")),
        ("Record" | "Map" | "ReadonlyMap", 2) => Some((Family::Mapping, "map")),
        _ => None,
    }
}

fn primitive(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::StringKeyword => Some("text"),
        Kind::NumberKeyword => Some("numeric"),
        Kind::BooleanKeyword => Some("bool"),
        Kind::BigIntKeyword => Some("bigint"),
        Kind::SymbolKeyword => Some("symbol"),
        // `void` is no value: a union with it is not an optional value.
        Kind::VoidKeyword => Some("unit"),
        Kind::ObjectKeyword => Some("object"),
        _ => None,
    }
}

fn unsupported(text: String) -> Shape {
    Shape::Known(TypeShape::Named {
        text,
        binding: Binding::Unproven {
            cause: Unproven::UnsupportedForm,
        },
    })
}

fn package_name(file: &str) -> Option<&str> {
    let parts = get_node_module_path_parts(file)?;
    file.get(..parts.package_root_index?)?
        .rsplit_once("/node_modules/")
        .map(|(_, name)| name)
}
