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
pub(crate) mod jvm_layout;
mod kotlin;
mod navigation_worker;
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
use archkeel_facts::data::entry_points::EntryPoints;
use archkeel_facts::data::RuntimeSite;
use archkeel_facts::envelope::{CollectorFailure, Facts, Profile, Reply};
use archkeel_facts::page_load::PageLoadTarget;
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{Request, Resolver};
use archkeel_facts::{CallFact, CommonData, IntoSection, Section};
use interface::{DetectedProject, DetectionInput};
pub(crate) use interface::{Detection, Scan, ScannedFile};
use interface::{Files, Producer, Registration};
use std::collections::{BTreeMap, BTreeSet};

pub use interface::{CodeIndex, ToolchainIdentity};
pub use navigation_worker::run_collection_command;

/// The selected producers bind their extra inputs into Base. Rust and Java also read tools outside
/// the repository.
pub fn scope_toolchain_identity<'a>(
    parts: impl Iterator<Item = &'a settings::PartPolicy>,
    inventory: &mut crate::source_inventory::SourceInventory,
    index: CodeIndex,
) -> Result<ToolchainIdentity, Refusal> {
    let profiles: BTreeSet<Profile> = parts.map(|part| part.profile).collect();
    let mut extras: BTreeMap<String, Option<String>> = profiles
        .iter()
        .filter_map(|&profile| registered(profile).extra_input)
        .flat_map(|input| input.of(inventory.entries.keys()))
        .map(|path| {
            let state = inventory.state_of(&path).cloned();
            (path, state)
        })
        .collect();
    for dir in profiles.iter().filter_map(|&p| registered(p).installed) {
        inventory.bind_installed(dir, &mut extras)?;
    }
    let mut tools = if profiles.contains(&Profile::Rust) {
        rust::toolchain::identity(inventory, index)?
    } else {
        ToolchainIdentity::default()
    };
    let mut code_tools = Vec::new();
    for code_tool in profiles.iter().filter_map(|&p| registered(p).code_tool) {
        code_tools.push(code_tool.identity(&inventory.canonical_root)?);
    }
    if !code_tools.is_empty() {
        tools.code = Some(ToolchainIdentity::digest(&(&tools.code, code_tools))?);
    }
    if !extras.is_empty() {
        tools.base = Some(ToolchainIdentity::digest(&extras)?);
    }
    Ok(tools)
}

trait Operation {
    type Output;
    fn apply<P: Producer>(self) -> Self::Output;
}

fn select<O: Operation>(profile: Profile, operation: O) -> O::Output {
    match profile {
        Profile::Python => operation.apply::<Python>(),
        Profile::Dart => operation.apply::<Dart>(),
        Profile::Rust => operation.apply::<Rust>(),
        Profile::TypeScript => operation.apply::<TypeScript>(),
        Profile::Java => operation.apply::<Java>(),
        Profile::Kotlin => operation.apply::<Kotlin>(),
    }
}

struct ReadRegistration;

impl Operation for ReadRegistration {
    type Output = Registration;

    fn apply<P: Producer>(self) -> Registration {
        P::REGISTRATION
    }
}

pub(crate) fn registered(profile: Profile) -> Registration {
    select(profile, ReadRegistration)
}

struct ReadEntryPoints<'a> {
    root: &'a Root,
    manifest: Option<&'a str>,
    files: &'a [ScannedFile<'a>],
    resolver: Option<&'a Resolver>,
    scope: &'a archkeel_source::ReadScope,
}

impl Operation for ReadEntryPoints<'_> {
    type Output = Option<EntryPoints>;

    fn apply<P: Producer>(self) -> Self::Output {
        P::entry_points(
            self.root,
            self.manifest,
            self.files,
            self.resolver,
            self.scope,
        )
    }
}

pub(crate) fn entry_points(
    profile: Profile,
    root: &Root,
    manifest: Option<&str>,
    files: &[ScannedFile<'_>],
    resolver: Option<&Resolver>,
    scope: &archkeel_source::ReadScope,
) -> Option<EntryPoints> {
    select(
        profile,
        ReadEntryPoints {
            root,
            manifest,
            files,
            resolver,
            scope,
        },
    )
}

struct DetectProject<'a, 'root> {
    root: &'a mut project_files::ProjectTree<'root>,
    state: &'a mut Detection,
    input: DetectionInput<'a>,
}

impl Operation for DetectProject<'_, '_> {
    type Output = Result<Option<DetectedProject>, Refusal>;

    fn apply<P: Producer>(self) -> Self::Output {
        P::detect(self.root, self.state, self.input)
    }
}

pub(crate) fn detect(
    profile: Profile,
    root: &mut project_files::ProjectTree<'_>,
    state: &mut Detection,
    input: DetectionInput<'_>,
) -> Result<Option<DetectedProject>, Refusal> {
    select(profile, DetectProject { root, state, input })
}

struct Configure<'a>(&'a Config);

impl Operation for Configure<'_> {
    type Output = (Version, Resolver);

    fn apply<P: Producer>(self) -> Self::Output {
        (P::version(self.0), P::configure(self.0))
    }
}

pub(crate) fn configure(config: &Config) -> (Version, Resolver) {
    select(config.profile, Configure(config))
}

struct BindInputs<'a> {
    root: &'a Root,
    scope: &'a archkeel_source::ReadScope,
    reply: &'a Reply,
}

impl Operation for BindInputs<'_> {
    type Output = Result<(), Refusal>;

    fn apply<P: Producer>(self) -> Self::Output {
        P::bind(self.root, self.scope, self.reply)
    }
}

pub(crate) fn bind(
    profile: Profile,
    root: &Root,
    scope: &archkeel_source::ReadScope,
    reply: &Reply,
) -> Result<(), Refusal> {
    select(profile, BindInputs { root, scope, reply })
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
            excluded: Vec::new(),
        }
    }
    pub(crate) fn shares_declarations(request: &Request) -> bool {
        request.resolver.language() == Profile::Java.language()
    }

    pub(crate) fn prepare_shared_inputs(
        parts: Vec<(&Request, &mut Self)>,
        scope: &archkeel_source::ReadScope,
    ) -> Result<(), String> {
        let requests = parts
            .iter()
            .map(|(request, plan)| {
                request.validate()?;
                Ok(((*request).clone(), plan.excluded.as_slice()))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let replies = java::collect_parts(requests, scope).map_err(|why| why.to_string())?;
        if replies.len() != parts.len() {
            return Err("incomplete Java part inventory".to_owned());
        }
        for ((_, plan), reply) in parts.into_iter().zip(replies) {
            plan.java_part = Some(Box::new(reply));
        }
        Ok(())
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
            Resolver::Syntax(settings) => settings.code_index = true,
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
        listing: &crate::git::GitListing,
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
            Profile::TypeScript => {
                Ready::TypeScript(typescript::prepare(config, files, receipt, root, listing)?)
            }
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
            Profile::TypeScript => Self::TypeScript(typescript::Prepared {
                scope: archkeel_source::ReadScope::Whole,
                exports: false,
                automatic: false,
            }),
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
    select(facts.profile, CheckClaims { facts, scanned })
}

struct CheckClaims<'a> {
    facts: &'a Facts,
    scanned: Option<Scan<'a>>,
}

impl Operation for CheckClaims<'_> {
    type Output = Result<(), ClaimFailure>;

    fn apply<P: Producer>(self) -> Self::Output {
        let facts = self.facts;
        let permissions = P::REGISTRATION;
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
        P::check(facts, self.scanned)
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
        incomplete |= writes
            .iter()
            .any(|write| write.site.is_none() || write.window_kind.is_none());
        writes
    });
    RuntimeSite::mark_copies(
        page_writes.filter_map(|write| {
            Some((write.id.as_str(), write.window_kind?, write.site.as_mut()?))
        }),
    );
    incomplete
}

#[cfg(test)]
#[path = "../../tests/unit/producer_tests.rs"]
mod tests;
