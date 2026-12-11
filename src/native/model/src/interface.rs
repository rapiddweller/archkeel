// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The evidence the collector gives for withheld publication routes.

use archkeel_facts::vocab::RouteWithheld;

use crate::imports::Import;

/// The hops of the route that the collector could not prove (#2203).
pub fn withheld_hops(import: &Import) -> &[String] {
    import.route_withheld().1
}

/// The reason and the module or hop of a withheld route, when stated (AD-1210, #2089).
pub fn withheld_cause(import: &Import) -> Option<(&'static str, Option<&str>)> {
    let (cause, at) = import.route_withheld().0?;
    Some((cause.as_str(), at.as_deref()))
}

/// The withheld route observation whose cause is an opaque module surface (#2089).
pub(crate) fn opaque_surface(import: &Import) -> Option<&(RouteWithheld, Option<String>)> {
    use archkeel_facts::vocab::RouteWithheld::{
        AmbiguousReexport, TypeCheckingReexport, UncertainHop,
    };
    let withheld = import.route_withheld().0?;
    match withheld.0 {
        AmbiguousReexport | UncertainHop | TypeCheckingReexport => None,
        _ => Some(withheld),
    }
}
