// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The sections of a reply and the kinds that each section holds.
//!
//! The section decides the data type of a kind: `dynamic_import` is an import in `imports` and a
//! typing signal in `typing_signals`. A kind that its section does not hold is a decode error.

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::de::Error as _;
use serde::ser::Serializer;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};

use crate::data::{
    BindingData, CallData, CallableData, ClassData, ConstructData, GapData, ImportData,
    NumericOperandData, PlaceholderData, PlainConstructData, ReferenceData, SelectorData,
    SignalData, SourceRoleData, UnusedBindingData, ValueData,
};
use crate::fields::{Fields, Project};
use crate::record::{FactData, Record};
use crate::vocab::{ExceptionName, Kind};

#[macro_use]
mod section_facts;

/// The data of a section: it gives the section that holds its records.
pub trait IntoSection: FactData {
    /// Wraps the records into the section that holds this data.
    fn section(records: Vec<Record<Self>>) -> Section;

    /// The name of the section on the wire.
    fn section_name() -> &'static str {
        Self::section(Vec::new()).name()
    }

    /// The records of `section`, when it is the section of this data.
    fn records(section: &Section) -> Option<&[Record<Self>]>;
}

/// The common typed payload of each kind of a section whose kinds share one data type. A trait
/// declared here, so the impl that `section_facts!` writes in this module is anchored here
/// (AD-662).
pub trait CommonData {
    /// The data type of every kind.
    type Data;

    /// The payload of this kind.
    fn data(&self) -> &Self::Data;
}

impl IntoSection for GapFact {
    fn section(records: Vec<Record<Self>>) -> Section {
        Section::Unknowns(records)
    }

    fn records(section: &Section) -> Option<&[Record<Self>]> {
        match section {
            Section::Unknowns(records) => Some(records),
            _ => None,
        }
    }
}

section_facts! {
    /// The kinds of the `imports` section.
    pub enum ImportFact in Imports {
        /// An import statement or imported name.
        Import(ImportData),
        /// An import that publishes the name again.
        Reexport(ImportData),
        /// A type-only import.
        ImportType(ImportData),
        /// An `import x = require()` form.
        ImportEquals(ImportData),
        /// A `require` call.
        Require(ImportData),
        /// An import that uses an import call expression or a runtime loader API.
        DynamicImport(ImportData),
        /// A global that a script file binds.
        ScriptGlobal(ImportData),
        /// An import inside a macro body.
        MacroBody(ImportData),
        /// A call whose impl the compiler selected in another module (AD-1136).
        SelectedImpl(ImportData),
    }
}

/// The data of an import record: each import kind has the same data type.
macro_rules! import_data {
    ($fact:expr) => {
        match $fact {
            ImportFact::Import(data)
            | ImportFact::Reexport(data)
            | ImportFact::ImportType(data)
            | ImportFact::ImportEquals(data) => data,
            ImportFact::Require(data)
            | ImportFact::DynamicImport(data)
            | ImportFact::ScriptGlobal(data)
            | ImportFact::MacroBody(data)
            | ImportFact::SelectedImpl(data) => data,
        }
    };
}

impl ImportFact {
    /// The data of the import; every import kind has the same data type.
    pub fn data(&self) -> &ImportData {
        import_data!(self)
    }

    /// The import data that the record holds, for an edit.
    pub fn data_mut(&mut self) -> &mut ImportData {
        import_data!(self)
    }
}

impl Record<ImportFact> {
    /// Complete the import route without replacing its kind or identity.
    pub fn import_mut(&mut self) -> &mut ImportData {
        self.data.data_mut()
    }
}

section_facts! {
    /// The kinds of the `symbols` section.
    pub enum SymbolFact in Symbols {
        /// A class symbol.
        Class(ClassData),
        /// A function symbol.
        Function(CallableData),
        /// A method symbol.
        Method(CallableData),
        /// A constant symbol.
        Constant(ValueData),
        /// A type alias symbol.
        TypeAlias(ValueData),
        /// A name binding.
        Binding(ValueData),
        /// An alias symbol.
        Alias(ValueData),
        /// A binding that is set at run time.
        DynamicBinding(ValueData),
        /// A constant with a value that is known statically.
        StaticConstant(ValueData),
        /// A macro symbol.
        Macro(ValueData),
        /// A module-level variable that is not constant (Dart, AD-796).
        Attribute(ValueData),
    }
}

impl Record<SymbolFact> {
    /// Attach binding evidence to a written alias or its re-export.
    pub fn alias_mut(&mut self) -> Option<&mut ValueData> {
        match &mut self.data {
            SymbolFact::Alias(value) | SymbolFact::TypeAlias(value) => Some(value),
            _ => None,
        }
    }

    /// Attach the members that a type checker lists to a class.
    pub fn class_mut(&mut self) -> Option<&mut ClassData> {
        match &mut self.data {
            SymbolFact::Class(class) => Some(class),
            _ => None,
        }
    }

    /// Attach signature evidence only to functions and methods.
    pub fn callable_mut(&mut self) -> Option<&mut CallableData> {
        match &mut self.data {
            SymbolFact::Function(call) | SymbolFact::Method(call) => Some(call),
            _ => None,
        }
    }
}

section_facts! {
    /// The kinds of the `calls` section.
    pub enum CallFact in Calls with CallData {
        /// The calls of one scope.
        Calls,
        /// A call.
        Call,
        /// A call with one proven target.
        ResolvedCall,
        /// A call with a target that is only partly proven.
        PartiallyResolvedCall,
        /// A call with no proven target.
        UnresolvedCall,
    }
}

section_facts! {
    /// The kinds of the `references` section.
    pub enum ReferenceFact in References {
        /// The references of one scope.
        References(ReferenceData),
        /// A reference to a name.
        Reference(ReferenceData),
        /// A reference that reads a value.
        ValueReference(ReferenceData),
        /// A reference to an attribute.
        AttributeReference(ReferenceData),
        /// The role that a source value plays.
        SourceRole(SourceRoleData),
    }
}

section_facts! {
    /// The kinds of the `bindings` section.
    pub enum BindingFact in Bindings {
        /// The bindings of one scope.
        Bindings(BindingData),
        /// A parameter that nothing reads.
        UnusedParameter(UnusedBindingData),
        /// A local name that nothing reads.
        UnusedLocal(UnusedBindingData),
    }
}

section_facts! {
    /// The kinds of the `constructs` section.
    pub enum ConstructFact in Constructs {
        /// A comparison with a string literal.
        StringLiteralCompare(ConstructData),
        /// A broad exception handler.
        BroadExcept(ConstructData),
        /// A call of `getattr`.
        GetattrCall(ConstructData),
        /// A call of `hasattr`.
        HasattrCall(ConstructData),
        /// A call of `setattr`.
        SetattrCall(ConstructData),
        /// A call of `delattr`.
        DelattrCall(ConstructData),
        /// A call of `vars`.
        VarsCall(ConstructData),
        /// A selector on a receiver.
        ConstructSelector(SelectorData),
        /// A numeric operand with its proof.
        NumericOperand(NumericOperandData),
        /// An `assert` statement.
        AssertStatement(PlainConstructData),
        /// A function body that declares no implementation.
        PlaceholderBody(PlaceholderData),
        /// A use of `__dict__`.
        DunderDict(PlainConstructData),
        /// A written form that can hide a site of the construct in its module: the survey does
        /// not record every site there, so the absence of the construct is not proven (#1537).
        UnseenForm(PlainConstructData),
    }
}

section_facts! {
    /// The kinds of the `typing_signals` section.
    pub enum SignalFact in TypingSignals with SignalData {
        /// An `Any` annotation.
        AnyAnnotation,
        /// A dict annotation with `Any` values.
        DictAnyAnnotation,
        /// A callable annotation with `Any`.
        CallableAnyAnnotation,
        /// An `object` annotation.
        ObjectAnnotation,
        /// A call of `cast`.
        CastCall,
        /// A call of `getattr`.
        GetattrCall,
        /// A call of `hasattr`.
        HasattrCall,
        /// A call of `eval`.
        EvalCall,
        /// A call of `exec`.
        ExecCall,
        /// An import whose target is computed at run time.
        DynamicImport,
        /// A `type: ignore` comment.
        TypeIgnore,
        /// A position that crosses a package with no annotation.
        MissingCrossPackageAnnotation,
    }
}

/// A gap of the coverage or of the `unknowns` section.
#[derive(Clone, Debug, PartialEq)]
pub enum GapFact {
    /// A gap of the collection: a file or a part that the collector does not read.
    CollectionGap(GapData),
    /// A gap of the resolution of a source name.
    SourceResolutionGap(GapData),
    /// A dynamic import that the collector cannot follow.
    DynamicImportLimit(GapData),
    /// An access to a private attribute that the collector cannot type.
    PrivateAttributeAccessLimit(GapData),
    /// An analyzer failure. Protocol 9 writes the exception class name as the kind.
    ExceptionGap {
        /// The class name of the failure.
        exception: ExceptionName,
        /// The data of the gap.
        data: GapData,
    },
}

macro_rules! gap_data {
    ($gap:expr) => {
        match $gap {
            GapFact::CollectionGap(data)
            | GapFact::SourceResolutionGap(data)
            | GapFact::DynamicImportLimit(data)
            | GapFact::PrivateAttributeAccessLimit(data)
            | GapFact::ExceptionGap { data, .. } => data,
        }
    };
}

impl Record<GapFact> {
    /// Borrow the site key and gap together so a producer can update the site without changing its identity.
    pub fn gap_site_mut(&mut self) -> (&str, &mut GapData) {
        let site = self
            .evidence_ids
            .first()
            .map_or_else(|| self.id.as_str(), |id| id.as_str());
        (site, gap_data!(&mut self.data))
    }
}

impl GapFact {
    /// The free text that the collector wrote beside the reason, if any (AD-540). It is no part of
    /// the gap key. The name is unique so that no call of it reads as a call of another `data`.
    pub fn collector_message(&self) -> Option<String> {
        self.data().message.clone()
    }

    /// The data of the gap, whatever its kind (AD-546: the baseline key reads it).
    pub fn data(&self) -> &GapData {
        gap_data!(self)
    }
}

impl FactData for GapFact {
    const NAME: &'static str = "GapFact";

    fn kind(&self) -> Kind {
        match self {
            GapFact::CollectionGap(_) => Kind::CollectionGap,
            GapFact::SourceResolutionGap(_) => Kind::SourceResolutionGap,
            GapFact::DynamicImportLimit(_) => Kind::DynamicImportLimit,
            GapFact::PrivateAttributeAccessLimit(_) => Kind::PrivateAttributeAccessLimit,
            GapFact::ExceptionGap { .. } => Kind::ExceptionGap,
        }
    }

    fn wire_kind(&self) -> &str {
        match self {
            GapFact::ExceptionGap { exception, .. } => exception.as_str(),
            other => other.kind().as_str(),
        }
    }

    fn fields(&self) -> Fields<'_> {
        Project::fields(self.data())
    }

    fn serialize_data<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.data().serialize(serializer)
    }

    fn deserialize_data<'de, D: Deserializer<'de>>(
        kind: &str,
        deserializer: D,
    ) -> Result<Self, D::Error> {
        match Kind::parse(kind) {
            Some(Kind::CollectionGap) => {
                Ok(Self::CollectionGap(GapData::deserialize(deserializer)?))
            }
            Some(Kind::SourceResolutionGap) => Ok(Self::SourceResolutionGap(GapData::deserialize(
                deserializer,
            )?)),
            Some(Kind::DynamicImportLimit) => Ok(Self::DynamicImportLimit(GapData::deserialize(
                deserializer,
            )?)),
            Some(Kind::PrivateAttributeAccessLimit) => Ok(Self::PrivateAttributeAccessLimit(
                GapData::deserialize(deserializer)?,
            )),
            _ => match ExceptionName::parse(kind) {
                Some(exception) => {
                    let data = GapData::deserialize(deserializer)?;
                    Ok(Self::ExceptionGap { exception, data })
                }
                None => Err(D::Error::custom(format!(
                    "the kind {kind} is not a gap kind"
                ))),
            },
        }
    }

    fn variants(generator: &mut SchemaGenerator) -> Vec<(Value, Schema)> {
        let data = generator.subschema_for::<GapData>();
        let mut variants: Vec<(Value, Schema)> = [
            Kind::CollectionGap,
            Kind::SourceResolutionGap,
            Kind::DynamicImportLimit,
            Kind::PrivateAttributeAccessLimit,
        ]
        .iter()
        .map(|kind| (json!({"const": kind.as_str()}), data.clone()))
        .collect();
        let names: Vec<&str> = ExceptionName::ALL
            .iter()
            .filter(|name| name.in_v9())
            .map(|name| name.as_str())
            .collect();
        variants.push((json!({"enum": names}), data));
        variants
    }
}

/// One section of a reply: its name and its records.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "name", content = "records", rename_all = "snake_case")]
pub enum Section {
    /// The import records.
    Imports(Vec<Record<ImportFact>>),
    /// The symbol records.
    Symbols(Vec<Record<SymbolFact>>),
    /// The call records.
    Calls(Vec<Record<CallFact>>),
    /// The reference records.
    References(Vec<Record<ReferenceFact>>),
    /// The binding records.
    Bindings(Vec<Record<BindingFact>>),
    /// The construct records.
    Constructs(Vec<Record<ConstructFact>>),
    /// The typing signal records.
    TypingSignals(Vec<Record<SignalFact>>),
    /// The gap records.
    Unknowns(Vec<Record<GapFact>>),
}

impl Section {
    /// Check the value invariants of each record in the section.
    pub fn invariants(&self) -> Result<(), &'static str> {
        match self {
            Section::Imports(records) => records.iter().try_for_each(Record::invariants),
            Section::Symbols(records) => records.iter().try_for_each(Record::invariants),
            Section::Calls(records) => records.iter().try_for_each(Record::invariants),
            Section::References(records) => records.iter().try_for_each(Record::invariants),
            Section::Bindings(records) => records.iter().try_for_each(Record::invariants),
            Section::Constructs(records) => records.iter().try_for_each(Record::invariants),
            Section::TypingSignals(records) => records.iter().try_for_each(Record::invariants),
            Section::Unknowns(records) => records.iter().try_for_each(Record::invariants),
        }
    }

    /// The name of the section.
    pub fn name(&self) -> &'static str {
        match self {
            Section::Imports(_) => "imports",
            Section::Symbols(_) => "symbols",
            Section::Calls(_) => "calls",
            Section::References(_) => "references",
            Section::Bindings(_) => "bindings",
            Section::Constructs(_) => "constructs",
            Section::TypingSignals(_) => "typing_signals",
            Section::Unknowns(_) => "unknowns",
        }
    }
}

impl Section {
    /// The count of records.
    pub fn len(&self) -> usize {
        match self {
            Section::Imports(records) => records.len(),
            Section::Symbols(records) => records.len(),
            Section::Calls(records) => records.len(),
            Section::References(records) => records.len(),
            Section::Bindings(records) => records.len(),
            Section::Constructs(records) => records.len(),
            Section::TypingSignals(records) => records.len(),
            Section::Unknowns(records) => records.len(),
        }
    }

    /// True when the section holds no record.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
#[path = "../tests/unit/sections_tests.rs"]
mod tests;
