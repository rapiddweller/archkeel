// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The contract grammar exposed by the core's rule catalog (AD-1830).

use serde::Serialize;

use crate::model::RuleKind;
use crate::read::{rule_fields, RECORD_FIELDS, RULE_FIELDS};
use crate::rules::{FIELD_GATES, KIND_GATES, PARSERS};
use crate::version::{start, ContractVersion, Feature};

/// One accepted rule form. The evaluator owns its decision and evidence requirements.
#[derive(Serialize)]
pub struct RuleForm {
    /// The word used in the contract's `kind` field.
    pub kind: RuleKind,
    /// The need that the rule serves.
    pub need: &'static str,
    /// Fields that must be present.
    pub required: Vec<&'static str>,
    /// Fields that can be absent.
    pub optional: &'static [&'static str],
    /// First version that accepts the kind.
    pub since: ContractVersion,
}

fn need(kind: RuleKind) -> &'static str {
    use RuleKind as K;
    match kind {
        K::FileSize => "Limit the physical line count of each selected file.",
        K::CallOwner => "Restrict who may call a bound target.",
        K::ForbiddenCallArgument => "Reject a written string at a bound call parameter.",
        K::CatalogArgument => "Restrict an argument to canonical enum catalog entries.",
        K::CatalogUse => "Require a source read of each selected catalog member.",
        K::ForbiddenEffectUnderCondition => "Reject an effect while a declared condition is true.",
        K::ForbiddenDependency => "Reject an import or an import chain across a selected boundary.",
        K::AllowedDependency => "Record a permitted direction without a verdict.",
        K::ForbiddenConstruct => "Reject selected source constructs.",
        K::SourceOwnership => "Retire a source name or restrict its use to a canonical owner.",
        K::ExternalDependencyScope => "Restrict where an external dependency can be imported.",
        K::CompleteAssignment => "Require one owner for each module.",
        K::RootLayout => "Restrict the immediate children of a root.",
        K::CompleteExternalScope => "Reject undeclared external dependencies.",
        K::CompleteRequires => "Require a declared permission for each component dependency.",
        K::LayerOrder => "Require declared dependencies to follow layer order.",
        K::NoComponentCycles => "Reject component or module import cycles.",
        K::InterfaceBoundary => "Require imports to use the declared public interface.",
        K::SiblingIsolation => "Prevent peers from importing each other.",
        K::SymbolPlacement => "Restrict where selected class kinds can be defined.",
        K::BoundaryTypes => "Reject broad containers and unpublished types at a public boundary.",
        K::BoundedNumericOperand => "Require a minimum value for selected modulo operands.",
        K::ProtocolDeclarations => "Require selected declarations to name a canonical protocol.",
        K::UnusedPublic => {
            "Require each selected public name to have a user outside its component."
        }
    }
}

/// The accepted rule forms and their minimum versions, in parser order.
pub fn rule_forms() -> impl Iterator<Item = RuleForm> {
    PARSERS.iter().map(|&(kind, _)| {
        let (required, optional) = rule_fields(kind);
        let since = KIND_GATES
            .iter()
            .find(|(gated, _, _)| *gated == kind)
            .map_or(ContractVersion::V2_1, |(_, feature, _)| start(*feature));
        RuleForm {
            kind,
            need: need(kind),
            required: RECORD_FIELDS
                .into_iter()
                .chain(RULE_FIELDS)
                .chain(required.iter().copied())
                .collect(),
            optional,
            since,
        }
    })
}

/// A field with its first accepted contract version.
#[derive(Serialize)]
pub struct FieldVersion {
    field: &'static str,
    since: ContractVersion,
}

/// The gates that apply wherever a rule field is accepted.
pub fn rule_field_versions() -> impl Iterator<Item = FieldVersion> {
    FIELD_GATES.iter().map(|(field, feature, _)| FieldVersion {
        field,
        since: start(*feature),
    })
}

/// A Class C form or an extension of a form. This neither creates a rule nor approves a premise.
#[derive(Serialize)]
pub struct DeclarationForm {
    id: &'static str,
    path: &'static str,
    need: &'static str,
    since: ContractVersion,
    required: Vec<&'static str>,
    optional: Vec<&'static str>,
}

/// The declarations and extensions that the catalog explains.
pub fn declaration_forms() -> Vec<DeclarationForm> {
    use crate::trojan_horse_reach as reach;

    vec![
        DeclarationForm {
            id: "trojan_horse_reach",
            path: "declarations.trojan_horse_reach[]",
            need: "State the possible loads and changes of a runtime site.",
            since: start(Feature::TrojanHorseReach),
            required: RECORD_FIELDS.into_iter().chain(reach::REQUIRED).collect(),
            optional: reach::OPTIONAL
                .into_iter()
                .chain(crate::window_approval::FIELDS)
                .collect(),
        },
        DeclarationForm {
            id: "premises",
            path: "declarations.premises[]",
            need: "Record a named premise and its provenance.",
            since: start(Feature::Premises),
            required: RECORD_FIELDS
                .into_iter()
                .chain(crate::premises::FIELDS)
                .collect(),
            optional: Vec::new(),
        },
        DeclarationForm {
            id: "public_api",
            path: "declarations.public_api",
            need: "Declare names and types promised to external consumers.",
            since: ContractVersion::V2_1,
            required: Vec::new(),
            optional: vec!["public_api_provenance"],
        },
        DeclarationForm {
            id: "compat",
            path: "declarations.compat[]",
            need: "Declare a permanent or migration compatibility shim.",
            since: ContractVersion::V2_1,
            required: crate::declarations::COMPAT_FIELDS.to_vec(),
            optional: Vec::new(),
        },
        DeclarationForm {
            id: "covers",
            path: "declarations.trojan_horse_reach[].covers",
            need: "State which module prefixes may use the bound name.",
            since: start(Feature::TrojanHorseName),
            required: Vec::new(),
            optional: Vec::new(),
        },
        DeclarationForm {
            id: "user_code",
            path: "declarations.trojan_horse_reach[].user_code",
            need: "Declare a Python evaluation site that runs code outside the product.",
            since: start(Feature::UserCode),
            required: Vec::new(),
            optional: Vec::new(),
        },
        DeclarationForm {
            id: "window_approval",
            path: "declarations.trojan_horse_reach[]",
            need: "Bind an independent approval to one user-code site and its premise.",
            since: start(Feature::WindowApproval),
            required: crate::window_approval::FIELDS
                .into_iter()
                .chain(["user_code", "scope", "statement"])
                .collect(),
            optional: Vec::new(),
        },
        DeclarationForm {
            id: "window_site_approval",
            path: "declarations.window_approvals[]",
            need: "Approve one global that code outside the scan provides under a stated premise.",
            since: start(Feature::WindowApproval),
            required: vec![
                "id",
                "global",
                "kind",
                "premise_id",
                "rationale",
                "authored_by",
                "decided_by",
                "approved_by",
                "entry_digest",
            ],
            optional: Vec::new(),
        },
        DeclarationForm {
            id: "uml",
            path: "declarations.uml",
            need: "Declare a target model that generates comparison rules.",
            since: start(Feature::Uml),
            required: crate::uml::TARGET_REQUIRED.to_vec(),
            optional: crate::uml::TARGET_OPTIONAL.to_vec(),
        },
    ]
}
