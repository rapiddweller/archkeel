// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! archkeel-model, slice 0b of WP6 (AD-363, epic #880).
//!
//! The model is the typed derivation of one run: the components of the contract and, slice by
//! slice, the modules, packages, edges, cycles and coverage observations of the reply. It has
//! the ids, the tables, the components and the evidence for evaluation:
//!
//! - `Reason` and `Unsupported`: a part that no slice has ported answers with its name, never
//!   with an empty result.
//! - Slice S1: the modules and packages of the reply, the one owner of each module, the modules
//!   that a rule source selects, and what the reply proves not seen (`Incomplete`).
//! - Slice S2: the resolved imports with their typed targets, the module and package edges, the
//!   unresolved imports that no gap names, and the settings that the shell sends (`Settings`).
//! - Slice S3: the condensation ranks of the edges, modules and packages, the fan counts with the
//!   macro bodies (`Measure`) and the module and package cycles (`Cycle`). The part
//!   that needs no contract is the `Graph`; a run derives it one time and moves it into the model.
//!
//! - Slice S4: coverage observations. Eval decides whether they cover the scope of each rule.
//!
//! - Slice S5: the import matchers of the direction kinds (`direction.rs`, AD-380): one matcher
//!   per kind serves the violations of the evaluator and the undecided positions of the scope
//!   proof, and the receipt and the dynamic import reach of each direction kind.
//!
//! - Slice S7: scan roots, component cycles and unresolved import pairs (AD-384).
//! - The tree (`tree.rs`, AD-385): one model for each contract of an inside-contract tree, with
//!   its assigned source domain.
//!
//! The model names no language: a rule of the native contract and a test check that.
//!
#![deny(unreachable_pub)]

mod construct_match;
pub use construct_match::matches as construct_matches;
mod constructs;

#[cfg(test)]
mod construct_tests;

#[cfg(test)]
mod construct_replay_tests;

mod published_items;
pub use published_items::PublicItem;

mod closed_path;
mod condensation;
mod coverage;
mod cycles;
mod door_match;
mod door_reach;
pub use direction::item_route_hold;
pub use door_match::{near as nearby_reach_sites, sites_of as reach_sites, TrojanHorse};
pub use door_reach::{Applied, ReachEvidence, TrojanHorseProblem, TrojanHorses};
mod direction_types;
mod edges;
mod gap_class;
mod premises;
mod written_doors;
pub use premises::{kind_word, of_kind_word, premise_words, PremiseKind, UsedPremise};
mod gaps;
mod graph;
mod ids;
mod imports;
mod interface;
pub use interface::{
    interface_crossings, interface_publications, publishes, withheld_cause, withheld_hops,
};
mod measures;
mod model;
pub use measures::{measure_facts, Measures};
mod modules;
mod needs;
pub use needs::{Need, Needs};
mod ownership;
mod reason;
mod reason_key;
pub use reason_key::{gap_kind, stable};
mod scope;
mod settings;
mod sides;
mod symbol_inventory;
mod symbol_sites;
mod symbol_table;
mod symbol_values;
mod symbols;
mod topology;
mod uml;
mod uml_declared;
mod uml_facts;
mod uml_symbols;
mod uml_tree;

pub use coverage::Incomplete;
pub use cycles::Cycle;
pub use direction::unused_allowances;
pub use edges::{Edge, Level};
pub use graph::{DoorInventory, Graph};
pub use ids::{ComponentId, ModuleId};
pub use imports::{FixedRuntimeLoad, Import, Resolved, UnresolvedImport};
pub use model::{Model, UnassignedModule};
pub use modules::Module;
pub use ownership::{claims, in_scope, owner_of};
pub use reason::{AbsentSymbol, Hygiene, Input, Reason, UmlGap, Unsupported};
pub use settings::{Producer, Settings};
pub use symbols::{
    module_id as symbol_module_id, Entity as SymbolEntity, Signature as SymbolSignature, Symbols,
};
pub use uml::UmlTarget;
pub use uml_declared::{UmlDeclared, UmlPart};
pub use uml_facts::UmlFacts;
pub use uml_tree::read_tree as read_uml_tree;

// Slice S4: the scope proof (AD-378).
mod causes;
mod causes_interface;
mod observed;
mod page_boundary;
pub use construct_match::receipt as construct_receipt;
pub use construct_match::word as contract_word;
pub use interface::unresolved_publications;
pub use observed::{Dynamic, Observed, Runtime as RuntimeObservation};
pub use pair_gaps::{PairGap, Pairs};
pub use roots::Roots;
pub use selection::{dependency_sides, layer_components, Selection};

pub use causes::{Cause, Held, Part};
pub use causes_interface::{HeldImport, InterfaceGap, InterfaceHold};
pub use coverage::PairOrigin;
pub use gap_class::{Doubt, Scoped};

// Slice S5: the import matchers of the direction kinds and the sides they share (AD-380).
mod direction;
mod selection;

pub use direction::{
    chains_readable, crossings, dependency_named, forbidden, forbidden_chains, grant_covers, peers,
    port_matches, published_impl, symbol_named,
};
pub use written_doors::unresolved_receipt as unresolved_written_sites;

// Slice S7: the scan roots, the cycle receipts, the component cycles and the rules that each
// pair gap can change (AD-384).
mod component_cycles;
mod pair_gaps;
mod roots;

pub use closed_path::{cycle_path, Link};
pub use component_cycles::{cycles_of_components, ComponentCycle};

pub use gaps::{
    indirect_anchor, CoverageGap, Window, WindowComponent, WindowDiagnosis, WindowOrigin,
};
pub use sides::{shape, Direction, Shape};

// The models of an inside-contract tree (AD-385): one model for each contract of the tree.
mod domain;
/// Models for a contract tree and their observed component relationships.
pub mod tree;

pub use tree::ModelTree;
