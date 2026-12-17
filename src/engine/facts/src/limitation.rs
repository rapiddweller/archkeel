// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A limitation: what a producer could not state, kept as evidence (AD-4412).
//!
//! A limitation is an observation about the reach of the evidence. It is not a verdict and not a
//! coverage gap. Eval never reads it, so it cannot change a decision. A summary text derives from
//! the list of limitations and never replaces it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ids::EvidenceId;

/// What the TypeScript collector could not state.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum TypescriptCause {
    /// The project compiler reports an input problem, such as an unsupported option.
    CompilerInput,
    /// The project compiler reports one diagnostic.
    Diagnostic,
    /// An exported name has no declaration to read.
    ExportWithoutDeclaration,
    /// An `export *` is not read.
    ExportStarNotRead,
    /// An alias of an overloaded function does not carry the other signatures.
    AliasOverloadsNotCarried,
    /// The compiler cannot give the return type.
    ReturnTypeUnresolved,
    /// A parameter has no written type.
    ParameterTypeNotWritten,
}

impl TypescriptCause {
    /// The name of the cause on the wire.
    pub fn name(self) -> &'static str {
        match self {
            Self::CompilerInput => "compiler_input",
            Self::Diagnostic => "diagnostic",
            Self::ExportWithoutDeclaration => "export_without_declaration",
            Self::ExportStarNotRead => "export_star_not_read",
            Self::AliasOverloadsNotCarried => "alias_overloads_not_carried",
            Self::ReturnTypeUnresolved => "return_type_unresolved",
            Self::ParameterTypeNotWritten => "parameter_type_not_written",
        }
    }
}

/// The cause of a limitation. Each producer has its own closed vocabulary.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(tag = "producer", content = "cause", rename_all = "snake_case")]
pub enum Cause {
    /// The TypeScript collector.
    Typescript(TypescriptCause),
}

impl Cause {
    /// The name of the producer.
    pub fn producer(self) -> &'static str {
        match self {
            Self::Typescript(_) => "typescript",
        }
    }

    /// The name of the cause in the vocabulary of the producer.
    pub fn name(self) -> &'static str {
        match self {
            Self::Typescript(cause) => cause.name(),
        }
    }
}

/// One thing that a producer could not state, with its place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Limitation {
    /// The version of the producer that stated it.
    pub producer_version: String,
    /// The producer and the cause.
    #[serde(flatten)]
    pub cause: Cause,
    /// The reason, as the producer words it.
    pub reason: String,
    /// The code that the producer gives the case, such as a compiler diagnostic code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// The file, relative to the root, when the limitation has a place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The line of the place, counted from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<i64>,
    /// The column of the place, as the evidence records of the producer count it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<i64>,
    /// The evidence records that show the place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_ids: Vec<EvidenceId>,
}
