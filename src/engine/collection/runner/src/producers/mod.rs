// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Select a linked language producer and set its measured scope states.

use crate::cargo_metadata::CargoMetadata;
use crate::config::Config;
use crate::entry_points::Reader;
use crate::layouts::DetectedProject;
use crate::observations::{no_navigation, ClaimFailure, Observations, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use crate::rustc_facts_preparation::{RustInputs, RustPlan};
use typescript::ModeState;

use archkeel_facts::data::{RuntimeSite, RuntimeSiteKind};
use archkeel_facts::envelope::CollectorFailure;
use archkeel_facts::envelope::{CollectionState, Facts, Profile, Reply};
use archkeel_facts::page_load::PageLoadTarget;
use archkeel_facts::protocol::{reply_version, Version};
use archkeel_facts::request::{
    JavaSettings, KotlinSettings, PythonPhase, PythonSettings, Request, Resolver, RustSettings,
    TypeScriptSettings,
};
use archkeel_facts::{CallFact, CommonData, IntoSection, Section};

pub(crate) const DEFAULT_PROFILE: Profile = Profile::Python;

pub(crate) struct Registration {
    pub(crate) manifests: &'static [&'static str],
    pub(crate) priority: u8,
    pub(crate) entries: Option<Reader>,
    pub(crate) tests: bool,
}

trait Producer {
    const MANIFESTS: &'static [&'static str] = &[];
    const PRIORITY: u8 = 255;
    const ENTRIES: Option<Reader> = None;
    const TESTS: bool = false;
    const FEATURES: &'static [&'static str] = &[];
    const ROUTES: bool = false;
    const HTTP_GETS: bool = false;
    const WRITTEN_TARGETS: bool = false;
    fn registration() -> Registration {
        Registration {
            manifests: Self::MANIFESTS,
            priority: Self::PRIORITY,
            entries: Self::ENTRIES,
            tests: Self::TESTS,
        }
    }
    fn detect(
        _: &Root,
        _: &mut CargoMetadata,
        _: &str,
        _: &str,
        _: bool,
    ) -> Result<Option<DetectedProject>, Refusal> {
        Ok(None)
    }
    fn plan(_: &Config) -> Plan {
        Plan::default()
    }
    fn configure(config: &Config) -> Resolver;
    fn version(config: &Config) -> Version {
        if config.exclude_test_sources {
            Version::V18
        } else {
            Version::V17
        }
    }
    fn collect(inputs: Ready, request: Request, explorer: bool) -> Production;
    fn check(facts: &Facts, scanned: Option<(&str, bool, bool)>) -> Result<(), String>;
    fn bind(root: &Root, reply: &Reply) -> Result<(), String>;
    fn is_test(_: &str) -> bool {
        false
    }
    fn keep_listing(_: &mut Plan, _: String) {}
    fn code_index(_: &mut Resolver, _: Vec<String>) {}
}

// Expand every operation to a direct call on a concrete type. No function pointers.
macro_rules! languages {
 ($($module:ident: $name:ident,)+) => {
 $(pub(crate) mod $module;)+
 macro_rules! dispatch {
    ($profile:expr, $operation:ident $args:tt) => {
        match $profile {$(Profile::$name => $module::$name::$operation $args,)+}
    };
    ($profile:expr, $field:ident) => {
        match $profile {$(Profile::$name => $module::$name::$field,)+}
    };
 }
 pub(crate) fn test_features()->&'static [&'static str]{
    [$($module::$name::FEATURES,)+].into_iter().find(|features| !features.is_empty()).unwrap_or_default()
 }
 };
}
languages! {
    python: Python,
    dart: Dart,
    rust: Rust,
    typescript: TypeScript,
    java: Java,
    kotlin: Kotlin,
}

pub(crate) fn registered(profile: Profile) -> Registration {
    dispatch!(profile, registration())
}
pub(crate) fn detect(
    profile: Profile,
    root: &Root,
    cargo: &mut CargoMetadata,
    dir: &str,
    path: &str,
    discovery: bool,
) -> Result<Option<DetectedProject>, Refusal> {
    dispatch!(profile, detect(root, cargo, dir, path, discovery))
}
pub(crate) fn configure(config: &Config) -> (Version, Resolver) {
    (
        dispatch!(config.profile, version(config)),
        dispatch!(config.profile, configure(config)),
    )
}
pub(crate) fn is_test(profile: Profile, file: &str) -> bool {
    dispatch!(profile, is_test(file))
}
pub(crate) fn keep_listing(profile: Profile, plan: &mut Plan, listing: String) {
    dispatch!(profile, keep_listing(plan, listing))
}
pub(crate) fn bind(profile: Profile, root: &Root, reply: &Reply) -> Result<(), Refusal> {
    dispatch!(profile, bind(root, reply)).map_err(|why| refused("collector", why))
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

pub(crate) type Plan = Inputs<RustPlan>;
pub(crate) type Ready = Inputs<RustInputs>;

pub(crate) struct Inputs<R> {
    compiler: Option<R>,
    mode: ModeState,
    excluded: Vec<String>,
    pub(crate) manifest: Option<String>,
}

impl<R> Default for Inputs<R> {
    fn default() -> Self {
        Self {
            compiler: None,
            mode: ModeState::default(),
            excluded: Vec::new(),
            manifest: None,
        }
    }
}
impl Plan {
    pub(crate) fn new(config: &Config) -> Self {
        dispatch!(config.profile, plan(config))
    }

    pub(crate) fn code_index(
        &mut self,
        profile: Profile,
        resolver: &mut Resolver,
        sources: Vec<String>,
    ) {
        dispatch!(profile, code_index(resolver, sources));
        if let Some(plan) = &mut self.compiler {
            plan.code_index();
        }
    }

    pub(crate) fn disable_rustc_facts(&mut self) {
        if let Some(plan) = &mut self.compiler {
            plan.disable_rustc_facts();
        }
    }

    pub(crate) fn set_excluded(&mut self, excluded: Vec<String>) {
        self.excluded = excluded;
    }

    pub(crate) fn prepare(self, root: &Root, config: &Config, request: &mut Request) -> Ready {
        let compiler = self
            .compiler
            .map(|plan| plan.prepare(root, config, &self.excluded, request));
        Ready {
            compiler,
            mode: self.mode,
            excluded: self.excluded,
            manifest: self.manifest,
        }
    }
}

impl Ready {
    pub(crate) fn collect(
        self,
        profile: Profile,
        request: Request,
        explorer: bool,
    ) -> Result<Reply, CollectorFailure> {
        let mut observations = self.raw(profile, request, explorer)?;
        let incomplete = mark_ambiguity(observations.reply.collection_mut());
        Ok(observations.finish(incomplete))
    }

    pub(crate) fn raw(self, profile: Profile, request: Request, explorer: bool) -> Production {
        request.validate()?;
        let result = dispatch!(profile, collect(self, request, explorer))?;
        ensure_profile(profile, result.reply.facts.profile)?;
        Ok(result)
    }
}
fn ensure_profile(expected: Profile, actual: Profile) -> Result<(), CollectorFailure> {
    if expected != actual {
        return Err("the collector replied for another profile"
            .to_owned()
            .into());
    }
    Ok(())
}

pub(crate) fn check_live(
    facts: &Facts,
    receipt: &Request,
    exclude_tests: bool,
) -> Result<(), ClaimFailure> {
    let index = matches!(&receipt.resolver, Resolver::Rust(settings) if settings.code_index);
    check_at(facts, Some((&receipt.source.root, exclude_tests, index)))
}

/// Run the checks that only the collector of the reply profile knows (AD-688).
pub fn check(facts: &Facts) -> Result<(), String> {
    check_at(facts, None).map_err(|why| why.to_string())
}

pub(crate) fn check_at(
    facts: &Facts,
    scanned: Option<(&str, bool, bool)>,
) -> Result<(), ClaimFailure> {
    if (!dispatch!(facts.profile, ROUTES)
        && (!facts.http_get_routes.is_empty() || !facts.process_launches.is_empty()))
        || (!dispatch!(facts.profile, HTTP_GETS) && !facts.http_gets.is_empty())
    {
        return Err(ClaimFailure::UnregisteredConnector);
    }
    if !dispatch!(facts.profile, WRITTEN_TARGETS)
        && facts
            .sections
            .iter()
            .filter_map(CallFact::records)
            .flatten()
            .any(|row| row.payload().data().written_target.is_some())
    {
        return Err(ClaimFailure::UnregisteredWrittenTarget);
    }
    dispatch!(facts.profile, check(facts, scanned)).map_err(|reason| ClaimFailure::Producer {
        profile: facts.profile,
        reason,
    })
}

fn mark_ambiguity(facts: &mut Facts) -> bool {
    let gaps = facts
        .coverage
        .gaps
        .iter_mut()
        .chain(facts.sections.iter_mut().flat_map(|section| match section {
            Section::Unknowns(gaps) => gaps.as_mut_slice(),
            _ => &mut [],
        }));
    let mut incomplete = false;
    RuntimeSite::mark_copies(gaps.filter_map(|gap| {
        let (site, data) = gap.gap_site_mut();
        incomplete |= data.window_inventory_incomplete;
        Some((site, data.runtime_site_kind?, data.runtime_site.as_mut()?))
    }));
    let page_writes = facts.page_loads.iter_mut().flatten().flat_map(|load| {
        let writes = match &mut load.target {
            PageLoadTarget::File { outside_writes, .. } => outside_writes.as_mut_slice(),
            PageLoadTarget::Inline { writes } => writes.as_mut_slice(),
            PageLoadTarget::Unresolved(_) => {
                incomplete = true;
                &mut []
            }
        };
        incomplete |= writes.iter().any(|write| write.site.is_none());
        writes
    });
    RuntimeSite::mark_copies(page_writes.filter_map(|write| {
        Some((
            write.id.as_str(),
            RuntimeSiteKind::TypescriptOutsideScript,
            write.site.as_mut()?,
        ))
    }));
    incomplete
}

#[cfg(test)]
#[path = "../../tests/unit/producer_tests.rs"]
mod tests;
