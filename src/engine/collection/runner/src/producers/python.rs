// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Python reports navigation coverage and binds ordered source bytes.
use super::*;

pub(crate) struct Python;

impl Producer for Python {
    const MANIFESTS: &'static [&'static str] = &["pyproject.toml", "setup.py"];
    const PRIORITY: u8 = 3;
    const ROUTES: bool = true;
    const FEATURES: &'static [&'static str] = archkeel_python_collector::TEST_FEATURES;
    const ENTRIES: Option<Reader> = Some(Reader::Scripts);
    const TESTS: bool = true;

    fn detect(
        root: &Root,
        _: &mut CargoMetadata,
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

    fn collect(inputs: Ready, request: Request, explorer: bool) -> Production {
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

    fn check(facts: &Facts, _: Option<(&str, bool, bool)>) -> Result<(), String> {
        archkeel_python_collector::check(facts)
    }

    fn bind(root: &Root, reply: &Reply) -> Result<(), String> {
        crate::python::bound(root, reply)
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
