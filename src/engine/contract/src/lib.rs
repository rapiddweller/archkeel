// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! archkeel-contract, slices 0c-1 and 0c-2 of WP6 (AD-359, epic #880).
//!
//! The crate parses the bytes of one architecture contract into typed and closed structures. It
//! accepts and rejects what the Python parser (`ir/codec_contract.py`) accepts and rejects, with
//! the same error kind, and writes the same canonical bytes. It reads no file: the shell sends the
//! bytes. It evaluates nothing, and it does not depend on `archkeel-facts`, so a Target id can
//! never be a source id.
//!
//! It covers the whole grammar of `parse_contract`: components, the rule kinds and the
//! `declarations` object with its UML Target and the checks of `declared_graph`.

#![deny(unreachable_pub)]

#[macro_use]
mod macros;
mod catalog;
pub use catalog::{declaration_forms, rule_forms, DeclarationForm, RuleForm};
mod canonical;
mod construct;
mod contract;
mod declarations;
mod dependency;
mod document;
mod effect;
mod error;
mod limit;
pub use limit::{FileSource, Limit, LimitScope, LocalLimit, Metric, Unit};
pub mod fixed_runtime_load;
mod graph;
mod graph_check;
mod graph_link;
mod json;
mod model;
mod model_constructs;
mod model_declarations;
mod model_uml;
mod names;
mod node;
mod node6;
mod node6_declarations;
mod node6_grants;
mod node6_names;
mod node6_parse;
mod node6_parts;
mod node6_projection;
mod node6_references;
mod node6_rules;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "S3 calls the schema when Core reports the grammar"
    )
)]
mod node6_schema;
mod node6_semantic;
mod node6_signatures;
pub use node6_declarations::{
    DeclaredConstant, DeclaredField, DeclaredTypeKind, DeclaredTypeSpec, DeclaredVariant, MemberUse,
};
pub use node6_parse::NODE6_SCHEMA;
pub use node6_projection::SIGNATURE_CAPABILITY;
pub use node6_semantic::Hold;
pub use node6_signatures::{DeclaredParameter, DeclaredSignature, DeclaredType};
#[cfg(test)]
mod node6_tests;
mod node_parse;
mod node_schema;
mod node_uml;
#[cfg(test)]
mod node_uml_tests;
mod node_write;
#[cfg(test)]
mod scoped_limit_tests;
mod writer;
pub use writer::{edit_contract, tree_revision, ContractStore, Receipt, WriteError, WriteFailure};
mod paths;
pub mod policy;
mod premises;
mod read;
mod removed;
mod rule;
mod rules;
mod scan_scope;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
pub use scan_scope::ScanScope;
mod structure;
mod trojan_horse_reach;
mod uml;
mod uml_merge;
mod unused_public;
/// The typed declaration of a reviewed set of runtime windows.
pub mod window_patterns;
mod words;

pub use document::{declared_premise_id, requests_observations, Contract};
pub use effect::{ContractMode, RuleEffect};
#[cfg(test)]
pub(crate) use error::{ErrorKind, ParseError};
pub use graph::uml_target_id;
pub use graph_link::bare_reference;
pub use model::{
    CompleteRequires, Component, ComponentLabel, CycleLevel, DecidedBy, ExternalDependencyScope,
    ForbiddenDependency, InterfaceBoundary, ItemId, LayerOrder, Lifecycle, NoComponentCycles,
    Package, Requirement, RootLayout, RuleKind, Selector, SelectorMatch, SiblingIsolation,
    SignatureConformity, SourceRule, TargetKind,
};
pub use model_constructs::{ConstructKind, ConstructSelector, ForbiddenConstruct};
pub use model_uml::{
    CompletenessMode, Entity, EntityKind, ModifierKind, ParameterKind, PresenceKind, Relationship,
    RelationshipKind, ResolutionKind, Signature, Target, TargetScope, VisibilityBasis,
    VisibilityKind,
};
pub use premises::{premise_word, PremiseName};
pub use rule::{head_of, is_binding, kind_of, rule_components, Rule};
pub use trojan_horse_reach::TrojanHorseReach;
pub use uml_merge::merge_targets;
pub use unused_public::{PublicItemKind, UnusedPublic};
