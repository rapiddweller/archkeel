// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Java uses explicit roots and binds the live source listing.
use super::*;

pub(crate) struct Java;

impl Producer for Java {
    fn configure(_: &Config) -> Resolver {
        Resolver::Java(JavaSettings {})
    }

    fn collect(inputs: Ready, request: Request, explorer: bool) -> Production {
        let request = request.java()?;
        let candidates = crate::git::project_files(
            std::path::Path::new(&request.source.root),
            &["**/*.java".into()],
        )
        .map_err(|why| why.to_string())?;
        let reply = archkeel_java_collector::typed_reply(request, candidates, &inputs.excluded)?;
        Ok(Observations::new(
            reply,
            CollectionState::Unsupported,
            no_navigation(explorer),
        ))
    }

    fn check(_: &Facts, _: Option<(&str, bool, bool)>) -> Result<(), String> {
        Ok(())
    }

    fn bind(root: &Root, reply: &Reply) -> Result<(), String> {
        crate::input_binding::bound(root, reply)
    }
}
