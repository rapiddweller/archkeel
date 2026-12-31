// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Java detects the standard Maven and Gradle layout and binds the live source listing.
use super::interface::{
    CodeTool, DetectedProject, Detection, DetectionInput, DirManifest, Files, Producer,
    Registration, Scan,
};
use super::jvm_layout;
use super::navigation_worker::{self, JAVA_NAVIGATION_WORKER};
use super::project_files::ProjectTree;
use crate::config::Config;
use crate::observations::{no_navigation, ClaimFailure, Observations, Production};
use crate::refusal::Refusal;
use archkeel_facts::envelope::{CollectionState, CollectorFailure, Facts, Reply};
use archkeel_facts::request::{JavaSettings, Request, Resolver};
use archkeel_source::ReadScope;
use std::collections::BTreeSet;
use std::sync::Arc;

pub(crate) struct Java;

pub(crate) enum Inputs {
    Single(Files),
    Joint(Box<Reply>),
}

pub(super) fn inventory_of(scope: &ReadScope) -> Option<Arc<BTreeSet<String>>> {
    match scope {
        ReadScope::Inventory(paths) => Some(Arc::clone(paths)),
        ReadScope::Whole => None,
    }
}

pub(super) fn collect_parts(
    parts: Vec<(Request, &[String])>,
    scope: &ReadScope,
) -> Result<Vec<Reply>, CollectorFailure> {
    let requests = parts
        .into_iter()
        .map(|(request, excluded)| {
            request
                .syntax::<JavaSettings>()
                .map(|typed| (typed, excluded))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let first = requests
        .first()
        .ok_or_else(|| "missing Java request".to_owned())?;
    let candidates = jvm_layout::candidates(&first.0.source.root).map_err(|why| why.to_string())?;
    let worker = navigation_worker::command(JAVA_NAVIGATION_WORKER);
    archkeel_java_collector::typed_replies(requests, candidates, inventory_of(scope), &worker)
}

impl Producer for Java {
    const REGISTRATION: Registration = Registration {
        manifests: jvm_layout::MANIFESTS,
        dir_manifest: Some(DirManifest::JvmModule),
        priority: 4,
        code_tool: Some(CodeTool::Jdk),
        reads_inventory: true,
        ..Registration::EXPLICIT_ROOTS
    };

    fn detect(
        fs: &mut ProjectTree<'_>,
        _: &mut Detection,
        input: DetectionInput<'_>,
    ) -> Result<Option<DetectedProject>, Refusal> {
        jvm_layout::detect::<JavaSettings>(fs, input)
    }

    type Prepared = Inputs;
    fn configure(_: &Config) -> Resolver {
        Resolver::syntax::<JavaSettings>()
    }

    fn collect(inputs: Self::Prepared, request: Request, explorer: bool) -> Production {
        // The code index links the calls whose target java-analyzer names.
        let links = matches!(&request.resolver, Resolver::Syntax(settings) if settings.code_index);
        let reply = match inputs {
            Inputs::Single(files) => collect_parts(vec![(request, &files.excluded)], &files.scope)?
                .pop()
                .ok_or_else(|| "missing Java reply".to_owned())?,
            Inputs::Joint(reply) => *reply,
        };
        Ok(Observations::new(
            reply,
            CollectionState::Unsupported,
            if explorer && links {
                CollectionState::Partial
            } else {
                no_navigation(explorer)
            },
        ))
    }

    fn check(_: &Facts, _: Option<Scan<'_>>) -> Result<(), ClaimFailure> {
        Ok(())
    }
}
