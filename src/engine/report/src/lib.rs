// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The engine ruling and frame of ArchKeel (AD-388).
//!
//! The ruling carries eval's decisions and builds the engine frame.
//! A PASS needs the model and the run proof. The HTML page presents the same frame.
//!
//! # The barrier of the engine frame (AD-388)
//!
//! The core passes the results of evaluation to `render_ruling`. A run outcome can come only
//! from eval. The twin that compiles:
//!
//! ```
//! use archkeel_model::Model;
//! use archkeel_eval::Evaluated;
//! use archkeel_report::{render_ruling, Named, Ruling};
//! fn ruling(model: Option<&Model>, evaluated: &Evaluated<'_>) -> Option<Ruling> {
//!     render_ruling(model, Named::default(), evaluated, false).ok().map(|(ruling, _)| ruling)
//! }
//! ```
//!
//! R5. A ruling from a bare result: `render_ruling` takes the results of eval (E0308).
//!
//! ```compile_fail,E0308
//! use archkeel_eval::RuleResult;
//! use archkeel_report::{render_ruling, Named, Ruling};
//! fn ruling(result: &RuleResult) -> Option<Ruling> {
//!     render_ruling(None, Named::default(), result, false).ok().map(|(ruling, _)| ruling)
//! }
//! ```
//!
//! R7. A hand-made status: the fields of a ruling are private (E0451).
//!
//! ```compile_fail,E0451
//! use archkeel_eval::Conformity as Status;
//! use archkeel_report::Ruling;
//! fn ruling(previous: Ruling) -> Ruling {
//!     Ruling { status: Status::Pass, ..previous }
//! }
//! ```
//!
//! R8. A caller cannot construct an internal publication record (E0603).
//!
//! ```compile_fail,E0603
//! fn pub_row() -> archkeel_report::rule_publication::RulePublication {
//!     archkeel_report::rule_publication::RulePublication::default()
//! }
//! ```
//!
//! R9. A gap of the core that holds a verdict: `Named` has no verdict field (E0560).
//!
//! ```compile_fail,E0560
//! use archkeel_eval::Conformity as Status;
//! use archkeel_report::Named;
//! fn named() -> Named { Named { status: Status::Pass, ..Named::default() } }
//! ```
//!
//! R10. A status changed after rendering: a ruling has no setter (E0599).
//!
//! ```compile_fail,E0599
//! use archkeel_eval::Conformity as Status;
//! use archkeel_report::Ruling;
//! fn pass(ruling: Ruling) -> Ruling { ruling.with_status(Status::Pass) }
//! ```
//!
//! R11. A caller cannot forge an `EngineFrame`: its field is private (E0451).
//!
//! ```compile_fail,E0451
//! fn frame() -> archkeel_report::EngineFrame {
//!     archkeel_report::EngineFrame {
//!         document: serde_json::Map::new(),
//!     }
//! }
//! ```

#![deny(unreachable_pub)]

mod construct;

#[cfg(test)]
#[path = "../tests/unit/construct_replay_tests.rs"]
mod construct_replay_tests;

mod assumed;
mod base_store;
mod build_error;
mod code_store;
mod edge_links;
mod engine_frame;
mod explorer;
mod head;
mod kind;
mod limit_reading;
mod location;
mod requested_sections;
mod rule_publication;
mod ruling;
#[path = "run/scope.rs"]
mod run_scope;
mod sections;
mod status;
mod topology;
mod verification;
pub use verification::Verification;
#[path = "violation/mod.rs"]
mod violation_detail;
mod why;

pub use base_store::{
    prepare_discovery_base_store, prepare_target_store, BaseStoreContext, ContractComponentInfo,
    DiscoveryStoreContext, TargetStoreContext,
};
pub use code_store::{
    collect_definition_body_spans, prepare_code_store, CodePartInput, CodeProjectGap,
    CodeStoreContext, DefinitionBodyTarget,
};

/// Project a Verification [`EngineFrame`] into typed Base-layer SQLite rows.
///
/// Produces the slimmed Base schema (`element`, `relation`, `location`, `source_file`,
/// `system_map_edge`, verification, window, premise, coverage, and gap tables) from `EngineFrame`
/// and `BaseStoreContext` without writing a raw `frame` table.
pub fn prepare_base_store(
    frame: &EngineFrame,
    context: &BaseStoreContext,
    explorer: &[ExplorerPart],
    locations: &std::collections::BTreeMap<String, Location>,
) -> Result<archkeel_store::BaseTables, String> {
    base_store::build_verification_tables(frame.document(), context, explorer, locations)
}
pub use build_error::BuildError;
pub use engine_frame::EngineFrame;
#[cfg(test)]
pub(crate) use engine_frame::FrameError;
pub use explorer::{explorer_parts, ExplorerPart, ObservedFile};
#[cfg(test)]
pub(crate) use head::Status;
pub use location::{recorded_locations, Location};
pub use requested_sections::Section;
pub use ruling::{render_ruling, Explain, Named, RuleReasons, Ruling};
pub use sections::{answer_sections, split_sections, SectionAnswer};
pub use status::Unexplained;
pub use topology::{project_topology, Topology};

#[cfg(test)]
#[path = "../tests/unit/run/tests.rs"]
mod run_tests;
