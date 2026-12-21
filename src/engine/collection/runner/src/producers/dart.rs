// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Dart uses a package manifest and binds the live source listing.
use super::declared::DeclaredLanguage;
use super::interface::{DetectedProject, DetectionInput, ProjectFiles};
use super::interface::{Producer, Scan};
use super::project_files::{dir_or_dot, join_rel, sanitize_identifier};
use crate::config::Config;
use crate::config_scope::DeclaredScan;
use crate::observations::ClaimFailure;
use crate::observations::{no_navigation, Observations, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use archkeel_facts::envelope::{CollectionState, Facts, Reply};
use archkeel_facts::language::Language;
use archkeel_facts::protocol::reply_version;
use archkeel_facts::request::{DartSettings, Request, Resolver};

pub(crate) struct Dart;

impl Producer for Dart {
    const EVIDENCE: &'static [super::interface::Evidence] = &[
        super::interface::Evidence::Inventory,
        super::interface::Evidence::ModuleLayout,
        super::interface::Evidence::ModuleImports,
        super::interface::Evidence::DependencyGraph,
        super::interface::Evidence::Signatures,
        super::interface::Evidence::Windows,
    ];
    type Prepared = ();
    const MANIFESTS: &'static [&'static str] = &["pubspec.yaml"];

    const PRIORITY: u8 = 2;
    const BUILD: super::interface::Build =
        super::interface::Build::linked(archkeel_dart_collector::TEST_FEATURES);
    fn detect(
        fs: &Root,
        _: &mut super::interface::Detection,
        DetectionInput {
            base_dir,
            manifest: pubspec,
            ..
        }: DetectionInput<'_>,
    ) -> Result<Option<DetectedProject>, Refusal> {
        let Some(bytes) = fs.read_file(pubspec)? else {
            return Ok(None);
        };
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| Refusal::project(format!("invalid {pubspec}: not UTF-8")))?;
        let name = archkeel_dart_collector::package_name(text)
            .map_err(|error| Refusal::project(format!("invalid {pubspec}: {error}")))?;
        let namespace = name.map(|raw| sanitize_identifier(&raw)).ok_or_else(|| {
            Refusal::project(format!(
                "invalid {pubspec}: missing or invalid package name"
            ))
        })?;
        let lib = join_rel(base_dir, "lib");
        let scan_root = if fs.is_dir(&lib)? {
            lib
        } else {
            dir_or_dot(base_dir)
        };
        Ok(Some(DetectedProject {
            manifest: pubspec.to_owned(),
            scan: DeclaredScan {
                language: DeclaredLanguage::Default(Language::Dart),
                roots: vec![scan_root.clone()],
                namespace,
            },
            owned_roots: vec![scan_root],
        }))
    }
    fn configure(_: &Config) -> Resolver {
        Resolver::Dart(DartSettings {})
    }

    fn collect(_: Self::Prepared, request: Request, explorer: bool) -> Production {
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

    fn check(facts: &Facts, _: Option<Scan<'_>>) -> Result<(), ClaimFailure> {
        archkeel_dart_collector::check(facts).map_err(|reason| ClaimFailure::Producer {
            profile: facts.profile,
            reason,
        })
    }

    fn bind(root: &Root, reply: &Reply) -> Result<(), Refusal> {
        crate::input_binding::bound(root, reply).map_err(|why| refused("collector", why))
    }
}
