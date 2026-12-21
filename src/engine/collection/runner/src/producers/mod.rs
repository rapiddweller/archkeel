// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Static dispatch for linked language producers.
mod dart;
pub(crate) mod declared;
pub(crate) mod interface;
mod java;
mod kotlin;
pub(crate) mod project_files;
mod python;
mod rust;
pub(crate) mod settings;
mod typescript;
use dart::Dart;
use java::Java;
use kotlin::Kotlin;
use python::Python;
#[cfg(feature = "oracle")]
pub use rust::oracle_encoded_reply;
use rust::Rust;
use typescript::TypeScript;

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

use interface::Scope;
pub use interface::{CodeIndex, ToolchainIdentity};
pub use rust::run_collection_command;

/// Finalize file evidence and collect tool inputs once per selected producer.
pub fn scope_toolchain_identity<'a>(
    parts: impl Iterator<Item = &'a crate::source_inventory::PartPolicy>,
    inventory: &mut crate::source_inventory::SourceInventory,
    index: CodeIndex,
) -> Result<ToolchainIdentity, Refusal> {
    let scope = Scope { inventory, index };
    let mut contributions = std::collections::BTreeMap::new();
    let mut seen = Vec::new();
    for part in parts {
        let profile = Profile::ALL
            .iter()
            .copied()
            .find(|p| p.as_str() == part.profile)
            .ok_or_else(|| refused("collector", "unknown part profile"))?;
        if seen.contains(&profile) {
            continue;
        }
        seen.push(profile);
        let next = match profile {
            Profile::Python => Python::toolchain(&scope),
            Profile::Rust => Rust::toolchain(&scope),
            Profile::Dart => Dart::toolchain(&scope),
            Profile::Java => Java::toolchain(&scope),
            Profile::Kotlin => Kotlin::toolchain(&scope),
            Profile::TypeScript => TypeScript::toolchain(&scope),
        }?;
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

#[derive(Default)]
pub(crate) struct Detection {
    rust: <Rust as Producer>::Detection,
}

pub(crate) fn registered(profile: Profile) -> Registration {
    match profile {
        Profile::Python => Python::registration(),
        Profile::Dart => Dart::registration(),
        Profile::Rust => Rust::registration(),
        Profile::TypeScript => TypeScript::registration(),
        Profile::Java => Java::registration(),
        Profile::Kotlin => Kotlin::registration(),
    }
}
pub(crate) fn entry_points(
    profile: Profile,
    root: &Root,
    manifest: Option<&str>,
    files: &[ScannedFile<'_>],
    resolver: Option<&Resolver>,
) -> Option<archkeel_facts::data::entry_points::EntryPoints> {
    match profile {
        Profile::Python => Python::entry_points(root, manifest, files, resolver),
        Profile::Dart => Dart::entry_points(root, manifest, files, resolver),
        Profile::Rust => Rust::entry_points(root, manifest, files, resolver),
        Profile::TypeScript => TypeScript::entry_points(root, manifest, files, resolver),
        Profile::Java => Java::entry_points(root, manifest, files, resolver),
        Profile::Kotlin => Kotlin::entry_points(root, manifest, files, resolver),
    }
}
pub(crate) fn detect(
    profile: Profile,
    root: &Root,
    state: &mut Detection,
    input: DetectionInput<'_>,
) -> Result<Option<DetectedProject>, Refusal> {
    match profile {
        Profile::Python => Python::detect(root, &mut (), input),
        Profile::Dart => Dart::detect(root, &mut (), input),
        Profile::Rust => Rust::detect(root, &mut state.rust, input),
        Profile::TypeScript => TypeScript::detect(root, &mut (), input),
        Profile::Java => Java::detect(root, &mut (), input),
        Profile::Kotlin => Kotlin::detect(root, &mut (), input),
    }
}
pub(crate) fn configure(config: &Config) -> (Version, Resolver) {
    match config.profile {
        Profile::Python => (Python::version(config), Python::configure(config)),
        Profile::Dart => (Dart::version(config), Dart::configure(config)),
        Profile::Rust => (Rust::version(config), Rust::configure(config)),
        Profile::TypeScript => (TypeScript::version(config), TypeScript::configure(config)),
        Profile::Java => (Java::version(config), Java::configure(config)),
        Profile::Kotlin => (Kotlin::version(config), Kotlin::configure(config)),
    }
}
pub(crate) fn is_test(profile: Profile, file: &str) -> bool {
    match profile {
        Profile::Python => Python::is_test(file),
        Profile::Dart => Dart::is_test(file),
        Profile::Rust => Rust::is_test(file),
        Profile::TypeScript => TypeScript::is_test(file),
        Profile::Java => Java::is_test(file),
        Profile::Kotlin => Kotlin::is_test(file),
    }
}
pub(crate) fn bind(profile: Profile, root: &Root, reply: &Reply) -> Result<(), Refusal> {
    match profile {
        Profile::Python => Python::bind(root, reply),
        Profile::Dart => Dart::bind(root, reply),
        Profile::Rust => Rust::bind(root, reply),
        Profile::TypeScript => TypeScript::bind(root, reply),
        Profile::Java => Java::bind(root, reply),
        Profile::Kotlin => Kotlin::bind(root, reply),
    }
}
pub(crate) fn test_features() -> &'static [&'static str] {
    Profile::ALL
        .iter()
        .find_map(|profile| {
            let features = match profile {
                Profile::Python => Python::FEATURES,
                Profile::Dart => Dart::FEATURES,
                Profile::Rust => Rust::FEATURES,
                Profile::TypeScript => TypeScript::FEATURES,
                Profile::Java => Java::FEATURES,
                Profile::Kotlin => Kotlin::FEATURES,
            };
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

pub(crate) struct Plan {
    pub(crate) manifest: Option<String>,
    excluded: Vec<String>,
    listing: Option<String>,
    compiler: Option<rust::Planning>,
}

impl Plan {
    pub(crate) fn new(config: &Config) -> Self {
        let compiler = match config.profile {
            Profile::Rust => Some(rust::Planning::new()),
            Profile::Python
            | Profile::Dart
            | Profile::Java
            | Profile::Kotlin
            | Profile::TypeScript => None,
        };
        Self {
            compiler,
            manifest: None,
            listing: None,
            excluded: Vec::new(),
        }
    }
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
        match profile {
            Profile::Python => Python::code_index(resolver, sources, index),
            Profile::Dart => Dart::code_index(resolver, sources, index),
            Profile::Rust => Rust::code_index(resolver, sources, index),
            Profile::TypeScript => TypeScript::code_index(resolver, sources, index),
            Profile::Java => Java::code_index(resolver, sources, index),
            Profile::Kotlin => Kotlin::code_index(resolver, sources, index),
        }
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

    pub(crate) fn prepare(
        self,
        root: &Root,
        config: &Config,
        receipt: &mut Request,
    ) -> Result<Ready, Refusal> {
        let files = Files {
            manifest: self.manifest,
            excluded: self.excluded,
        };
        Ok(match config.profile {
            Profile::Python => Ready::Python(files),
            Profile::Dart => Ready::Dart,
            Profile::Rust => Ready::Rust(Box::new(
                self.compiler
                    .ok_or_else(|| refused("collector", "missing compiler preparation"))?
                    .prepare(root, config, &files.excluded, receipt),
            )),
            Profile::TypeScript => Ready::TypeScript(typescript::prepare(
                config,
                self.listing,
                files.manifest.is_some(),
            )),
            Profile::Java => Ready::Java(files),
            Profile::Kotlin => Ready::Kotlin(files),
        })
    }
}
pub(crate) enum Ready {
    Python(Files),
    Dart,
    Rust(Box<<Rust as Producer>::Prepared>),
    TypeScript(<TypeScript as Producer>::Prepared),
    Java(Files),
    Kotlin(Files),
}
impl Ready {
    #[cfg(test)]
    pub(crate) fn for_test(profile: Profile, request: &Request) -> Self {
        match profile {
            Profile::Python => Self::Python(Default::default()),
            Profile::Dart => Self::Dart,
            Profile::Rust => Self::Rust(Box::new(<Rust as Producer>::Prepared::for_test(request))),
            Profile::TypeScript => Self::TypeScript(Default::default()),
            Profile::Java => Self::Java(Default::default()),
            Profile::Kotlin => Self::Kotlin(Default::default()),
        }
    }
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
        let result = match self {
            Self::Python(state) => Python::collect(state, request, explorer),
            Self::Dart => Dart::collect((), request, explorer),
            Self::Rust(state) => Rust::collect(*state, request, explorer),
            Self::TypeScript(state) => TypeScript::collect(state, request, explorer),
            Self::Java(state) => Java::collect(state, request, explorer),
            Self::Kotlin(state) => Kotlin::collect(state, request, explorer),
        }?;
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
    let permissions = match facts.profile {
        Profile::Python => Python::permissions(),
        Profile::Dart => Dart::permissions(),
        Profile::Rust => Rust::permissions(),
        Profile::TypeScript => TypeScript::permissions(),
        Profile::Java => Java::permissions(),
        Profile::Kotlin => Kotlin::permissions(),
    };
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
    match facts.profile {
        Profile::Python => Python::check(facts, scanned),
        Profile::Dart => Dart::check(facts, scanned),
        Profile::Rust => Rust::check(facts, scanned),
        Profile::TypeScript => TypeScript::check(facts, scanned),
        Profile::Java => Java::check(facts, scanned),
        Profile::Kotlin => Kotlin::check(facts, scanned),
    }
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
