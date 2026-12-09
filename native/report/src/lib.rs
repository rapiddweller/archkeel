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
//! use archkeel_model::ModelTree;
//! use archkeel_eval::Evaluated;
//! use archkeel_report::{render_ruling, Named, Ruling};
//! fn ruling(models: Option<&ModelTree>, evaluated: Evaluated<'_>) -> Option<Ruling> {
//!     render_ruling(models, Named::default(), evaluated, false).ok().map(|(ruling, _)| ruling)
//! }
//! ```
//!
//! R5. A ruling from a bare decision: `render_ruling` takes the results of eval (E0308).
//!
//! ```compile_fail,E0308
//! use archkeel_eval::Decision;
//! use archkeel_report::{render_ruling, Named, Ruling};
//! fn ruling(pass: Decision) -> Option<Ruling> {
//!     render_ruling(None, Named::default(), pass, false).ok().map(|(ruling, _)| ruling)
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
//! R8. A caller cannot construct a report mark (E0603).
//!
//! ```compile_fail,E0603
//! fn decided(run: archkeel_eval::RunOutcome) -> archkeel_report::report::Decided {
//!     archkeel_report::report::Decided { run, rules: Vec::new() }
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
mod construct_replay_tests;

mod assumed;
mod build_error;
mod edge_links;
mod engine_frame;
mod explorer;
mod head;
mod kind;
mod report;
mod requested_sections;
mod rule_publication;
mod ruling;
mod run_scope;
mod sections;
mod status;
mod topology;
mod topology_declared;
mod topology_projection;
mod verification;
pub use verification::Verification;
mod violation_detail;
mod why;

#[cfg(test)]
pub(crate) use build_error::BuildError;
pub use engine_frame::EngineFrame;
#[cfg(test)]
pub(crate) use engine_frame::FrameError;
pub use explorer::{explorer_parts, ExplorerPart, ObservedFile};
#[cfg(test)]
pub(crate) use head::RuleVerdict;
#[cfg(test)]
pub(crate) use head::Status;
pub use requested_sections::Section;
pub use ruling::{
    render_ruling, Explain, IndirectReport, Named, RulePublication, RuleReasons, Ruling,
};
pub use run_scope::RunScope;
pub use sections::{answer_sections, split_sections, SectionAnswer};
#[cfg(test)]
pub(crate) use status::Unexplained;
pub use topology_projection::{project_topology, Topology};

#[cfg(test)]
mod run_tests;
