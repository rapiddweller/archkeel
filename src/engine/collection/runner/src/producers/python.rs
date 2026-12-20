// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Python reports navigation coverage and binds ordered source bytes.
use super::interface::{Files, Producer, Scan};
use crate::config::Config;
use crate::config::{flag, invalid, namespace, Refused};
use crate::entry_points::Reader;
use crate::layouts::DetectedProject;
use crate::observations::{ClaimFailure, Observations, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use archkeel_facts::envelope::{CollectionState, Facts, Profile, Reply};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{PythonPhase, PythonSettings, Request, Resolver};
use toml::{Table, Value};

pub(crate) struct Python;

impl Producer for Python {
    type Detection = ();
    type Prepared = Files;
    const MANIFESTS: &'static [&'static str] = &["pyproject.toml", "setup.py"];
    const PRIORITY: u8 = 3;
    const ROUTES: bool = true;
    const FEATURES: &'static [&'static str] = archkeel_python_collector::TEST_FEATURES;
    const ENTRIES: Option<Reader> = Some(Reader::Scripts);
    const TESTS: bool = true;

    fn detect(
        root: &Root,
        _: &mut Self::Detection,
        dir: &str,
        path: &str,
        discovery: bool,
    ) -> Result<Option<DetectedProject>, Refusal> {
        crate::layouts::detect_python(root, dir, path, discovery)
    }

    fn version(_: &Config) -> Version {
        Version::V19
    }

    fn configure(config: &Config) -> Resolver {
        Resolver::Python(PythonSettings {
            code_index: false,
            phase: PythonPhase::Imports,
            import_roots_ambiguous: config.import_roots_ambiguous,
            python: config.python.clone(),
            interpreter: None,
        })
    }

    fn collect(inputs: Self::Prepared, request: Request, explorer: bool) -> Production {
        let (reply, navigation) = archkeel_python_collector::typed_reply_with_navigation(
            &request.python()?,
            explorer,
            &inputs.excluded,
            inputs.manifest.as_deref(),
        )?;
        Ok(Observations::new(
            reply,
            CollectionState::Complete,
            navigation,
        ))
    }

    fn check(facts: &Facts, _: Option<Scan<'_>>) -> Result<(), ClaimFailure> {
        archkeel_python_collector::check(facts).map_err(|reason| ClaimFailure::Producer {
            profile: facts.profile,
            reason,
        })
    }

    fn bind(root: &Root, reply: &Reply) -> Result<(), Refusal> {
        crate::python::bound(root, reply).map_err(|why| refused("collector", why))
    }

    fn is_test(file: &str) -> bool {
        archkeel_python_collector::is_test_source(file)
    }

    fn code_index(resolver: &mut Resolver, _: Vec<String>) {
        if let Resolver::Python(settings) = resolver {
            settings.code_index = true;
        }
    }
}

pub(crate) fn target_version(scan: &Table, profile: Profile) -> Result<Option<String>, Refused> {
    match scan.get("python") {
        None => Ok(None),
        Some(Value::String(value)) if profile == Profile::Python => Ok(Some(value.clone())),
        Some(_) => Err(invalid(
            "scan.python must be a Python target version string",
        )),
    }
}

/// Only Python may describe import roots without a namespace.
pub(crate) fn import_scope(scan: &Table, profile: Profile) -> Result<(String, bool), Refused> {
    let namespace = namespace(scan, profile == Profile::Python)?;
    let ambiguous = flag(
        scan,
        "import_roots_ambiguous",
        "scan.import_roots_ambiguous must be a boolean",
    )?;
    if scan.contains_key("import_roots_ambiguous")
        && (profile != Profile::Python || !namespace.is_empty())
    {
        return Err(invalid(
            "scan.import_roots_ambiguous needs Python import roots",
        ));
    }
    Ok((namespace, ambiguous))
}
