// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The data of the symbols section.

use schemars::JsonSchema;
use serde::Serialize;

use crate::data::entry_points::EntryEvidence;
use crate::ids::{EvidenceId, FactId, ModuleName, PackageName};
use crate::nested::{
    AttributeDeclaration, BaseDeclaration, ContextmanagerSignature, DefinitionContext, Field,
    GenericBase, GuardBooleanMember, MemberInventory, Parameter, PropertyBinding, StoredFieldWrite,
    VisibilityDetail,
};
use crate::nullable::{Literal, Nullable};
use crate::type_shape::TypeShape;
use crate::vocab::{AliasGap, ClassKind, MethodKind, Status, SymbolCategory, Visibility};

/// One occurrence in the written expression of an alias.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct AliasOperand {
    /// The spelling at the use site.
    pub written: String,
    /// The qualified binding, when known.
    pub binding: Option<String>,
    /// The resolution of this occurrence, including a referenced alias.
    pub status: Status,
    /// Why the binding is incomplete.
    pub gap: Option<AliasGap>,
    /// One-based line in the declaration file.
    pub line: i64,
    /// Zero-based byte offset in the line.
    pub column: i64,
}

facts_data! {
    /// A class, an interface, an enum or a mixin declaration.
    pub struct ClassData {
        /// The attributes that the class declares.
        [read] attribute_declarations: Vec<AttributeDeclaration>,
        /// The bases that the class names.
        [read] base_declarations: Vec<BaseDeclaration>,
        /// The root names of the bases.
        [read skip] base_roots: Option<Vec<String>>,
        /// The bases as written.
        [read skip] bases: Option<Vec<String>>,
        /// True when the body of the class has control flow.
        [read skip] class_body_control_flow: Option<bool>,
        /// True when the header of the class is read in full.
        [read] class_header_static: bool,
        /// The kind of the class.
        [read skip] class_kind: Option<ClassKind>,
        /// The names of the members of the class.
        /// True when `__all__` lists the name.
        [read skip] declared_in_all: Option<bool>,
        /// The evidence of the decorators.
        [wire skip] decorator_evidence_ids: Option<Vec<EvidenceId>>,
        /// The decorators as written.
        [read] decorators: Vec<String>,
        /// True when a call of the class returns an instance.
        [read skip] default_instance_result: Option<bool>,
        /// The places where the definition is made.
        [read skip] definition_contexts: Option<Vec<DefinitionContext>>,
        /// The members of an enum class.
        [read skip] enum_members: Option<Vec<String>>,
        /// The fields of the class.
        [read skip] fields: Option<Vec<Field>>,
        /// True when the instances cannot change.
        [read skip] frozen_object: Option<bool>,
        /// The generic bases with their arguments.
        [read skip] generic_bases: Option<Vec<GenericBase>>,
        /// The type parameters of the class.
        [read skip] generic_parameters: Option<Vec<String>>,
        /// The boolean members that a guard reads.
        [read skip] guard_boolean_members: Option<Vec<GuardBooleanMember>>,
        /// The evidence of the scope of the instance members.
        [read skip_nullable] instance_member_scope_evidence_id: Nullable<EvidenceId>,
        /// The instance members that the class writes.
        [read skip] instance_member_writes: Option<Vec<String>>,
        /// The id of the symbol that holds it in the source text.
        #[schemars(with = "crate::nullable::Nullable<FactId>")]
        [read required] lexical_parent_id: Option<FactId>,
        /// The inventories of the members, by kind.
        [read] member_inventories: Vec<MemberInventory>,
        /// True when the class can serve as a mixin.
        [read skip] mixin_capable: Option<bool>,
        /// The modifiers as written.
        [wire skip] modifiers: Option<Vec<String>>,
        /// The module that holds it.
        [read] module: ModuleName,
        /// The name as written.
        [read] name: String,
        /// True when the namespace binds the name.
        [read skip] namespace_bound: Option<bool>,
        /// True when the definition is an overload signature.
        [wire skip] overload_signature: Option<bool>,
        /// The package that holds the module.
        [read] package: PackageName,
        /// The qualified name of the parent symbol.
        #[schemars(with = "crate::nullable::Nullable<String>")]
        [read required] parent: Option<String>,
        /// The names of the properties.
        [read skip] property_members: Option<Vec<String>>,
        /// The name with the names of its parents.
        [read] qualified_name: String,
        /// True when the collector reads the whole signature.
        [wire skip] signature_complete: Option<bool>,
        /// True when one statement binds the name in the source.
        [read] source_binding_unique: bool,
        /// True when the header of the class in the source is read in full.
        [read skip] source_class_header_static: Option<bool>,
        /// The file that holds the source.
        [wire skip] source_file: Option<String>,
        /// True when no statement rebinds the member.
        [read] source_member_binding_static: bool,
        /// True when no statement rebinds the owner of the members.
        [read skip] source_member_owner_static: Option<bool>,
        /// The category of the symbol.
        [read] symbol_category: SymbolCategory,
        /// True when the header of the typed dict is read in full.
        [read skip] typed_dict_header_static: Option<bool>,
        /// The attributes and properties that a type checker lists for the class, without a record here.
        [read skip] unrecorded_attributes: Option<Vec<String>>,
        /// The methods that a type checker lists for the class, without a record here.
        [read skip] unrecorded_methods: Option<Vec<String>>,
        /// The visibility of the symbol.
        [read skip] visibility: Option<Visibility>,
        /// How the visibility is written and why it holds.
        [read] visibility_detail: VisibilityDetail,
    }
}

facts_data! {
    /// A function or a method and its signature.
    pub struct CallableData {
        /// The kind of accessor, for a property method.
        [read skip] accessor_kind: Option<String>,
        /// The annotation as written.
        [read skip_nullable] annotation: Nullable<String>,
        /// True for an `async` function.
        [read skip "async"] is_async: Option<bool>,
        /// True when the header of the class is read in full.
        [wire skip] class_header_static: Option<bool>,
        /// The signature facts of a context manager factory.
        [read skip] contextmanager_signature: Option<ContextmanagerSignature>,
        /// True when `__all__` lists the name.
        [read skip] declared_in_all: Option<bool>,
        /// The evidence of the decorators.
        [wire skip] decorator_evidence_ids: Option<Vec<EvidenceId>>,
        /// The decorators as written.
        [read] decorators: Vec<String>,
        /// The places where the definition is made.
        [read skip] definition_contexts: Option<Vec<DefinitionContext>>,
        /// The id of the symbol that holds it in the source text.
        #[schemars(with = "crate::nullable::Nullable<FactId>")]
        [read required] lexical_parent_id: Option<FactId>,
        /// Whether the producer recognizes a test definition in source.
        [wire never] is_test: Option<bool>,
        /// The last line of the complete callable, when it differs from its declaration evidence.
        [wire never] body_end_line: Option<i64>,
        /// Console commands bound to this definition in the live collection (AD-4061).
        [live never] console_scripts: Vec<EntryEvidence>,
        /// The kind of the method.
        [read skip] method_kind: Option<MethodKind>,
        /// The modifiers as written.
        [read skip] modifiers: Option<Vec<String>>,
        /// The module that holds it.
        [read] module: ModuleName,
        /// The name as written.
        [read] name: String,
        /// True when the namespace binds the name.
        [read skip] namespace_bound: Option<bool>,
        /// True when the definition is an overload signature.
        [read] overload_signature: bool,
        /// True when overloads exist.
        [read skip] overloaded: Option<bool>,
        /// The package that holds the module.
        [read] package: PackageName,
        /// The parameters in order.
        [read] parameters: Vec<Parameter>,
        /// Evidence of the text between the parameter parentheses.
        #[serde(deserialize_with = "crate::nullable::present")]
        #[schemars(with = "EvidenceId")]
        [read skip] parameter_list_evidence_id: Option<EvidenceId>,
        /// True when the collector reads each parameter.
        [read skip] parameters_contained: Option<bool>,
        /// The qualified name of the parent symbol.
        #[schemars(with = "crate::nullable::Nullable<String>")]
        [read required] parent: Option<String>,
        /// The binding that a property method makes.
        [read skip] property_binding: Option<PropertyBinding>,
        /// The name with the names of its parents.
        [read] qualified_name: String,
        /// The parameter that holds the receiver.
        [read skip_nullable] receiver_parameter: Nullable<String>,
        /// The return annotation as written.
        #[schemars(with = "crate::nullable::Nullable<String>")]
        [read required] returns: Option<String>,
        /// Evidence of the written return type tokens.
        #[serde(deserialize_with = "crate::nullable::present")]
        #[schemars(with = "EvidenceId")]
        [read skip] returns_evidence_id: Option<EvidenceId>,
        /// The shape of the written return type.
        [read skip] returns_shape: Option<TypeShape>,
        /// The zero-based argument index of a proved declared error type.
        [read skip] returns_error_index: Option<u8>,
        /// The shape of the function body, as a digest text.
        [read skip] shape: Option<String>,
        /// The number of nodes in the shape.
        [read skip] shape_nodes: Option<i64>,
        /// True when the collector reads the whole signature.
        [read skip] signature_complete: Option<bool>,
        /// Evidence of the whole written signature.
        #[serde(deserialize_with = "crate::nullable::present")]
        #[schemars(with = "EvidenceId")]
        [read skip] signature_evidence_id: Option<EvidenceId>,
        /// True when the decorators of the signature are proven.
        [read skip] signature_decorators_proven: Option<bool>,
        /// True when no statement rebinds the name.
        [read skip] source_binding_static: Option<bool>,
        /// True when one statement binds the name in the source.
        [read skip] source_binding_unique: Option<bool>,
        /// The file that holds the source.
        [wire skip] source_file: Option<String>,
        /// True when the method binding is final.
        [read skip] source_final_method_binding: Option<bool>,
        /// True when no statement rebinds the member.
        [read skip] source_member_binding_static: Option<bool>,
        /// The writes of parameters into fields.
        [read skip] stored_field_writes: Option<Vec<StoredFieldWrite>>,
        /// The category of the symbol.
        [read] symbol_category: SymbolCategory,
        /// The visibility of the symbol.
        [read skip] visibility: Option<Visibility>,
        /// How the visibility is written and why it holds.
        [read] visibility_detail: VisibilityDetail,
    }
}

facts_data! {
    /// A constant, a type alias or another named binding of a value.
    pub struct ValueData {
        /// The type that the alias names.
        [read skip] alias: Option<String>,
        /// The first unresolved operand of this declaration or its re-export.
        [live never] alias_gap: Option<AliasGap>,
        /// All occurrences in source order, including repeated names.
        [live never] alias_operands: Option<Vec<AliasOperand>>,
        /// The annotation as written.
        [read skip_nullable] annotation: Nullable<String>,
        /// The shape of the written annotation.
        [read skip] annotation_shape: Option<TypeShape>,
        /// True when the header of the class is read in full.
        [read skip] class_header_static: Option<bool>,
        /// The constant value, when it is one.
        [read skip_nullable] constant: Nullable<Literal>,
        /// The type measured from an unannotated literal by the linked collector.
        [live never] literal_type: Option<String>,
        /// The evidence of the decorators.
        [read skip] decorator_evidence_ids: Option<Vec<EvidenceId>>,
        /// The decorators as written.
        [read skip] decorators: Option<Vec<String>>,
        /// The places where the definition is made.
        [read skip] definition_contexts: Option<Vec<DefinitionContext>>,
        /// The expression that sets the value.
        [read skip_nullable] initializer: Nullable<String>,
        /// The id of the symbol that holds it in the source text.
        [read skip_nullable] lexical_parent_id: Nullable<FactId>,
        /// The modifiers as written.
        [read skip] modifiers: Option<Vec<String>>,
        /// The module that holds it.
        [read] module: ModuleName,
        /// The name as written.
        [read] name: String,
        /// True when the definition is an overload signature.
        [read skip] overload_signature: Option<bool>,
        /// The package that holds the module.
        [read skip] package: Option<PackageName>,
        /// The parameters, when the value is a callable type.
        [read skip] parameters: Option<Vec<Parameter>>,
        /// The qualified name of the parent symbol.
        #[schemars(with = "crate::nullable::Nullable<String>")]
        [read required] parent: Option<String>,
        /// The name with the names of its parents.
        [read] qualified_name: String,
        /// The kind of the record.
        [read skip] record_kind: Option<String>,
        /// The return annotation as written.
        [read skip_nullable] returns: Nullable<String>,
        /// True when the collector reads the whole signature.
        [read skip] signature_complete: Option<bool>,
        /// True when one statement binds the name in the source.
        [read] source_binding_unique: bool,
        /// The file that holds the source.
        [read skip] source_file: Option<String>,
        /// True when no statement rebinds the member.
        [read skip] source_member_binding_static: Option<bool>,
        /// The category of the symbol.
        [read skip] symbol_category: Option<SymbolCategory>,
        /// The visibility of the symbol.
        [read skip] visibility: Option<Visibility>,
        /// How the visibility is written and why it holds.
        [read] visibility_detail: VisibilityDetail,
    }
}

/// The fields that each declaration shares: where it is, what it is called and how visible it is.
/// A producer that reads declarations without types (Rust) builds its data from this header.
#[derive(Clone, Debug)]
pub struct Declared {
    /// The module that holds it.
    pub module: ModuleName,
    /// The package that holds the module.
    pub package: PackageName,
    /// The name as written.
    pub name: String,
    /// The name with the names of its parents.
    pub qualified_name: String,
    /// The qualified name of the type or trait that holds the declaration.
    pub parent: Option<String>,
    /// The id of the symbol that holds it in the source text.
    pub lexical_parent_id: Option<FactId>,
    /// No other declaration of the file has the same qualified name.
    pub unique: bool,
    /// How the visibility is written and why it holds.
    pub visibility: VisibilityDetail,
}

impl ClassData {
    /// A class-like declaration. The members and the bases are not read, so the lists are empty.
    pub fn declared(header: Declared, class_kind: ClassKind) -> Self {
        ClassData {
            attribute_declarations: Vec::new(),
            base_declarations: Vec::new(),
            base_roots: None,
            bases: None,
            class_body_control_flow: None,
            class_header_static: true,
            class_kind: Some(class_kind),
            declared_in_all: None,
            decorator_evidence_ids: None,
            decorators: Vec::new(),
            default_instance_result: None,
            definition_contexts: None,
            enum_members: None,
            fields: None,
            frozen_object: None,
            generic_bases: None,
            generic_parameters: None,
            guard_boolean_members: None,
            instance_member_scope_evidence_id: Nullable::Absent,
            instance_member_writes: None,
            lexical_parent_id: header.lexical_parent_id,
            member_inventories: Vec::new(),
            mixin_capable: None,
            modifiers: None,
            module: header.module,
            name: header.name,
            namespace_bound: None,
            overload_signature: None,
            package: header.package,
            parent: header.parent,
            property_members: None,
            qualified_name: header.qualified_name,
            signature_complete: None,
            source_binding_unique: header.unique,
            source_class_header_static: None,
            source_file: None,
            source_member_binding_static: true,
            source_member_owner_static: None,
            symbol_category: SymbolCategory::Class,
            typed_dict_header_static: None,
            unrecorded_attributes: None,
            unrecorded_methods: None,
            visibility: None,
            visibility_detail: header.visibility,
        }
    }
}

impl CallableData {
    /// A function or a method whose parameters are not read: `signature_complete` is false.
    pub fn declared(header: Declared, method_kind: Option<MethodKind>) -> Self {
        let method = method_kind.is_some();
        CallableData {
            accessor_kind: None,
            annotation: Nullable::Absent,
            is_async: None,
            class_header_static: None,
            contextmanager_signature: None,
            declared_in_all: None,
            decorator_evidence_ids: None,
            decorators: Vec::new(),
            definition_contexts: None,
            lexical_parent_id: header.lexical_parent_id,
            is_test: None,
            body_end_line: None,
            console_scripts: Vec::new(),
            method_kind,
            modifiers: None,
            module: header.module,
            name: header.name,
            namespace_bound: None,
            overload_signature: false,
            overloaded: None,
            package: header.package,
            parameters: Vec::new(),
            parameter_list_evidence_id: None,
            parameters_contained: None,
            parent: header.parent,
            property_binding: None,
            qualified_name: header.qualified_name,
            receiver_parameter: Nullable::Absent,
            returns: None,
            returns_evidence_id: None,
            returns_shape: None,
            returns_error_index: None,
            shape: None,
            shape_nodes: None,
            signature_complete: Some(false),
            signature_evidence_id: None,
            signature_decorators_proven: None,
            source_binding_static: None,
            source_binding_unique: Some(header.unique),
            source_file: None,
            source_final_method_binding: None,
            source_member_binding_static: method.then_some(true),
            stored_field_writes: None,
            symbol_category: if method {
                SymbolCategory::Method
            } else {
                SymbolCategory::Function
            },
            visibility: None,
            visibility_detail: header.visibility,
        }
    }
}

impl ValueData {
    /// A constant, a static, a type alias or a macro. `category` is `None` for a static, which
    /// the host reads from the kind.
    /// `source_file` identifies the physical file when the producer supplies it.
    pub fn declared(
        header: Declared,
        category: Option<SymbolCategory>,
        source_file: Option<String>,
    ) -> Self {
        ValueData {
            alias: None,
            alias_gap: None,
            alias_operands: None,
            annotation: Nullable::Absent,
            annotation_shape: None,
            class_header_static: None,
            constant: Nullable::Absent,
            literal_type: None,
            decorator_evidence_ids: None,
            decorators: None,
            definition_contexts: None,
            initializer: Nullable::Absent,
            lexical_parent_id: header
                .lexical_parent_id
                .map_or(Nullable::Null, Nullable::Value),
            modifiers: None,
            module: header.module,
            name: header.name,
            overload_signature: None,
            package: Some(header.package),
            parameters: None,
            parent: header.parent,
            qualified_name: header.qualified_name,
            record_kind: None,
            returns: Nullable::Absent,
            signature_complete: None,
            source_binding_unique: header.unique,
            source_file,
            source_member_binding_static: None,
            symbol_category: category,
            visibility: None,
            visibility_detail: header.visibility,
        }
    }
}
