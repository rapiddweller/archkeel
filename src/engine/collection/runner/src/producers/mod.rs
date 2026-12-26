// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Static dispatch for linked language producers.
mod dart;
pub(crate) mod declared;
pub(crate) mod interface;
// A dependency-free leaf: the Rust toolchain and the Rust registration share the lock path.
#[path = "rust/inventory.rs"]
pub(crate) mod inventory;
mod java;
mod jvm_layout;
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
use std::collections::{BTreeMap, BTreeSet};

pub use interface::{CodeIndex, ToolchainIdentity};
pub use rust::run_collection_command;

/// The selected producers bind their extra inputs into Base; only Rust reads external tools.
pub fn scope_toolchain_identity<'a>(
    parts: impl Iterator<Item = &'a settings::PartPolicy>,
    inventory: &mut crate::source_inventory::SourceInventory,
    index: CodeIndex,
) -> Result<ToolchainIdentity, Refusal> {
    let profiles: BTreeSet<Profile> = parts.map(|part| part.profile).collect();
    let extras: BTreeMap<String, Option<String>> = profiles
        .iter()
        .filter_map(|&profile| registered(profile).extra_input)
        .flat_map(|input| input.of(inventory.entries.keys()))
        .map(|path| {
            let state = inventory.state_of(&path).cloned();
            (path, state)
        })
        .collect();
    let mut tools = if profiles.contains(&Profile::Rust) {
        rust::toolchain::identity(inventory, index)?
    } else {
        ToolchainIdentity::default()
    };
    if !extras.is_empty() {
        let bytes = serde_json::to_vec(&extras)
            .map_err(|why| refused("collector", format!("cannot encode extra inputs: {why}")))?;
        tools.base = Some(archkeel_facts::identity::sha256_hex(&bytes));
    }
    Ok(tools)
}

#[derive(Default)]
pub(crate) struct Detection {
    rust: <Rust as Producer>::Detection,
}

pub(crate) fn registered(profile: Profile) -> Registration {
    match profile {
        Profile::Python => Python::REGISTRATION,
        Profile::Dart => Dart::REGISTRATION,
        Profile::Rust => Rust::REGISTRATION,
        Profile::TypeScript => TypeScript::REGISTRATION,
        Profile::Java => Java::REGISTRATION,
        Profile::Kotlin => Kotlin::REGISTRATION,
    }
}
pub(crate) fn entry_points(
    profile: Profile,
    root: &Root,
    manifest: Option<&str>,
    files: &[ScannedFile<'_>],
    resolver: Option<&Resolver>,
    scope: &archkeel_source::ReadScope,
) -> Option<archkeel_facts::data::entry_points::EntryPoints> {
    match profile {
        Profile::Python => Python::entry_points(root, manifest, files, resolver, scope),
        Profile::Dart => Dart::entry_points(root, manifest, files, resolver, scope),
        Profile::Rust => Rust::entry_points(root, manifest, files, resolver, scope),
        Profile::TypeScript => TypeScript::entry_points(root, manifest, files, resolver, scope),
        Profile::Java => Java::entry_points(root, manifest, files, resolver, scope),
        Profile::Kotlin => Kotlin::entry_points(root, manifest, files, resolver, scope),
    }
}
pub(crate) fn detect(
    profile: Profile,
    root: &mut project_files::ProjectTree<'_>,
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
pub(crate) fn bind(
    profile: Profile,
    root: &Root,
    scope: &archkeel_source::ReadScope,
    reply: &Reply,
) -> Result<(), Refusal> {
    match profile {
        Profile::Python => Python::bind(root, scope, reply),
        Profile::Dart => Dart::bind(root, scope, reply),
        Profile::Rust => Rust::bind(root, scope, reply),
        Profile::TypeScript => TypeScript::bind(root, scope, reply),
        Profile::Java => Java::bind(root, scope, reply),
        Profile::Kotlin => Kotlin::bind(root, scope, reply),
    }
}
pub(crate) fn test_features() -> &'static [&'static str] {
    Profile::ALL
        .iter()
        .map(|&profile| registered(profile).features)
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

pub(crate) struct Plan {
    pub(crate) manifest: Option<String>,
    /// Discovery answers before a call resolver has run (AD-4454).
    pub(crate) verification: bool,
    /// A rule of the contract checks who reads a member.
    pub(crate) member_types: bool,
    excluded: Vec<String>,
    listing: Option<crate::git::GitListing>,
    compiler: Option<rust::Planning>,
    java_part: Option<Box<Reply>>,
}

impl Plan {
    pub(crate) fn new(config: &Config) -> Self {
        Self {
            compiler: (config.profile == Profile::Rust).then(rust::Planning::new),
            java_part: None,
            manifest: None,
            verification: true,
            member_types: false,
            listing: None,
            excluded: Vec::new(),
        }
    }
    pub(crate) fn shares_declarations(request: &Request) -> bool {
        matches!(request.resolver, Resolver::Java(_))
    }

    pub(crate) fn prepare_shared_inputs(parts: Vec<(&Request, &mut Self)>) -> Result<(), String> {
        let requests = parts
            .iter()
            .map(|(request, plan)| {
                request.validate()?;
                Ok(((*request).clone(), plan.excluded.as_slice()))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let replies = java::collect_parts(requests).map_err(|why| why.to_string())?;
        if replies.len() != parts.len() {
            return Err("incomplete Java part inventory".to_owned());
        }
        for ((_, plan), reply) in parts.into_iter().zip(replies) {
            plan.java_part = Some(Box::new(reply));
        }
        Ok(())
    }

    pub(crate) fn keep_listing(&mut self, listing: crate::git::GitListing) {
        self.listing = Some(listing)
    }
    pub(crate) fn code_index(
        &mut self,
        resolver: &mut Resolver,
        sources: Vec<String>,
        index: CodeIndex,
    ) {
        match resolver {
            Resolver::Python(settings) => settings.code_index = true,
            Resolver::Rust(settings) => rust::code_index(settings, index),
            Resolver::TypeScript(settings) => settings.test_sources = Some(sources),
            Resolver::Java(settings) => settings.code_index = true,
            Resolver::Kotlin(settings) => settings.code_index = true,
            Resolver::Dart(_) => {}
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
        scope: archkeel_source::ReadScope,
    ) -> Result<Ready, Refusal> {
        let files = Files {
            scope,
            manifest: self.manifest,
            verification: self.verification,
            member_types: self.member_types,
            excluded: self.excluded,
        };
        Ok(match config.profile {
            Profile::Python => Ready::Python(files),
            Profile::Dart => Ready::Dart(files.scope),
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
            Profile::Java => Ready::Java(match self.java_part {
                Some(reply) => java::Inputs::Joint(reply),
                None => java::Inputs::Single(files),
            }),
            Profile::Kotlin => Ready::Kotlin(files),
        })
    }
}
pub(crate) enum Ready {
    Python(Files),
    Dart(archkeel_source::ReadScope),
    Rust(Box<<Rust as Producer>::Prepared>),
    TypeScript(<TypeScript as Producer>::Prepared),
    Java(<Java as Producer>::Prepared),
    Kotlin(Files),
}
impl Ready {
    #[cfg(test)]
    pub(crate) fn for_test(profile: Profile, request: &Request) -> Self {
        match profile {
            Profile::Python => Self::Python(Files::for_test()),
            Profile::Dart => Self::Dart(archkeel_source::ReadScope::Whole),
            Profile::Rust => Self::Rust(Box::new(<Rust as Producer>::Prepared::for_test(request))),
            Profile::TypeScript => Self::TypeScript(Default::default()),
            Profile::Java => Self::Java(java::Inputs::Single(Files::for_test())),
            Profile::Kotlin => Self::Kotlin(Files::for_test()),
        }
    }
    pub(crate) fn collect(
        self,
        profile: Profile,
        request: Request,
        explorer: bool,
        inventory_warning: Option<&str>,
    ) -> Result<Reply, CollectorFailure> {
        let mut observations = self.raw(profile, request, explorer)?;
        let incomplete = mark_ambiguity(observations.reply.collection_mut());
        Ok(observations.finish(incomplete, inventory_warning))
    }

    pub(crate) fn raw(self, profile: Profile, request: Request, explorer: bool) -> Production {
        request.validate()?;
        let result = match self {
            Self::Python(state) => Python::collect(state, request, explorer),
            Self::Dart(scope) => Dart::collect(scope, request, explorer),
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
    let permissions = registered(facts.profile);
    if (!permissions.http_get_routes && !facts.http_get_routes.is_empty())
        || (!permissions.process_launches && !facts.process_launches.is_empty())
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
