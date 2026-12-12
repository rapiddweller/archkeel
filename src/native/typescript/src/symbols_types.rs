// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Syntactic declaration types shared by TypeScript AST extraction and symbol emission.

use archkeel_facts::vocab::MethodKind;

use crate::source::Span;

/// All syntactic declarations and local export statements read from one file.
#[derive(Clone, Debug, Default)]
pub(crate) struct FileDeclarations {
    pub items: Vec<Decl>,
    pub local_exports: Vec<LocalExport>,
    pub default_export: Option<DefaultExport>,
    pub has_module_augmentation: bool,
    pub test_callbacks: Vec<crate::test_callbacks::Callback>,
}

/// How visible a declaration or member is in source syntax.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MemberAccess {
    PublicDeclared,
    ProtectedDeclared,
    PrivateDeclared(&'static str),
    PublicDefault,
}

/// One parameter of a written TypeScript signature.
#[derive(Clone, Debug)]
pub(crate) struct ParamDecl {
    pub name: String,
    pub kind: &'static str,
    pub annotation: Option<String>,
    pub annotation_span: Option<Span>,
    pub position_span: Span,
    pub default: Option<String>,
}

/// A written callable signature (function, arrow, function expression, or method).
#[derive(Clone, Debug)]
pub(crate) struct SignatureDecl {
    pub site: Span,
    pub params_span: Option<Span>,
    pub parameters: Vec<ParamDecl>,
    pub returns: Option<String>,
    pub returns_span: Option<Span>,
    pub complete: bool,
}

/// One attribute/field/property/enum-member of a class, interface, or enum.
#[derive(Clone, Debug)]
pub(crate) struct FieldDecl {
    pub name: String,
    pub access: MemberAccess,
    pub span: Span,
    pub annotation: Option<String>,
    pub literal_value: Option<String>,
    pub is_static: bool,
}

/// One method or constructor of a class or interface.
#[derive(Clone, Debug)]
pub(crate) struct MethodDecl {
    pub name: String,
    pub access: MemberAccess,
    pub kind: MethodKind,
    pub is_async: bool,
    pub accessor_kind: Option<&'static str>,
    pub span: Span,
    pub signature: SignatureDecl,
}

/// The kind and payload of a module-level or namespace-nested declaration.
#[derive(Clone, Debug)]
pub(crate) enum DeclKind {
    Function {
        is_async: bool,
        overload_sig: bool,
        annotation: Option<String>,
        signature: Option<SignatureDecl>,
    },
    Class {
        kind: ClassFlavor,
        fields: Vec<FieldDecl>,
        methods: Vec<MethodDecl>,
        enum_members: Vec<String>,
        fields_partial: Option<&'static str>,
        methods_partial: Option<&'static str>,
    },
    TypeAlias {
        alias: Option<String>,
    },
    Constant {
        annotation: Option<String>,
    },
    Binding {
        annotation: Option<String>,
    },
    Namespace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClassFlavor {
    Class,
    Interface,
    Enum,
}

/// A declared symbol at module level or inside a namespace.
#[derive(Clone, Debug)]
pub(crate) struct Decl {
    pub name: String,
    pub scope: Vec<String>,
    pub exported: bool,
    pub default_named: bool,
    pub span: Span,
    pub kind: DeclKind,
}

/// One specifier inside a local `export { local as exported }` without `from`.
#[derive(Clone, Debug)]
pub(crate) struct LocalExport {
    pub local: String,
    pub exported: String,
    pub aliased: bool,
    pub span: Span,
}

/// What `export default ...` points to when it is not an inline named/anonymous declaration.
#[derive(Clone, Debug)]
pub(crate) enum DefaultExport {
    Alias { target: String, span: Span },
    Value { span: Span },
}
