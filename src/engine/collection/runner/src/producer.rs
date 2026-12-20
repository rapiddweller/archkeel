// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Select a linked language producer and set its measured scope states.

use crate::config::Config;
use crate::entry_points::Reader;
use crate::observations::{no_navigation, ClaimFailure, Observations, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use crate::rustc_facts_preparation::{RustInputs, RustPlan};

use archkeel_facts::data::{RuntimeSite, RuntimeSiteKind};
use archkeel_facts::envelope::CollectorFailure;
use archkeel_facts::envelope::{CollectionState, Facts, Profile, Reply};
use archkeel_facts::page_load::PageLoadTarget;
use archkeel_facts::protocol::{reply_version, Version};
use archkeel_facts::request::{
    DartSettings, JavaSettings, KotlinSettings, PythonPhase, PythonSettings, Request, Resolver,
    RustSettings, TypeScriptSettings,
};
use archkeel_facts::{CallFact, CommonData, IntoSection, Section};

pub(crate) enum TestSources {
    Python,
    TypeScript,
}

impl TestSources {
    pub(crate) fn matches(&self, file: &str) -> bool {
        match self {
            Self::Python => archkeel_python_collector::is_test_source(file),
            Self::TypeScript => archkeel_typescript_collector::is_test_source(file),
        }
    }

    pub(crate) fn keep_listing(self, plan: &mut Plan, listing: String) {
        if let Self::TypeScript = self {
            plan.typescript = TypeScript::Index(listing);
        }
    }
}

pub(crate) enum Bind {
    OrderedBytes,
    Listing,
}

impl Bind {
    pub(crate) fn verify(self, root: &Root, reply: &Reply) -> Result<(), Refusal> {
        match self {
            Self::OrderedBytes => crate::python::bound(root, reply),
            Self::Listing => crate::input_binding::bound(root, reply),
        }
        .map_err(|why| refused("collector", why))
    }
}

enum Claims {
    Python,
    Dart,
    Rust,
}

/// Manifest precedence within one directory, independent of profile catalog order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Detector {
    Cargo,
    TsConfig,
    Pubspec,
    PythonPackage,
}

/// Replay checks claims but cannot bind a reply to a live checkout.
pub(crate) struct Producer {
    pub(crate) detector: Option<Detector>,
    pub(crate) entries: Option<Reader>,
    pub(crate) tests: Option<TestSources>,
    claims: Option<Claims>,
    pub(crate) bind: Option<Bind>,
}

pub(crate) fn registered(profile: Profile) -> Producer {
    match profile {
        Profile::Python => Producer {
            detector: Some(Detector::PythonPackage),
            entries: Some(Reader::Scripts),
            tests: Some(TestSources::Python),
            claims: Some(Claims::Python),
            bind: Some(Bind::OrderedBytes),
        },
        Profile::Dart => Producer {
            detector: Some(Detector::Pubspec),
            entries: None,
            tests: None,
            claims: Some(Claims::Dart),
            bind: Some(Bind::Listing),
        },
        Profile::Java | Profile::Kotlin => Producer {
            detector: None,
            entries: None,
            tests: None,
            claims: None,
            bind: Some(Bind::Listing),
        },
        Profile::Rust => Producer {
            detector: Some(Detector::Cargo),
            entries: Some(Reader::CargoTargets),
            tests: None,
            claims: Some(Claims::Rust),
            bind: None,
        },
        Profile::TypeScript => Producer {
            detector: Some(Detector::TsConfig),
            entries: Some(Reader::PackageManifests),
            tests: Some(TestSources::TypeScript),
            claims: None,
            bind: None,
        },
    }
}

pub(crate) fn configure(config: &Config) -> (Version, Resolver) {
    let version = match (config.profile, config.exclude_test_sources) {
        (Profile::Python, _) => Version::V19,
        (_, true) => Version::V18,
        (_, false) => Version::V17,
    };
    let resolver = match config.profile {
        Profile::Python => Resolver::Python(PythonSettings {
            code_index: false,
            phase: PythonPhase::Imports,
            import_roots_ambiguous: config.import_roots_ambiguous,
            python: config.python.clone(),
            interpreter: None,
        }),
        Profile::Dart => Resolver::Dart(DartSettings {}),
        Profile::Java => Resolver::Java(JavaSettings {}),
        Profile::Kotlin => Resolver::Kotlin(KotlinSettings {}),
        Profile::Rust => Resolver::Rust(RustSettings::default()),
        Profile::TypeScript => Resolver::TypeScript(TypeScriptSettings {
            test_sources: None,
            tsconfig: config.tsconfig.clone(),
            bundler: config.bundler,
            assembly: config
                .assembly_manifest
                .as_ref()
                .zip(config.assembly_page.as_ref())
                .map(
                    |(manifest, page)| archkeel_facts::request::TypeScriptAssembly {
                        manifest: manifest.clone(),
                        page: page.clone(),
                    },
                ),
        }),
    };
    (version, resolver)
}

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

impl TypeScript {
    fn inputs(&self, automatic: bool) -> (archkeel_typescript_collector::Mode, Option<&str>) {
        use archkeel_typescript_collector::Mode;

        match self {
            Self::Index(listing) => (Mode::CodeIndex, Some(listing.as_str())),
            Self::Exports => (Mode::Exports, None),
            Self::Verification if automatic => (Mode::Discovery, None),
            Self::Verification => (Mode::Verification, None),
        }
    }
}

/// Only the Rust inputs change type when preparation consumes the plan.
pub(crate) type Plan = Inputs<RustPlan>;
pub(crate) type Ready = Inputs<RustInputs>;

#[derive(Default)]
pub(crate) struct Inputs<R> {
    rust: Option<R>,
    typescript: TypeScript,
    excluded: Vec<String>,
    pub(crate) manifest: Option<String>,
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
            manifest: None,
        }
    }

    pub(crate) fn code_index(&mut self, resolver: &mut Resolver, sources: Vec<String>) {
        match resolver {
            Resolver::Rust(settings) => settings.code_index = true,
            Resolver::TypeScript(settings) => settings.test_sources = Some(sources),
            Resolver::Python(settings) => settings.code_index = true,
            Resolver::Dart(_) | Resolver::Java(_) | Resolver::Kotlin(_) => {}
        }
        if let Some(plan) = &mut self.rust {
            plan.code_index();
        }
    }

    pub(crate) fn disable_rustc_facts(&mut self) {
        if let Some(plan) = &mut self.rust {
            plan.disable_rustc_facts();
        }
    }

    pub(crate) fn set_excluded(&mut self, excluded: Vec<String>) {
        self.excluded = excluded;
    }

    pub(crate) fn prepare(self, root: &Root, config: &Config, request: &mut Request) -> Ready {
        let rust = self
            .rust
            .map(|plan| plan.prepare(root, config, &self.excluded, request));
        Ready {
            rust,
            typescript: self.typescript,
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
        let Observations {
            mut reply,
            mut states,
        } = self.raw(profile, request, explorer)?;
        let facts = reply.collection_mut();
        let incomplete_windows = mark_ambiguity(facts);
        let files_parsed = usize::try_from(facts.coverage.files_parsed).ok();
        let unread_source = files_parsed != Some(facts.coverage.selected_files.len())
            || facts.coverage.files_read != facts.coverage.files_parsed;
        states.windows = windows_state(states.windows, incomplete_windows, unread_source);
        facts.coverage.scope_states = Some(states);
        Ok(reply)
    }

    pub(crate) fn raw(self, profile: Profile, request: Request, explorer: bool) -> Production {
        request.validate()?;
        let result = match profile {
            Profile::Python => self.python(request, explorer),
            Profile::Dart => self.dart(request, explorer),
            Profile::Rust => self.rust.unwrap_or_default().collect(request, explorer),
            Profile::TypeScript => self.typescript(request, explorer),
            Profile::Java => crate::syntax::java(request, explorer, &self.excluded),
            Profile::Kotlin => crate::syntax::kotlin(request, explorer, &self.excluded),
        }?;
        ensure_profile(profile, result.reply.facts.profile)?;
        Ok(result)
    }

    fn python(self, request: Request, explorer: bool) -> Production {
        let (reply, navigation) = archkeel_python_collector::typed_reply_with_navigation(
            &request.python()?,
            explorer,
            &self.excluded,
            self.manifest.as_deref(),
        )?;
        Ok(Observations::new(
            reply,
            CollectionState::Complete,
            navigation,
        ))
    }

    fn dart(self, request: Request, explorer: bool) -> Production {
        let version = reply_version(request.protocol_version);
        let reply = archkeel_dart_collector::typed_reply(
            &request.dart()?,
            archkeel_dart_collector::provenance(),
            version,
            explorer,
        )?;
        Ok(Observations::new(
            reply,
            CollectionState::Complete,
            no_navigation(explorer),
        ))
    }

    fn typescript(self, request: Request, explorer: bool) -> Production {
        let version = reply_version(request.protocol_version);
        let request = request.typescript()?;
        let (mode, inventory) = self.typescript.inputs(self.manifest.is_some());
        let reply = archkeel_typescript_collector::typed_reply(
            &request,
            archkeel_typescript_collector::provenance(),
            version,
            mode,
            inventory,
        )?;
        let navigation = if inventory.is_some() {
            CollectionState::Partial
        } else {
            no_navigation(explorer)
        };
        Ok(Observations::new(
            reply,
            CollectionState::Complete,
            navigation,
        ))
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

fn windows_state(
    producer_windows: CollectionState,
    incomplete_windows: bool,
    unread_source: bool,
) -> CollectionState {
    match producer_windows {
        CollectionState::Complete if incomplete_windows || unread_source => {
            CollectionState::Partial
        }
        state => state,
    }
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
    if (facts.profile != Profile::Python
        && (!facts.http_get_routes.is_empty() || !facts.process_launches.is_empty()))
        || (facts.profile != Profile::TypeScript && !facts.http_gets.is_empty())
    {
        return Err(ClaimFailure::UnregisteredConnector);
    }
    if facts.profile != Profile::Rust
        && facts
            .sections
            .iter()
            .filter_map(CallFact::records)
            .flatten()
            .any(|row| row.payload().data().written_target.is_some())
    {
        return Err(ClaimFailure::UnregisteredWrittenTarget);
    }
    match registered(facts.profile).claims {
        Some(Claims::Python) => archkeel_python_collector::check(facts),
        Some(Claims::Dart) => archkeel_dart_collector::check(facts),
        Some(Claims::Rust) => archkeel_rust_collector::check(facts, scanned),
        None => Ok(()),
    }
    .map_err(|reason| ClaimFailure::Producer {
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
#[path = "../tests/unit/producer_tests.rs"]
mod tests;
