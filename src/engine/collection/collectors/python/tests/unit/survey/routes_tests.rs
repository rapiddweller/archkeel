// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumers: written-site doors read the first entry; origin readers use the proven route.

use super::*;
use crate::survey::targets::tests::surveyed;

/// The route of the import of `symbol` in `source`, after the resolution of the routes.
fn route(files: &[(&str, &str)], source: &str, symbol: &str) -> Option<Vec<String>> {
    let mut found = surveyed(files);
    resolve(
        &mut found.imports,
        &found.unread_all,
        (&found.sole_binders, &found.ambiguous),
    );
    found.imports.iter().find_map(|record| {
        let data = record.payload().data();
        (data.source_module.as_str() == source && data.symbol.as_deref() == Some(symbol))
            .then(|| data.reexport_chain.clone().unwrap_or_default())
    })
}

/// The cause that the survey states for the withheld route of the import of `symbol`.
fn cause(
    files: &[(&str, &str)],
    source: &str,
    symbol: &str,
) -> Option<(RouteWithheld, Option<String>)> {
    let mut found = surveyed(files);
    resolve(
        &mut found.imports,
        &found.unread_all,
        (&found.sole_binders, &found.ambiguous),
    );
    found.imports.iter().find_map(|record| {
        let data = record.payload().data();
        (data.source_module.as_str() == source && data.symbol.as_deref() == Some(symbol))
            .then(|| {
                data.route_withheld
                    .zip(Some(data.route_withheld_at.clone()))
            })
            .flatten()
    })
}

const INIT: &str = "src/app/pkg/__init__.py";
const USER: (&str, &str) = ("src/app/user.py", "from app.pkg import f\n");
const IMPL: (&str, &str) = ("src/app/pkg/impl.py", "def f(): pass\n");

fn through(init: &str) -> Option<Vec<String>> {
    route(
        &[("src/app/__init__.py", ""), (INIT, init), IMPL, USER],
        "app.user",
        "f",
    )
}

fn hops(names: &[&str]) -> Option<Vec<String>> {
    Some(names.iter().map(|name| (*name).to_owned()).collect())
}

#[test]
fn a_private_alias_keeps_its_visibility_at_the_written_entry() {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        (INIT, "from .impl import f as _reach\n"),
        IMPL,
        ("src/app/user.py", "from app.pkg import _reach\n"),
    ]);
    let entry = found
        .imports
        .iter()
        .map(|record| record.payload().data())
        .find(|data| data.source_module.as_str() == "app.user")
        .unwrap();
    assert_eq!(entry.written_binding, Some(true));
    assert_eq!(
        entry.symbol_visibility,
        Nullable::Value(Visibility::Private)
    );
}

#[test]
fn a_name_that_a_module_defines_has_one_hop() {
    let found = route(
        &[
            ("src/app/__init__.py", ""),
            ("src/app/b.py", "def f(): pass\n"),
            ("src/app/a.py", "from app.b import f\n"),
        ],
        "app.a",
        "f",
    );
    assert_eq!(found, hops(&["app.b.f"]));
}

#[test]
fn a_proven_reexport_of_a_package_adds_its_hop() {
    let init = "from app.pkg.impl import f\n\n__all__ = ['f']\n";
    assert_eq!(through(init), hops(&["app.pkg.f", "app.pkg.impl.f"]));
    // A package body that only imports re-exports without `__all__`.
    assert_eq!(
        through("from app.pkg.impl import f\n"),
        hops(&["app.pkg.f", "app.pkg.impl.f"])
    );
}

#[test]
fn a_dynamic_all_withholds_the_route() {
    for init in [
        "from app.pkg.impl import f\n__all__ = ['f'] + other\n",
        "from app.pkg.impl import f\n__all__ = ['f']\n__all__ += ['g']\n",
        "from app.pkg.impl import f\n__all__ = ['f']\n__all__.append('g')\n",
        "from app.pkg.impl import f\n__all__ = ['f']\n__all__ = ['f', 'g']\n",
        "from app.pkg.impl import f\nfrom app.other import __all__\n",
    ] {
        assert_eq!(through(init), Some(Vec::new()), "{init}");
    }
}

#[test]
fn a_binding_that_is_not_unique_withholds_the_route() {
    for init in [
        "from app.pkg.impl import f\ndef f(): pass\n",
        "try:\n    from app.pkg.impl import f\nexcept ImportError:\n    from app.pkg.other import f\n",
        "from app.pkg.impl import f\nf = 1\n",
    ] {
        assert_eq!(through(init), Some(Vec::new()), "{init}");
    }
}

#[test]
fn an_import_that_is_not_a_plain_statement_of_the_body_is_no_reexport() {
    for init in [
        "def f(): pass\ndef _lazy():\n    from app.pkg.impl import f\n",
        "def f(): pass\nclass K:\n    from app.pkg.impl import f\n",
        "def f(): pass\ndef _lazy():\n    from .impl import f\n",
        "def f(): pass\ndef _lazy():\n    from app.pkg.impl import f as f\n",
        "def _lazy():\n    from app.pkg.impl import f\n    return f\ndef f(): pass\n",
        "try:\n    from app.pkg.impl import f\nexcept ImportError:\n    pass\n",
        "if True:\n    from app.pkg.impl import f\n",
        "from app.pkg.impl import f\nfor f in []:\n    pass\n",
    ] {
        assert_eq!(through(init), Some(Vec::new()), "{init}");
    }
}

#[test]
fn a_write_from_another_module_keeps_the_written_route() {
    let found = route(
        &[
            ("src/app/__init__.py", ""),
            (INIT, "from app.pkg.impl import f\nimport app.pkg._patch\n"),
            ("src/app/pkg/_patch.py", "from app import pkg\npkg.f = 1\n"),
            IMPL,
            USER,
        ],
        "app.user",
        "f",
    );
    assert_eq!(found, hops(&["app.pkg.f", "app.pkg.impl.f"]));
}

#[test]
fn a_guarded_import_that_passes_a_reexport_has_no_route() {
    let guarded = route(
        &[
            ("src/app/__init__.py", ""),
            (INIT, "from app.pkg.impl import f\n"),
            IMPL,
            (
                "src/app/user.py",
                "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from app.pkg import f\n",
            ),
        ],
        "app.user",
        "f",
    );
    assert_eq!(guarded, Some(Vec::new()));
}

#[test]
fn a_star_import_or_a_module_object_has_no_route() {
    let star = route(
        &[
            ("src/app/__init__.py", ""),
            ("src/app/b.py", "def f(): pass\n"),
            ("src/app/a.py", "from app.b import *\n"),
        ],
        "app.a",
        "*",
    );
    assert_eq!(star, Some(Vec::new()));
    let module = route(
        &[
            ("src/app/__init__.py", ""),
            ("src/app/b.py", ""),
            ("src/app/a.py", "from app import b\n"),
        ],
        "app.a",
        "b",
    );
    assert_eq!(module, None);
}

#[test]
fn the_survey_alone_writes_no_route() {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        ("src/app/b.py", "def f(): pass\n"),
        ("src/app/a.py", "from app.b import f\n"),
    ]);
    assert!(found
        .imports
        .iter()
        .all(|record| record.payload().data().reexport_chain.is_none()));
}

fn with_init(init: &str) -> Option<(RouteWithheld, Option<String>)> {
    cause(
        &[("src/app/__init__.py", ""), (INIT, init), IMPL, USER],
        "app.user",
        "f",
    )
}

#[test]
fn an_unread_all_is_the_stated_cause() {
    let found = with_init("from app.pkg.impl import f\n__all__ = ['f'] + other\n");
    assert_eq!(
        found,
        Some((
            RouteWithheld::UnreadableExportList,
            Some("app.pkg".to_owned())
        ))
    );
}

#[test]
fn a_write_from_another_module_names_its_own_site() {
    let files = [
        ("src/app/__init__.py", ""),
        (INIT, "from app.pkg.impl import f\nimport app.pkg._patch\n"),
        ("src/app/pkg/_patch.py", "from app import pkg\npkg.f = 1\n"),
        IMPL,
        USER,
    ];
    assert_window(
        &files,
        RouteWithheld::EscapedWrite.as_str(),
        "src/app/pkg/_patch.py",
        2,
    );
}

#[test]
fn a_hop_that_is_not_unique_is_the_stated_cause() {
    let found = with_init("from app.pkg.impl import f\nf = 1\n");
    assert_eq!(
        found,
        Some((RouteWithheld::UncertainHop, Some("app.pkg.f".to_owned())))
    );
}

#[test]
fn a_guarded_reexport_is_the_stated_cause() {
    let found = cause(
        &[
            ("src/app/__init__.py", ""),
            (INIT, "from app.pkg.impl import f\n"),
            IMPL,
            (
                "src/app/user.py",
                "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from app.pkg import f\n",
            ),
        ],
        "app.user",
        "f",
    );
    assert_eq!(found, Some((RouteWithheld::TypeOnlyReexport, None)));
}

#[test]
fn a_proven_route_states_no_cause() {
    assert_eq!(with_init("from app.pkg.impl import f\n"), None);
}

#[test]
fn a_name_that_is_the_attribute_or_the_submodule_is_the_stated_cause() {
    let found = cause(
        &[
            ("src/app/__init__.py", ""),
            (INIT, "from app.pkg.impl import f\n"),
            ("src/app/pkg/f.py", "x = 1\n"),
            IMPL,
            USER,
        ],
        "app.user",
        "f",
    );
    assert_eq!(found, Some((RouteWithheld::AmbiguousReexport, None)));
}

#[test]
fn code_outside_the_scan_that_writes_a_module_keeps_a_window() {
    let files = [
        ("src/app/__init__.py", ""),
        (INIT, "from app.pkg.impl import f\n"),
        IMPL,
        USER,
        ("tools/patch.py", "import app.pkg\napp.pkg.f = 1\n"),
    ];
    assert_eq!(
        route(&files, "app.user", "f"),
        hops(&["app.pkg.f", "app.pkg.impl.f"])
    );
    assert!(surveyed(&files).unknowns.iter().any(|record| {
        matches!(record.payload(), archkeel_facts::GapFact::SourceResolutionGap(gap)
            if gap.runtime_hazard && gap.file.as_deref() == Some("tools/patch.py"))
    }));
}

fn assert_window(files: &[(&str, &str)], kind: &str, path: &str, line: i64) {
    let found = surveyed(files);
    assert!(found.unknowns.iter().any(|record| {
        matches!(record.payload(), archkeel_facts::GapFact::SourceResolutionGap(gap)
            if gap.runtime_hazard
                && gap.reason.as_deref().is_some_and(|reason| reason.starts_with(kind)))
            && found.evidence.iter().any(|site| {
                record.evidence_ids.contains(&site.id) && site.file == path && site.line == line
            })
    }));
}

fn escaping_use(other: &str, kind: &str, line: i64) {
    assert_window(
        &[
            ("src/app/__init__.py", ""),
            (INIT, "from app.pkg.impl import f\n"),
            IMPL,
            USER,
            ("src/app/other.py", other),
        ],
        kind,
        "src/app/other.py",
        line,
    );
}

#[test]
fn a_module_handed_on_as_a_value_is_named_with_its_use() {
    escaping_use(
        "from app import pkg\nconsume(pkg)\n",
        RouteWithheld::EscapedValue.as_str(),
        2,
    );
}

#[test]
fn a_namespace_read_keeps_its_existing_runtime_window() {
    escaping_use(
        "from app import pkg\nnames = pkg.__dict__\n",
        "dynamic_import:",
        2,
    );
}

#[test]
fn a_child_module_handed_on_is_named_with_its_use() {
    escaping_use(
        "from app import pkg\nconsume(pkg.impl)\n",
        RouteWithheld::EscapedChildModule.as_str(),
        2,
    );
}

#[test]
fn a_namespace_import_names_its_target_and_its_file() {
    escaping_use(
        "from app.pkg import __dict__ as names\n",
        RouteWithheld::ModuleBindingsAccess.as_str(),
        1,
    );
}

#[test]
fn a_missing_import_cannot_supply_a_guarded_facade_binding() {
    let files = [
        ("src/app/__init__.py", ""),
        ("src/app/impl.py", "class Other: pass\n"),
        ("src/app/api.py", "from app.impl import Missing as Item\n"),
        (
            "src/app/user.py",
            "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from app.api import Item\n",
        ),
    ];
    assert_eq!(
        cause(&files, "app.user", "Item"),
        Some((RouteWithheld::UncertainHop, Some("app.api.Item".to_owned())))
    );
}

#[test]
fn a_facade_binding_needs_the_origin_name_with_or_without_a_guard() {
    for guard in [
        "",
        "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    ",
    ] {
        for (name, origin, bound) in [
            ("Page", "class Other: pass\n", false),
            ("Page", "", false),
            ("Page", "class Page: pass\ndel Page\n", false),
            ("Page", "class Page:\n    skip: int\n", true),
            ("load", "class Other: pass\n", false),
            ("load", "", false),
            ("load", "def load(): pass\ndel load\n", false),
            ("load", "def load(): pass\n", true),
        ] {
            let mut found = surveyed(&[
                ("src/app/__init__.py", ""),
                ("src/app/data.py", origin),
                ("src/app/api.py", &format!("from app.data import {name}\n")),
                (
                    "src/app/user.py",
                    &format!("{guard}from app.api import {name}\n"),
                ),
            ]);
            resolve(
                &mut found.imports,
                &found.unread_all,
                (&found.sole_binders, &found.ambiguous),
            );
            let import = |target: &str| {
                found
                    .imports
                    .iter()
                    .map(|record| record.payload().data())
                    .find(|data| data.target_module.as_str() == target)
                    .unwrap()
            };
            let facade = import("app.api");
            assert_eq!(import("app.data").written_binding, Some(bound));
            assert_eq!(
                facade.written_binding,
                Some(bound),
                "{guard}{name} {origin}"
            );
            assert_eq!(facade.under_type_checking, !guard.is_empty());
            if !bound {
                assert_eq!(facade.route_withheld, Some(RouteWithheld::UncertainHop));
                assert_eq!(facade.route_withheld_at, Some(format!("app.api.{name}")));
            }
        }
    }
}

#[test]
fn implicit_imports_can_block_a_route_but_never_publish_an_extra_hop() {
    let files = [
        ("src/app/__init__.py", ""),
        ("src/app/impl.py", "class Item: pass\n"),
        ("src/app/api.py", "from app.impl import Item\n"),
        ("src/app/user.py", "from app.api import Item\n"),
    ];
    assert_eq!(route(&files, "app.user", "Item"), hops(&["app.api.Item"]));
}
