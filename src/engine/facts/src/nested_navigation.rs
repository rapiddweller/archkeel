// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Source navigation call-candidate records nested in facts.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ids::{EvidenceId, FactId};

/// A written callee and its matching declaration. These locations provide source navigation only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceCallCandidate {
    /// Module containing the call.
    pub source_module: String,
    /// Module containing the declaration.
    pub target_module: String,
    /// Qualified declaration name.
    pub target: String,
    /// Written callee.
    pub expression: String,
    /// Location of the callee at this call site.
    pub call_evidence: EvidenceId,
    /// Location of the name in the class or function definition.
    pub declaration_evidence: EvidenceId,
    /// The observed call record at the written site.
    pub call_id: FactId,
    /// The declaration record chosen by the producer.
    pub declaration_id: FactId,
    /// The producer's binding witness. This does not claim a runtime callee.
    pub binding: NavigationBinding,
    /// An archive cannot carry the linked producer's authority.
    #[serde(default)]
    #[schemars(!default)]
    pub trust: NavigationTrust,
}

/// Whether the producer accompanies this source navigation observation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NavigationTrust {
    /// An archive has no linked producer.
    #[default]
    Unverified,
    /// The in-process producer checked the binding.
    Linked,
}

/// The producer's measured binding, not a runtime-callee claim.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NavigationBinding {
    /// A declaration in the caller's module scope.
    Module,
    /// A resolved import binds the written name or attribute.
    Import {
        /// The observed import record.
        import_id: FactId,
    },
    /// A named import or attribute reaches one literal star export.
    StarExport {
        /// The observed access in the caller.
        import_id: FactId,
        /// The exporting module's star import.
        export_id: FactId,
    },
    /// A method access immediately follows a unique construction.
    Constructed {
        /// Call site of the constructor in the same function.
        constructor_id: FactId,
        /// Class named by that constructor.
        class_id: FactId,
    },
    /// The call reads a method of its containing class.
    Receiver {
        /// The class declaration of the caller and target method.
        class_id: FactId,
    },
    /// A written name selects the target (AD-4465): the written type of the receiver variable, a
    /// written supertype, a single static import or the type itself. Navigation only.
    WrittenName {
        /// The site of the written name that selects the target.
        evidence: EvidenceId,
    },
    /// An embedded language analyzer resolved the written name (AD-4412). Navigation only.
    Analyzer {
        /// The analyzer and its pinned version, for example `rust-analyzer 0.0.372`.
        producer: String,
    },
}
