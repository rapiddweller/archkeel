// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the written callable and member inventories of declarations.

use serde::Serialize;
use tsrs_ast::{
    Kind, ModifierFlags, Node, get_combined_modifier_flags, is_decorator,
    is_parameter_property_declaration, is_string_literal_like,
};
use tsrs_checker::{TypeDataTag, TypeFlags, TypeFormatFlags};
use tsrs_core::P;

use super::shapes::Shape;
use super::{Access, Citation, FileDeclarations, inline_function};
use crate::compiler::{Mode, Result, text};

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Record {
    Function(Operation),
    Method(Operation),
    Class(Members),
    Enum(Members),
    Interface {
        generic: Vec<&'static str>,
        extends: Vec<Shape>,
        #[serde(flatten)]
        members: Members,
    },
    TypeAlias {
        written: String,
        shape: Shape,
    },
    Const {
        written: Option<String>,
    },
}

#[derive(Default, Serialize)]
pub(super) struct Members {
    #[serde(skip_serializing_if = "Option::is_none")]
    fields: Option<Vec<Field>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fields_complete: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    methods_complete: Option<bool>,
}

#[derive(Serialize)]
struct Field {
    name: String,
    written: Option<String>,
    optional: bool,
    shape: Option<Shape>,
    declaration: Citation,
    #[serde(skip_serializing_if = "Option::is_none")]
    visibility: Option<Access>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_static: Option<bool>,
}

#[derive(Serialize)]
pub(super) struct Operation {
    #[serde(rename = "async")]
    is_async: bool,
    generic: Vec<&'static str>,
    parameters: Vec<Parameter>,
    signature_complete: bool,
    returns: Returns,
}

#[derive(Serialize)]
struct Parameter {
    name: String,
    written: Option<String>,
    optional: bool,
    rest: bool,
    default: Option<String>,
    shape: Option<Shape>,
}

#[derive(Serialize)]
struct Returns {
    written: Option<String>,
    shape: Option<Shape>,
    inferred: Option<String>,
}

impl FileDeclarations<'_, '_> {
    pub(super) fn record(
        &mut self,
        node: P<Node>,
        kind: Kind,
        name: &str,
    ) -> Result<Option<Record>> {
        let record = match kind {
            Kind::FunctionDeclaration => Record::Function(self.operation(node, name)?),
            Kind::MethodDeclaration | Kind::Constructor => {
                Record::Method(self.operation(node, name)?)
            }
            Kind::ClassDeclaration => Record::Class(self.inventory(node)?),
            Kind::EnumDeclaration => Record::Enum(self.inventory(node)?),
            Kind::InterfaceDeclaration => self.interface(node)?,
            Kind::TypeAliasDeclaration => {
                let written = node
                    .type_node()
                    .ok_or("TypeScript type alias has no type node")?;
                Record::TypeAlias {
                    written: text(written)?,
                    shape: self.shape(written, 0)?,
                }
            }
            Kind::VariableDeclaration => Record::Const {
                written: node.type_node().map(text).transpose()?,
            },
            _ => return Ok(None),
        };
        Ok(Some(record))
    }

    fn operation(&mut self, node: P<Node>, name: &str) -> Result<Operation> {
        let signature = self.checker.get_signature_from_declaration_exported(node);
        let parameters = node
            .parameters()
            .iter()
            .map(|&param| self.parameter(param))
            .collect::<Result<Vec<_>>>()?;
        let type_node = node.type_node();
        let mut returns = Returns {
            written: type_node.map(text).transpose()?,
            shape: type_node.map(|n| self.shape(n, 0)).transpose()?,
            inferred: None,
        };
        if type_node.is_none() {
            let inferred = self
                .checker
                .get_return_type_of_signature_exported(signature);
            let error = inferred.flags().contains(TypeFlags::Any)
                && inferred.data_tag() == TypeDataTag::Intrinsic
                && inferred.as_intrinsic_type().intrinsic_name() == "error";
            if error {
                self.gap(
                    "return_type_unresolved",
                    format!("the return type of {name} cannot be given"),
                    Some(self.citation(node)?),
                );
            } else {
                returns.inferred = Some(self.checker.type_to_string_ex_exported(
                    inferred,
                    None,
                    TypeFormatFlags::NoTruncation,
                    None,
                ));
            }
        }
        Ok(Operation {
            is_async: get_combined_modifier_flags(node).contains(ModifierFlags::Async),
            generic: generics(node),
            signature_complete: if self.project.mode == Mode::Exports {
                type_node.is_some() && parameters.iter().all(|p| p.written.is_some())
            } else {
                signature.declaration() == Some(node)
            },
            parameters,
            returns,
        })
    }

    fn parameter(&mut self, node: P<Node>) -> Result<Parameter> {
        let param = node.as_parameter_declaration();
        let name = text(param.name())?;
        let type_node = node.type_node();
        if self.project.mode == Mode::Exports && type_node.is_none() {
            self.gap(
                "parameter_type_not_written",
                format!("parameter {name} has no written type"),
                Some(self.citation(node)?),
            );
        }
        Ok(Parameter {
            name,
            written: type_node.map(text).transpose()?,
            optional: node.question_token().is_some(),
            rest: param.dot_dot_dot_token().is_some(),
            default: node.initializer().map(text).transpose()?,
            shape: type_node.map(|n| self.shape(n, 0)).transpose()?,
        })
    }

    fn interface(&mut self, node: P<Node>) -> Result<Record> {
        let mut extends = Vec::new();
        let clauses = node.as_interface_declaration().heritage_clauses();
        for clause in clauses.iter().flat_map(|clauses| clauses.nodes()) {
            for &element in clause.as_heritage_clause().types().nodes() {
                extends.push(Shape::unsupported(text(element)?));
            }
        }
        Ok(Record::Interface {
            generic: generics(node),
            extends,
            members: self.inventory(node)?,
        })
    }

    fn inventory(&mut self, node: P<Node>) -> Result<Members> {
        let selected = self.project.mode != Mode::Exports;
        let interface = node.kind() == Kind::InterfaceDeclaration;
        let code_index = self.project.mode == Mode::CodeIndex;
        if !selected && !interface {
            return Ok(Members::default());
        }
        let mut complete = !decorated(node)
            && match node.kind() {
                Kind::InterfaceDeclaration => {
                    node.as_interface_declaration().heritage_clauses().is_none()
                }
                Kind::ClassDeclaration => node.as_class_declaration().heritage_clauses().is_none(),
                _ => true,
            };
        let mut fields = Vec::new();
        for &member in node.members() {
            let field = match node.kind() {
                Kind::InterfaceDeclaration => member.kind() == Kind::PropertySignature,
                Kind::ClassDeclaration => {
                    member.kind() == Kind::PropertyDeclaration
                        && !(code_index && callable_field(member))
                }
                Kind::EnumDeclaration => member.name().is_some_and(plain_name),
                _ => false,
            };
            if field {
                fields.push(self.field(member, selected)?);
            }
            complete &= !decorated(member) && modeled_member(node.kind(), member);
        }
        Ok(Members {
            fields: Some(fields),
            fields_complete: selected.then_some(complete),
            methods_complete: selected.then_some(complete),
        })
    }

    fn field(&mut self, node: P<Node>, selected: bool) -> Result<Field> {
        let name = node.name().ok_or("TypeScript field has no name")?;
        let name = if selected && plain_name(name) {
            name.text().to_owned()
        } else {
            text(name)?
        };
        let type_node = node.type_node();
        Ok(Field {
            name,
            written: type_node.map(text).transpose()?,
            optional: node.question_token().is_some(),
            shape: type_node.map(|n| self.shape(n, 0)).transpose()?,
            declaration: self.citation(node)?,
            visibility: selected.then(|| visibility(node)),
            is_static: selected
                .then(|| get_combined_modifier_flags(node).contains(ModifierFlags::Static)),
        })
    }
}

fn generics(node: P<Node>) -> Vec<&'static str> {
    node.type_parameters()
        .iter()
        .map(|param| param.as_type_parameter_declaration().name().text())
        .collect()
}

fn plain_name(node: P<Node>) -> bool {
    matches!(
        node.kind(),
        Kind::Identifier | Kind::PrivateIdentifier | Kind::NumericLiteral
    ) || is_string_literal_like(node)
}

pub(super) fn callable_field(node: P<Node>) -> bool {
    node.kind() == Kind::PropertyDeclaration
        && node.name().is_some_and(plain_name)
        && inline_function(node.initializer()).is_some()
}

pub(super) fn visibility(node: P<Node>) -> Access {
    let flags = get_combined_modifier_flags(node);
    if node
        .name()
        .is_some_and(|name| name.kind() == Kind::PrivateIdentifier)
        || flags.contains(ModifierFlags::Private)
    {
        Access::Private
    } else if flags.contains(ModifierFlags::Protected) {
        Access::Protected
    } else {
        Access::Public
    }
}

fn decorated(node: P<Node>) -> bool {
    node.modifier_nodes()
        .iter()
        .any(|&modifier| is_decorator(modifier))
}

fn modeled_member(owner: Kind, member: P<Node>) -> bool {
    let named = member.name().is_some_and(plain_name);
    match owner {
        Kind::InterfaceDeclaration => member.kind() == Kind::PropertySignature && named,
        Kind::ClassDeclaration => match member.kind() {
            Kind::PropertyDeclaration => named,
            Kind::MethodDeclaration => named && member.body().is_some(),
            Kind::Constructor => {
                member.body().is_some()
                    && member
                        .parameters()
                        .iter()
                        .all(|&p| !is_parameter_property_declaration(p, member))
            }
            _ => false,
        },
        Kind::EnumDeclaration => named,
        _ => false,
    }
}
