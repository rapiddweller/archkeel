// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Static dispatch for linked language producers.
mod dart;
pub(crate) mod declared;
pub(crate) mod interface;
#[path = "rust/inventory.rs"]
pub(crate) mod inventory;
mod java;
mod kotlin;
pub(crate) mod project_files;
mod python;
mod rust;
pub(crate) mod settings;
mod typescript;
#[cfg(feature = "oracle")]
pub use rust::oracle_encoded_reply;

use crate::config::Config;
use crate::observations::{ClaimFailure, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use archkeel_facts::data::{RuntimeSite, RuntimeSiteKind};
use archkeel_facts::envelope::{CollectorFailure, Facts, Profile, Reply};
use archkeel_facts::page_load::PageLoadTarget;
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{Request, Resolver};
use archkeel_facts::{CallFact, CommonData, IntoSection, Section};
use interface::{DetectedProject, DetectionInput};
use interface::{Files, Producer, Registration};
pub(crate) use interface::{Scan, ScannedFile};

pub use interface::Evidence;
use interface::{Prepare, Scope};

use archkeel_facts::language::Language;
use interface::{Contribution, Permissions};
use std::collections::BTreeMap;

type Detector =
    Box<dyn FnMut(&Root, DetectionInput<'_>) -> Result<Option<DetectedProject>, Refusal>>;
type Entries = fn(
    &Root,
    Option<&str>,
    &[ScannedFile<'_>],
    Option<&Resolver>,
) -> Option<archkeel_facts::data::entry_points::EntryPoints>;

/// Only function pointers are shared. Each scan owns detection and preparation state.
struct Linked {
    evidence: &'static [Evidence],
    features: &'static [&'static str],
    registration: fn() -> Registration,
    permissions: fn() -> Permissions,
    detector: fn() -> Detector,
    entry_points: Entries,
    configure: fn(&Config) -> (Version, Resolver),
    toolchain: fn(&Scope<'_>) -> Result<Option<Contribution>, Refusal>,
    is_test: fn(&str) -> bool,
    code_index: fn(&mut Resolver, Vec<String>, CodeIndex),
    prepare: fn(Plan, &Root, &Config, &mut Request) -> Result<Ready, Refusal>,
    check: fn(&Facts, Option<Scan<'_>>) -> Result<(), ClaimFailure>,
    bind: fn(&Root, &Reply) -> Result<(), Refusal>,
    #[cfg(test)]
    for_test: fn(&Request) -> Ready,
}

impl Linked {
    const fn of<P: Producer>() -> Self {
        Self {
            evidence: P::EVIDENCE,
            features: P::FEATURES,
            registration: P::registration,
            permissions: P::permissions,
            detector: || {
                let mut state = P::Detection::default();
                Box::new(move |root, input| P::detect(root, &mut state, input))
            },
            entry_points: P::entry_points,
            configure: |config| (P::version(config), P::configure(config)),
            toolchain: P::toolchain,
            is_test: P::is_test,
            code_index: P::code_index,
            prepare: |plan, root, config, receipt| {
                let state = P::Prepared::prepare(plan, root, config, receipt)?;
                Ok(Ready::new::<P>(state))
            },
            check: P::check,
            bind: P::bind,
            #[cfg(test)]
            for_test: |request| Ready::new::<P>(P::Prepared::for_test(request)),
        }
    }
}

fn linked(language: Language) -> &'static Linked {
    match language {
        Language::Python => const { &Linked::of::<python::Python>() },
        Language::Dart => const { &Linked::of::<dart::Dart>() },
        Language::TypeScript => const { &Linked::of::<typescript::TypeScript>() },
        Language::Rust => const { &Linked::of::<rust::Rust>() },
        Language::Java => const { &Linked::of::<java::Java>() },
        Language::Kotlin => const { &Linked::of::<kotlin::Kotlin>() },
    }
}

#[derive(Default)]
pub(crate) struct Detection(BTreeMap<Profile, Detector>);

pub(crate) fn detect(
    profile: Profile,
    root: &Root,
    state: &mut Detection,
    input: DetectionInput<'_>,
) -> Result<Option<DetectedProject>, Refusal> {
    let detect = state
        .0
        .entry(profile)
        .or_insert_with(linked(profile.language()).detector);
    detect(root, input)
}

pub(crate) struct Ready(Box<dyn FnOnce(Request, bool) -> Production + Send>);

impl Ready {
    fn new<P: Producer>(state: P::Prepared) -> Self {
        Self(Box::new(move |request, explorer| {
            P::collect(state, request, explorer)
        }))
    }

    #[cfg(test)]
    pub(crate) fn for_test(profile: Profile, request: &Request) -> Self {
        (linked(profile.language()).for_test)(request)
    }
}

impl Plan {
    pub(crate) fn prepare(
        self,
        root: &Root,
        config: &Config,
        receipt: &mut Request,
    ) -> Result<Ready, Refusal> {
        (linked(config.profile.language()).prepare)(self, root, config, receipt)
    }
}

pub use interface::{CodeIndex, ToolchainIdentity};
pub use rust::run_collection_command;

/// Evidence the selected language can provide before collection.
pub fn evidence(language: Language) -> &'static [Evidence] {
    linked(language).evidence
}

/// Finalize file evidence and collect tool inputs once per selected producer.
pub fn scope_toolchain_identity<'a>(
    parts: impl Iterator<Item = &'a settings::PartPolicy>,
    inventory: &mut crate::source_inventory::SourceInventory,
    index: CodeIndex,
) -> Result<ToolchainIdentity, Refusal> {
    let scope = Scope { inventory, index };
    let mut contributions = std::collections::BTreeMap::new();
    let mut seen = Vec::new();
    for part in parts {
        let profile = part.profile;
        if seen.contains(&profile) {
            continue;
        }
        seen.push(profile);
        let next = (linked(profile.language()).toolchain)(&scope)?;
        if let Some(next) = next {
            contributions.insert(profile.as_str(), next);
        }
    }
    let mut versions = Vec::new();
    let mut code = Vec::new();
    let mut compiler = Vec::new();
    for (profile, contribution) in contributions {
        if let Some(version) = contribution.inventory_version {
            versions.push((profile, version));
        }
        if let Some(input) = contribution.identity.code {
            code.push((profile, input));
        }
        if let Some(input) = contribution.identity.compiler {
            compiler.push((profile, input));
        }
    }
    if let Some(version) = fold_inputs(versions)? {
        inventory.digest = digest(&(&inventory.entries, version))?;
    }
    Ok(ToolchainIdentity {
        code: fold_inputs(code)?,
        compiler: fold_inputs(compiler)?,
    })
}

// Preserve single-producer keys. Multiple inputs are ordered and tagged by profile.
fn fold_inputs(mut inputs: Vec<(&str, String)>) -> Result<Option<String>, Refusal> {
    if inputs.len() <= 1 {
        return Ok(inputs.pop().map(|(_, value)| value));
    }
    digest(&inputs).map(Some)
}

fn digest(value: &impl serde::Serialize) -> Result<String, Refusal> {
    serde_json::to_vec(value)
        .map(|bytes| archkeel_facts::identity::sha256_hex(&bytes))
        .map_err(|why| refused("collector", format!("cannot encode toolchain input: {why}")))
}

pub(crate) fn registered(profile: Profile) -> Registration {
    (linked(profile.language()).registration)()
}
pub(crate) fn entry_points(
    profile: Profile,
    root: &Root,
    manifest: Option<&str>,
    files: &[ScannedFile<'_>],
    resolver: Option<&Resolver>,
) -> Option<archkeel_facts::data::entry_points::EntryPoints> {
    (linked(profile.language()).entry_points)(root, manifest, files, resolver)
}
pub(crate) fn configure(config: &Config) -> (Version, Resolver) {
    (linked(config.profile.language()).configure)(config)
}
pub(crate) fn is_test(profile: Profile, file: &str) -> bool {
    (linked(profile.language()).is_test)(file)
}
pub(crate) fn bind(profile: Profile, root: &Root, reply: &Reply) -> Result<(), Refusal> {
    (linked(profile.language()).bind)(root, reply)
}
pub(crate) fn test_features() -> &'static [&'static str] {
    Profile::ALL
        .iter()
        .find_map(|profile| {
            let features = linked(profile.language()).features;
            (!features.is_empty()).then_some(features)
        })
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

#[derive(Default)]
pub(crate) struct Plan {
    pub(crate) manifest: Option<String>,
    excluded: Vec<String>,
    listing: Option<String>,
    source_only: bool,
    navigation: bool,
}

impl Plan {
    pub(crate) fn keep_listing(&mut self, listing: String) {
        self.listing = Some(listing)
    }
    pub(crate) fn code_index(
        &mut self,
        profile: Profile,
        resolver: &mut Resolver,
        sources: Vec<String>,
        index: CodeIndex,
    ) {
        (linked(profile.language()).code_index)(resolver, sources, index);
        self.navigation = true;
    }

    pub(crate) fn disable_rustc_facts(&mut self) {
        self.source_only = true;
    }

    pub(crate) fn set_excluded(&mut self, excluded: Vec<String>) {
        self.excluded = excluded;
    }
}

impl Prepare for Files {
    fn prepare(plan: Plan, _: &Root, _: &Config, _: &mut Request) -> Result<Self, Refusal> {
        Ok(Self {
            manifest: plan.manifest,
            excluded: plan.excluded,
        })
    }
}

impl Prepare for () {
    fn prepare(_: Plan, _: &Root, _: &Config, _: &mut Request) -> Result<Self, Refusal> {
        Ok(())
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
        let result = (self.0)(request, explorer)?;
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
    check_at(
        facts,
        Some(Scan {
            root: &receipt.source.root,
            exclude_tests,
            code_index: index,
        }),
    )
}

/// Run the checks that only the collector of the reply profile knows (AD-688).
pub fn check(facts: &Facts) -> Result<(), String> {
    check_at(facts, None).map_err(|why| why.to_string())
}

pub(crate) fn check_at(facts: &Facts, scanned: Option<Scan<'_>>) -> Result<(), ClaimFailure> {
    let permissions = (linked(facts.profile.language()).permissions)();
    if (!permissions.routes
        && (!facts.http_get_routes.is_empty() || !facts.process_launches.is_empty()))
        || (!permissions.http_gets && !facts.http_gets.is_empty())
    {
        return Err(ClaimFailure::UnregisteredConnector);
    }
    if !permissions.written_targets
        && facts
            .sections
            .iter()
            .filter_map(CallFact::records)
            .flatten()
            .any(|row| row.payload().data().written_target.is_some())
    {
        return Err(ClaimFailure::UnregisteredWrittenTarget);
    }
    (linked(facts.profile.language()).check)(facts, scanned)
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
