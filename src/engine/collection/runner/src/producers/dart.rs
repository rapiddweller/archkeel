// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Dart uses a package manifest and binds the live source listing.
use super::declared::DeclaredLanguage;
use super::interface::{DetectedProject, DetectionInput};
use super::interface::{Producer, Registration, Scan};
use super::project_files::{dir_or_dot, join_rel, sanitize_identifier, ProjectTree};
use crate::config::Config;
use crate::config_scope::DeclaredScan;
use crate::observations::ClaimFailure;
use crate::observations::{no_navigation, Observations, Production};
use crate::refusal::Refusal;
use crate::source_inventory::ExtraInput;
use archkeel_facts::envelope::{CollectionState, Facts};
use archkeel_facts::language::Language;
use archkeel_facts::protocol::reply_version;
use archkeel_facts::request::{DartSettings, Request, Resolver};
use archkeel_source::ReadScope;

pub(crate) struct Dart;

const PUBSPEC: &str = "pubspec.yaml";

impl Producer for Dart {
    type Detection = ();
    type Prepared = ReadScope;
    const REGISTRATION: Registration = Registration {
        manifests: &[PUBSPEC],
        // The survey reads the package files, which Git often ignores (AD-454). Dart takes the first
        // package configuration above a source file, so a nested one counts too.
        extra_input: Some(ExtraInput {
            next_to: PUBSPEC,
            above: Some("dart"),
            paths: archkeel_dart_collector::PACKAGE_INPUTS,
        }),
        priority: 2,
        reads_inventory: true,
        features: archkeel_dart_collector::TEST_FEATURES,
        ..Registration::EXPLICIT_ROOTS
    };

    fn detect(
        fs: &mut ProjectTree<'_>,
        _: &mut Self::Detection,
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
            unused_declaration: None,
        }))
    }
    fn configure(_: &Config) -> Resolver {
        Resolver::Dart(DartSettings {})
    }

    fn collect(scope: Self::Prepared, request: Request, explorer: bool) -> Production {
        let version = reply_version(request.protocol_version);
        let reply = archkeel_dart_collector::typed_reply(
            &request.dart()?,
            archkeel_dart_collector::provenance(),
            version,
            explorer,
            scope,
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
}
