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
pub use catalog::{
    declaration_forms, rule_field_versions, rule_forms, DeclarationForm, FieldVersion, RuleForm,
};
mod budgets;
mod canonical;
mod component;
mod construct;
mod contract;
mod declarations;
mod dependency;
mod document;
mod error;
mod file_size;
pub use file_size::{FileSize, FileSource};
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
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "S2a and S3 of this change call the marker-6 reader"
    )
)]
mod node6;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "S2a and S3 of this change call the marker-6 reader"
    )
)]
mod node6_names;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "S2a and S3 of this change call the marker-6 reader"
    )
)]
mod node6_parse;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "S2a and S3 of this change call the marker-6 reader"
    )
)]
mod node6_rules;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "S2a and S3 of this change call the marker-6 reader"
    )
)]
mod node6_schema;
#[cfg(test)]
mod node6_tests;
mod node_parse;
#[cfg(test)]
mod node_read_tests;
mod node_schema;
#[cfg(test)]
mod node_tests;
mod node_uml;
#[cfg(test)]
mod node_uml_tests;
mod node_write;
mod paths;
pub mod policy;
mod premises;
mod read;
mod rule;
mod rules;
mod scan_scope;
pub use scan_scope::ScanScope;
mod structure;
mod trojan_horse_reach;
mod uml;
mod uml_merge;
mod unused_public;
mod version;
/// The typed declaration of a reviewed set of runtime windows.
pub mod window_patterns;
mod words;

pub use canonical::canonical_bytes;
#[cfg(test)]
pub(crate) use canonical::canonical_digest;
pub use contract::parse;
#[cfg(feature = "test-parse-count")]
pub use contract::parse_count;
pub use document::{declared_premise_id, declared_premises, Contract, ParsedContract};
pub use error::{ErrorKind, ParseError};
pub use graph::uml_target_id;
pub use graph_link::bare_reference;
pub use model::{
    CompleteRequires, Component, ComponentLabel, CycleLevel, DecidedBy, ExternalDependencyScope,
    ForbiddenDependency, InterfaceBoundary, ItemId, LayerOrder, Lifecycle, NoComponentCycles,
    Package, RootLayout, RuleKind, Selector, SelectorMatch, SiblingIsolation, SourceRule,
    TargetKind,
};
pub use model_constructs::{ConstructKind, ConstructSelector, ForbiddenConstruct};
pub use model_declarations::BudgetName;
pub use model_uml::{
    CompletenessMode, Entity, EntityKind, ModifierKind, ParameterKind, PresenceKind, Relationship,
    RelationshipKind, ResolutionKind, Signature, Target, TargetScope, VisibilityBasis,
    VisibilityKind,
};
pub use node::{
    FieldPresence, Node, NodeField, NodeObject, NodePresence, ProjectionStatus,
    RequirementPresence, NODE_FIELDS, NODE_SCHEMA,
};
pub use node_parse::parse_node;
pub use node_write::serialize_node;
pub use premises::{assumption_words, premise_word, PremiseName, PREMISE_NAMES};
pub use rule::{head_of, kind_of, rule_components, Rule};
pub use trojan_horse_reach::TrojanHorseReach;
pub use uml_merge::merge_targets;
pub use unused_public::{PublicItemKind, UnusedPublic};
pub use version::ContractVersion;
