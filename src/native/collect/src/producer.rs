// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Select a linked language producer and set its measured scope states.

use crate::config::Config;
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use crate::rustc_facts_preparation::{RustInputs, RustPlan};

use archkeel_facts::envelope::{CollectionState, Facts, Profile, Reply, ScopeStates};
use archkeel_facts::protocol::reply_version;
use archkeel_facts::request::Request;
use archkeel_facts::{CallFact, CommonData, IntoSection};

/// The test features of the linked collectors. A build with one cannot give an accepted reply.
pub(crate) fn test_features() -> &'static [&'static str] {
    [
        archkeel_python_collector::TEST_FEATURES,
        archkeel_dart_collector::TEST_FEATURES,
        archkeel_rust_collector::TEST_FEATURES,
        archkeel_typescript_collector::TEST_FEATURES,
    ]
    .into_iter()
    .find(|features| !features.is_empty())
    .unwrap_or_default()
}

/// A build of a collector with a test feature reads planted faults from the environment
/// (`plant.rs`), so it gives no reply that the core accepts (AD-406, #1099).
pub(crate) fn built(features: &[&str]) -> Result<(), Refusal> {
    match features.first() {
        None => Ok(()),
        Some(feature) => Err(refused(
            "build",
            format!("the linked collector has the test feature {feature}"),
        )),
    }
}

/// Producer-owned preparation, before a collector starts.
#[derive(Default)]
enum TypeScript {
    #[default]
    Verification,
    Exports,
    Index(String),
}

pub(crate) struct Plan {
    rust: Option<RustPlan>,
    typescript: TypeScript,
    excluded: Vec<String>,
}

impl Plan {
    pub(crate) fn new(config: &Config) -> Self {
        Self {
            rust: (config.profile == Profile::Rust).then(RustPlan::new),
            typescript: if config.typescript_declarations {
                TypeScript::Exports
            } else {
                TypeScript::Verification
            },
            excluded: Vec::new(),
        }
    }

    pub(crate) fn code_index(&mut self) {
        if let Some(plan) = &mut self.rust {
            plan.code_index();
        }
    }

    pub(crate) fn typescript_index(&mut self, listing: String) {
        self.typescript = TypeScript::Index(listing);
    }

    pub(crate) fn bind(&mut self, requirements: &[String]) {
        if let Some(plan) = &mut self.rust {
            plan.bind(requirements);
        }
    }

    pub(crate) fn set_excluded(&mut self, excluded: Vec<String>) {
        self.excluded = excluded;
    }

    pub(crate) fn prepare(self, root: &Root, config: &Config) -> Ready {
        Ready {
            rust: self
                .rust
                .map(|plan| plan.prepare(root, &config.roots, config.exclude_test_sources)),
            typescript: self.typescript,
            excluded: self.excluded,
        }
    }
}

/// Inputs prepared by the selected producer, kept opaque to the scan orchestration.
#[derive(Default)]
pub(crate) struct Ready {
    rust: Option<RustInputs>,
    typescript: TypeScript,
    excluded: Vec<String>,
}

impl Ready {
    pub(crate) fn language(
        self,
        profile: Profile,
        request: Request,
        explorer: bool,
    ) -> Result<Reply, String> {
        let (mut reply, producer_windows, source_calls) = self.raw(profile, request, explorer)?;
        let facts = reply.collection_mut();
        let incomplete_windows = facts.mark_ambiguity();
        let source = if facts.coverage.full_scope {
            CollectionState::Complete
        } else {
            CollectionState::Partial
        };
        let files_parsed = usize::try_from(facts.coverage.files_parsed).ok();
        let unread_source = files_parsed != Some(facts.coverage.selected_files.len())
            || facts.coverage.files_read != facts.coverage.files_parsed;
        let windows = windows_state(producer_windows, incomplete_windows, unread_source);
        facts.coverage.scope_states = Some(ScopeStates {
            source,
            windows,
            source_calls,
        });
        Ok(reply)
    }

    pub(crate) fn raw(
        self,
        profile: Profile,
        request: Request,
        explorer: bool,
    ) -> Result<(Reply, Option<CollectionState>, CollectionState), String> {
        request.validate()?;

        let version = reply_version(request.protocol_version);
        let no_navigation = if explorer {
            CollectionState::Unsupported
        } else {
            CollectionState::NotRequested
        };
        match profile {
            Profile::Python => {
                let request = request.python()?;
                let build = &archkeel_python_collector::BUILD;
                archkeel_python_collector::typed_reply_with_navigation(
                    &request,
                    build,
                    explorer,
                    &self.excluded,
                )
                .map(|(reply, navigation)| (reply, Some(CollectionState::Complete), navigation))
            }
            Profile::Dart => archkeel_dart_collector::typed_reply(
                &request.dart()?,
                archkeel_dart_collector::provenance(),
                version,
            )
            .map(|reply| (reply, Some(CollectionState::Complete), no_navigation)),
            Profile::Rust => self
                .rust
                .unwrap_or_default()
                .collect(&request.rust()?, version)
                .map(|(reply, state)| (reply, Some(state), no_navigation)),
            Profile::TypeScript => {
                let request = request.typescript()?;
                let inventory = match &self.typescript {
                    TypeScript::Index(listing) => Some(listing.as_str()),
                    _ => None,
                };
                let index = inventory.is_some();
                let navigation = if index {
                    CollectionState::Partial
                } else {
                    no_navigation
                };
                let reply = archkeel_typescript_collector::typed_reply(
                    &request,
                    archkeel_typescript_collector::provenance(),
                    version,
                    matches!(self.typescript, TypeScript::Exports),
                    inventory,
                    |reply, document, sources| {
                        crate::typescript_index::admit(reply, &document, sources, index)
                    },
                )?;
                Ok((reply, Some(CollectionState::Complete), navigation))
            }
        }
    }
}

fn windows_state(
    producer_windows: Option<CollectionState>,
    incomplete_windows: bool,
    unread_source: bool,
) -> CollectionState {
    match producer_windows {
        Some(
            state @ (CollectionState::NotRequested
            | CollectionState::Unsupported
            | CollectionState::Partial),
        ) => state,
        // Absence of positive completeness evidence must never claim Complete.
        None => CollectionState::Partial,
        Some(CollectionState::Complete) if incomplete_windows || unread_source => {
            CollectionState::Partial
        }
        Some(CollectionState::Complete) => CollectionState::Complete,
    }
}

/// Run the checks that only the collector of the reply profile knows (AD-688).
pub fn check(facts: &Facts) -> Result<(), String> {
    check_at(facts, None)
}

pub(crate) fn check_at(facts: &Facts, snapshot: Option<(&str, bool, bool)>) -> Result<(), String> {
    if (facts.profile != Profile::Python
        && (!facts.http_get_routes.is_empty() || !facts.process_launches.is_empty()))
        || (facts.profile != Profile::TypeScript && !facts.http_gets.is_empty())
    {
        return Err("unregistered connector facts".to_owned());
    }
    if facts.profile != Profile::Rust
        && facts
            .sections
            .iter()
            .filter_map(CallFact::records)
            .flatten()
            .any(|row| row.payload().data().written_target.is_some())
    {
        return Err("unregistered written call target".to_owned());
    }
    match facts.profile {
        Profile::Python => archkeel_python_collector::check(facts),
        Profile::Dart => archkeel_dart_collector::check(facts),
        Profile::Rust => archkeel_rust_collector::check(facts, snapshot),
        Profile::TypeScript => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_producer_windows_never_yields_complete() {
        for (incomplete_windows, unread_source) in
            [(false, false), (true, false), (false, true), (true, true)]
        {
            assert_eq!(
                windows_state(None, incomplete_windows, unread_source),
                CollectionState::Partial
            );
        }
    }

    #[test]
    fn explicit_complete_requires_clean_windows_and_sources() {
        assert_eq!(
            windows_state(Some(CollectionState::Complete), false, false),
            CollectionState::Complete
        );
        assert_eq!(
            windows_state(Some(CollectionState::Complete), true, false),
            CollectionState::Partial
        );
        assert_eq!(
            windows_state(Some(CollectionState::Complete), false, true),
            CollectionState::Partial
        );
        for preserved in [
            CollectionState::NotRequested,
            CollectionState::Unsupported,
            CollectionState::Partial,
        ] {
            assert_eq!(windows_state(Some(preserved), false, false), preserved);
        }
    }
}
