// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Kotlin uses explicit roots and binds the live source listing.
use super::*;

pub(crate) struct Kotlin;

impl Producer for Kotlin {
    fn configure(_: &Config) -> Resolver {
        Resolver::Kotlin(KotlinSettings {})
    }

    fn collect(inputs: Ready, request: Request, explorer: bool) -> Production {
        crate::syntax::kotlin(request, explorer, &inputs.excluded)
    }

    fn check(_: &Facts, _: Option<(&str, bool, bool)>) -> Result<(), String> {
        Ok(())
    }

    fn bind(root: &Root, reply: &Reply) -> Result<(), String> {
        crate::input_binding::bound(root, reply)
    }
}
