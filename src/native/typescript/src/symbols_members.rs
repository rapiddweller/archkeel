// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Syntactic extraction of TypeScript classes, interfaces, enums, and callable signatures.
//!
//! Reads class fields, constructor parameter properties, methods, interface property/method
//! signatures, enum members, and explicit parameter/return type annotations while reporting
//! honest `Partial` reasons for computed keys, index signatures, call/construct signatures,
//! decorators, or syntax errors.

use archkeel_facts::vocab::MethodKind;
use tree_sitter::Node;

use crate::source::Source;
use crate::symbols_signature::{extract_signature, type_annotation_text};
use crate::symbols_types::{
    ClassFlavor, Decl, DeclKind, FieldDecl, FileDeclarations, MemberAccess, MethodDecl,
};
use crate::tree::nodes::{children, named_children};

const ACCESSOR_FIELDS_PARTIAL: &str = "Getter and setter accessors define property-style members";

fn accessor_kind_of(parts: &[Node]) -> Option<&'static str> {
    parts.iter().find_map(|c| match c.kind() {
        "get" => Some("get"),
        "set" => Some("set"),
        _ => None,
    })
}

pub(crate) fn push_class(
    node: Node,
    source: &Source,
    scope: &[String],
    name: String,
    exported: bool,
    has_decorators: bool,
    out: &mut FileDeclarations,
) {
    let mut fields = Vec::new();
    let mut methods = Vec::new();
    let mut fields_partial = has_decorators.then_some("Decorators may add or transform members");
    let mut methods_partial = has_decorators.then_some("Decorators may add or transform members");
    if let Some(body) = node.child_by_field_name("body") {
        if body.has_error() {
            fields_partial.get_or_insert("Class body contains syntax errors");
            methods_partial.get_or_insert("Class body contains syntax errors");
        }
        for member in named_children(body) {
            match member.kind() {
                "public_field_definition" => {
                    read_class_field(member, source, &mut fields, &mut fields_partial);
                }
                "method_definition" | "abstract_method_signature" | "method_signature" => {
                    read_class_method(
                        member,
                        source,
                        &mut methods,
                        &mut fields,
                        &mut fields_partial,
                        &mut methods_partial,
                    );
                }
                "index_signature" => {
                    fields_partial.get_or_insert("Index signatures declare dynamic keys");
                }
                "decorator" => {
                    fields_partial.get_or_insert("Decorators may add or transform members");
                    methods_partial.get_or_insert("Decorators may add or transform members");
                }
                "ERROR" => {
                    fields_partial.get_or_insert("Class body contains syntax errors");
                    methods_partial.get_or_insert("Class body contains syntax errors");
                }
                _ => {}
            }
        }
    }
    out.items.push(Decl {
        name,
        scope: scope.to_vec(),
        exported,
        default_named: false,
        span: source.span(node, None),
        kind: DeclKind::Class {
            kind: ClassFlavor::Class,
            fields,
            methods,
            enum_members: Vec::new(),
            fields_partial,
            methods_partial,
        },
    });
}

fn read_class_field(
    node: Node,
    source: &Source,
    fields: &mut Vec<FieldDecl>,
    partial: &mut Option<&'static str>,
) {
    let Some(name_node) = node.child_by_field_name("name") else {
        return;
    };
    if name_node.kind() == "computed_property_name" {
        partial.get_or_insert("Computed member names are not statically enumerated");
        return;
    }
    let name = clean_member_name(name_node, source);
    let access = member_access(node, name_node, source);
    let is_static = children(node).iter().any(|c| c.kind() == "static");
    let annotation = node
        .child_by_field_name("type")
        .and_then(|ty| type_annotation_text(ty, source));
    fields.push(FieldDecl {
        name,
        access,
        span: source.span(node, None),
        annotation,
        literal_value: None,
        is_static,
    });
}

fn read_class_method(
    node: Node,
    source: &Source,
    methods: &mut Vec<MethodDecl>,
    fields: &mut Vec<FieldDecl>,
    fields_partial: &mut Option<&'static str>,
    methods_partial: &mut Option<&'static str>,
) {
    let Some(name_node) = node.child_by_field_name("name") else {
        return;
    };
    let parts = children(node);
    let accessor_kind = accessor_kind_of(&parts);
    if accessor_kind.is_some() {
        // Getters/setters are emitted as methods, so the Attribute inventory cannot claim completeness.
        fields_partial.get_or_insert(ACCESSOR_FIELDS_PARTIAL);
    }
    if name_node.kind() == "computed_property_name" {
        methods_partial.get_or_insert("Computed member names are not statically enumerated");
        return;
    }
    let name = clean_member_name(name_node, source);
    let access = member_access(node, name_node, source);
    let is_static = parts.iter().any(|c| c.kind() == "static");
    let is_async = parts.iter().any(|c| c.kind() == "async");
    let kind = if name == "constructor" && !is_static && accessor_kind.is_none() {
        extract_constructor_fields(node, source, fields);
        MethodKind::Constructor
    } else if is_static {
        MethodKind::Static
    } else {
        MethodKind::Instance
    };
    let signature = extract_signature(node, source);
    methods.push(MethodDecl {
        name,
        access,
        kind,
        is_async,
        accessor_kind,
        span: source.span(node, None),
        signature,
    });
}

fn extract_constructor_fields(method: Node, source: &Source, fields: &mut Vec<FieldDecl>) {
    let Some(params) = method.child_by_field_name("parameters") else {
        return;
    };
    for param in named_children(params) {
        if !matches!(param.kind(), "required_parameter" | "optional_parameter") {
            continue;
        }
        let parts = children(param);
        let access_mod = parts
            .iter()
            .find(|c| c.kind() == "accessibility_modifier")
            .map(|c| source.text(*c));
        let is_readonly = parts.iter().any(|c| c.kind() == "readonly");
        if access_mod.is_none() && !is_readonly {
            continue;
        }
        let Some(pat) = param.child_by_field_name("pattern") else {
            continue;
        };
        if pat.kind() != "identifier" {
            continue;
        }
        let access = match access_mod.as_deref() {
            Some("public") => MemberAccess::PublicDeclared,
            Some("protected") => MemberAccess::ProtectedDeclared,
            Some("private") => MemberAccess::PrivateDeclared("private"),
            _ => MemberAccess::PublicDefault,
        };
        let annotation = param
            .child_by_field_name("type")
            .and_then(|ty| type_annotation_text(ty, source));
        fields.push(FieldDecl {
            name: source.text(pat),
            access,
            span: source.span(param, None),
            annotation,
            literal_value: None,
            is_static: false,
        });
    }
}

pub(crate) fn push_interface(
    node: Node,
    source: &Source,
    scope: &[String],
    name: String,
    exported: bool,
    out: &mut FileDeclarations,
) {
    let mut fields = Vec::new();
    let mut methods = Vec::new();
    let mut fields_partial = None;
    let mut methods_partial = None;
    if let Some(body) = node.child_by_field_name("body") {
        if body.has_error() {
            fields_partial.get_or_insert("Interface body contains syntax errors");
            methods_partial.get_or_insert("Interface body contains syntax errors");
        }
        for member in named_children(body) {
            match member.kind() {
                "property_signature" => {
                    read_interface_property(member, source, &mut fields, &mut fields_partial);
                }
                "method_signature" => {
                    read_interface_method(
                        member,
                        source,
                        &mut methods,
                        &mut fields_partial,
                        &mut methods_partial,
                    );
                }
                "index_signature" => {
                    fields_partial.get_or_insert("Index signatures declare dynamic keys");
                }
                "call_signature" | "construct_signature" => {
                    methods_partial
                        .get_or_insert("Call or construct signatures are not named methods");
                }
                "ERROR" => {
                    fields_partial.get_or_insert("Interface body contains syntax errors");
                    methods_partial.get_or_insert("Interface body contains syntax errors");
                }
                _ => {}
            }
        }
    }
    out.items.push(Decl {
        name,
        scope: scope.to_vec(),
        exported,
        default_named: false,
        span: source.span(node, None),
        kind: DeclKind::Class {
            kind: ClassFlavor::Interface,
            fields,
            methods,
            enum_members: Vec::new(),
            fields_partial,
            methods_partial,
        },
    });
}

fn read_interface_property(
    member: Node,
    source: &Source,
    fields: &mut Vec<FieldDecl>,
    fields_partial: &mut Option<&'static str>,
) {
    let Some(name_node) = member.child_by_field_name("name") else {
        return;
    };
    if name_node.kind() == "computed_property_name" {
        fields_partial.get_or_insert("Computed member names are not statically enumerated");
        return;
    }
    let annotation = member
        .child_by_field_name("type")
        .and_then(|ty| type_annotation_text(ty, source));
    fields.push(FieldDecl {
        name: clean_member_name(name_node, source),
        access: MemberAccess::PublicDefault,
        span: source.span(member, None),
        annotation,
        literal_value: None,
        is_static: false,
    });
}

fn read_interface_method(
    member: Node,
    source: &Source,
    methods: &mut Vec<MethodDecl>,
    fields_partial: &mut Option<&'static str>,
    methods_partial: &mut Option<&'static str>,
) {
    let Some(name_node) = member.child_by_field_name("name") else {
        return;
    };
    let parts = children(member);
    let accessor_kind = accessor_kind_of(&parts);
    if accessor_kind.is_some() {
        fields_partial.get_or_insert(ACCESSOR_FIELDS_PARTIAL);
    }
    if name_node.kind() == "computed_property_name" {
        methods_partial.get_or_insert("Computed member names are not statically enumerated");
        return;
    }
    methods.push(MethodDecl {
        name: clean_member_name(name_node, source),
        access: MemberAccess::PublicDefault,
        kind: MethodKind::Instance,
        is_async: false,
        accessor_kind,
        span: source.span(member, None),
        signature: extract_signature(member, source),
    });
}

pub(crate) fn push_enum(
    node: Node,
    source: &Source,
    scope: &[String],
    name: String,
    exported: bool,
    out: &mut FileDeclarations,
) {
    let mut fields = Vec::new();
    let mut enum_members = Vec::new();
    let mut fields_partial = None;
    if let Some(body) = node.child_by_field_name("body") {
        if body.has_error() {
            fields_partial.get_or_insert("Enum body contains syntax errors");
        }
        for member in named_children(body) {
            push_enum_member(
                member,
                source,
                &mut fields,
                &mut enum_members,
                &mut fields_partial,
            );
        }
    }
    out.items.push(Decl {
        name,
        scope: scope.to_vec(),
        exported,
        default_named: false,
        span: source.span(node, None),
        kind: DeclKind::Class {
            kind: ClassFlavor::Enum,
            fields,
            methods: Vec::new(),
            enum_members,
            fields_partial,
            methods_partial: None,
        },
    });
}

fn clean_member_name(node: Node, source: &Source) -> String {
    let text = source.text(node);
    if node.kind() == "string" {
        let mut chars = text.chars();
        chars.next();
        chars.next_back();
        chars.as_str().to_owned()
    } else {
        text
    }
}

fn member_access(member: Node, name_node: Node, source: &Source) -> MemberAccess {
    if name_node.kind() == "private_property_identifier" {
        return MemberAccess::PrivateDeclared("#");
    }
    for child in children(member) {
        if child.kind() == "accessibility_modifier" {
            return match source.text(child).as_str() {
                "public" => MemberAccess::PublicDeclared,
                "protected" => MemberAccess::ProtectedDeclared,
                "private" => MemberAccess::PrivateDeclared("private"),
                _ => MemberAccess::PublicDefault,
            };
        }
    }
    MemberAccess::PublicDefault
}

fn push_enum_member(
    member: Node,
    source: &Source,
    fields: &mut Vec<FieldDecl>,
    enum_members: &mut Vec<String>,
    fields_partial: &mut Option<&'static str>,
) {
    match member.kind() {
        "property_identifier" => {
            let m_name = source.text(member);
            enum_members.push(m_name.clone());
            fields.push(FieldDecl {
                name: m_name,
                access: MemberAccess::PublicDefault,
                span: source.span(member, None),
                annotation: None,
                literal_value: None,
                is_static: false,
            });
        }
        "enum_assignment" => {
            let Some(name_node) = member.child_by_field_name("name") else {
                return;
            };
            let m_name = clean_member_name(name_node, source);
            let literal_value = member
                .child_by_field_name("value")
                .filter(|v| matches!(v.kind(), "number" | "string" | "unary_expression"))
                .map(|v| source.text(v).trim().to_owned());
            enum_members.push(m_name.clone());
            fields.push(FieldDecl {
                name: m_name,
                access: MemberAccess::PublicDefault,
                span: source.span(member, None),
                annotation: None,
                literal_value,
                is_static: false,
            });
        }
        "comment" => {}
        _ => {
            fields_partial.get_or_insert("Enum body contains unmodeled members");
        }
    }
}
