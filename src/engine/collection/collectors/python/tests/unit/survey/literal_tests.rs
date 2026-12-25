// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: a proven call becomes an import record and loses its gap (AD-472). A neighbour form
// must keep a `dynamic_import` gap, so each one has a case. The cases run the hazard walk, so the
// exemption of the callee is checked too.

use super::super::hazards::{sites, DYNAMIC};
use super::super::hazards_names::LITERAL;
use super::*;

/// The kinds and texts of the sites of a module.
fn found(source: &str) -> Vec<(&'static str, String)> {
    sites(source, 14, true)
        .into_iter()
        .map(|site| (site.kind, site.detail))
        .collect()
}

#[test]
fn relative_resolution_keeps_empty_package_and_positive_level_behavior() {
    assert_eq!(resolve_relative(".", "").as_deref(), Some(""));
    assert_eq!(
        resolve_relative(".service", "").as_deref(),
        Some(".service")
    );
    assert_eq!(resolve_relative("..service", ""), None);
    assert_eq!(resolve_relative("service", "app"), None);
}

#[test]
fn a_direct_unaliased_literal_call_is_a_static_edge_and_no_hazard() {
    for source in [
        "import importlib\nimportlib.import_module('app.service')\n",
        "import importlib\nimportlib.import_module(name='app.service')\n",
        "import importlib\nimportlib.import_module(f'app.service')\n",
        "import importlib\nimportlib.import_module(name=f'app.service')\n",
        // D4: a global declaration in another scope does not change this written call.
        "import importlib\ndef f():\n    global importlib\nimportlib.import_module('app.service')\n",
        "import importlib\nimportlib.import_module('app.service', package='app')\n",
        "import importlib\nimportlib.import_module(name='.service', package='app')\n",
        "__import__(name='app.service', globals={}, locals=None, fromlist=(), level=0)\n",
        "import importlib\nload = lambda: importlib.import_module('app.service')\n",
        "import importlib\ndef later():\n    importlib.import_module('app.service')\n",
        "import importlib\nimport importlib\nimportlib.import_module('app.service')\n",
        "import importlib\nimportlib.import_module('.service', 'app')\n",
        "import importlib\nimportlib.import_module('..service', 'app.sub')\n",
        "__import__('app.service')\n",
    ] {
        assert_eq!(
            found(source),
            [(LITERAL, "app.service".to_owned())],
            "{source}"
        );
    }
}

#[test]
fn a_written_import_alias_binds_the_loader() {
    for source in [
        "import importlib as il\nil.import_module('app.service')\n",
        "from importlib import import_module as load\nload('app.service')\n",
    ] {
        assert!(
            found(source).contains(&(LITERAL, "app.service".to_owned())),
            "{source}"
        );
    }
}

#[test]
fn each_neighbour_form_stays_a_dynamic_import() {
    for source in [
        "import importlib\nimportlib.import_module(name)\n",
        "import importlib\nimportlib.import_module(f'app.{name}')\n",
        "import importlib\nimportlib.import_module(name=name)\n",
        "import importlib\nimportlib.import_module(**kwargs)\n",
        "import importlib\nimportlib.import_module(*args)\n",
        "import importlib\nimportlib.import_module('app.' + 'service')\n",
        "import importlib\nname = 'app.service'\nimportlib.import_module(name)\n",
        "import importlib\nimportlib.import_module(f'app.' f'service')\n",
        "import importlib\nimportlib.import_module('app.' 'service')\n",
        "import importlib\nimportlib.import_module('.service')\n",
        "import importlib\nimportlib.import_module('...service', 'app.sub')\n",
        "import importlib\nimportlib.import_module(name='.service', package=package)\n",
        "__import__(name='app.service', level=level)\n",
        "__import__('app.service', name='app.service')\n",
        "__import__(name='app.service', fromlist=['x'])\n",
        "import importlib\nimportlib.import_module('app service')\n",
        "__import__('app.service', globals(), None, ['x'])\n",
        "import importlib\nimportlib = other\nimportlib.import_module('app.service')\n",
        "import importlib\ndef f(importlib):\n    importlib.import_module('app.service')\n",
        "import importlib\nfor importlib in items:\n    importlib.import_module('app.service')\n",
        "import importlib\nfrom tools import *\nimportlib.import_module('app.service')\n",
        "importlib.import_module('app.service')\n",
        "__import__ = hook\n__import__('app.service')\n",
        "def __import__(name):\n    return name\n__import__('app.service')\n",
        "import importlib\nload = importlib.import_module\nload('app.service')\n",
        "import importlib\ngetattr(importlib, 'import_module')('app.service')\n",
        "import importlib\nother.import_module('app.service')\n",
    ] {
        let kinds: Vec<&str> = found(source).into_iter().map(|(kind, _)| kind).collect();
        assert!(kinds.contains(&DYNAMIC), "{source}: {kinds:?}");
        assert!(!kinds.contains(&LITERAL), "{source}: {kinds:?}");
    }
}

#[test]
fn a_submodule_import_binds_the_written_module_name() {
    let source = "import importlib.util\nimportlib.import_module('app.service')\n";
    let kinds: Vec<&str> = found(source).into_iter().map(|(kind, _)| kind).collect();
    // D4: the import binds importlib; the existing dynamic site stays a window.
    assert!(kinds.contains(&LITERAL), "{kinds:?}");
    assert!(kinds.contains(&DYNAMIC), "{kinds:?}");
}

#[test]
fn a_proven_call_exempts_only_its_own_callee() {
    let source = "import importlib\nimportlib.import_module('app.a')\nx = importlib.reload\n";
    let kinds: Vec<&str> = found(source).into_iter().map(|(kind, _)| kind).collect();
    assert_eq!(kinds, [LITERAL, DYNAMIC]);
}

#[test]
fn a_fixed_load_keeps_hazards_in_its_arguments() {
    let source = "import importlib\nimportlib.import_module('app', package=__import__('other'))\n";
    assert_eq!(
        found(source),
        [(LITERAL, "app".to_owned()), (LITERAL, "other".to_owned())]
    );
}

#[test]
fn a_trojan_horse_in_any_position_other_than_the_exempt_callee_is_a_gap() {
    for source in [
        "__import__.__call__('app.service')\n",
        "exec.__call__('import app.service')\n",
        "eval.__call__('x')\n",
        "compile.__call__(text, 'f', 'exec')\n",
        "__import__.__self__.__dict__['__import__']('app.service')\n",
        "import importlib\nimportlib.__dict__['import_module']('app.service')\n",
        "import importlib\nimportlib.__getattribute__('import_module')('app.service')\n",
        "import importlib\nvars(importlib)['import_module']('app.service')\n",
        "import importlib\ntype(importlib).__getattribute__(importlib, 'import_module')\n",
        "import importlib\nuse(importlib)\n",
        "import importlib\nitems = [importlib]\n",
        "import importlib\nimportlib.import_module.__call__('app.service')\n",
        "import builtins\nbuiltins.__dict__['__import__']('app.service')\n",
        "__builtins__['__import__']('app.service')\n",
        "__builtins__.__import__('app.service')\n",
        "import sys\nsys.modules['builtins'].__import__('app.service')\n",
        "globals()['__import__']('app.service')\n",
        "locals()['__builtins__']\n",
        "vars()['__builtins__']\n",
        "len.__self__.__import__('app.service')\n",
        "handler.__globals__['__builtins__']\n",
        "().__class__.__base__.__subclasses__()\n",
        "__loader__.load_module('app.service')\n",
        "loader = __spec__.loader\n",
        "getattr(thing, '__import__')('app.service')\n",
        "breakpoint()\n",
        "import sys\nsys.__getattribute__('modules')\n",
        "names = vars()\n",
        "owner = len.__self__\n",
        "names = globals()\n",
        "names = locals()\n",
    ] {
        let kinds: Vec<&str> = found(source).into_iter().map(|(kind, _)| kind).collect();
        assert!(
            kinds.iter().any(|kind| *kind != LITERAL),
            "{source}: {kinds:?}"
        );
    }
    let exact = "import importlib\nimportlib.import_module('app.service')\n";
    assert_eq!(found(exact), [(LITERAL, "app.service".to_owned())]);
}

#[test]
fn a_locals_call_keeps_its_window_beside_the_written_door() {
    let source = "import importlib\nlocals()\nimportlib.import_module('app.service')\n";
    let kinds: Vec<&str> = found(source).into_iter().map(|(kind, _)| kind).collect();
    // D4: the namespace operation stays a window; the written call is a door.
    assert!(kinds.contains(&LITERAL), "{kinds:?}");
    assert!(kinds.contains(&DYNAMIC), "{kinds:?}");
}

#[test]
fn a_tuple_member_is_not_a_written_loader_target() {
    let source =
        "import importlib\nMODULES = ('one', 'two')\nimportlib.import_module(MODULES[0])\n";
    let observed = found(source);
    assert!(
        observed.iter().any(|(kind, _)| *kind == DYNAMIC),
        "{observed:?}"
    );
    assert!(
        !observed.iter().any(|(kind, _)| *kind == LITERAL),
        "{observed:?}"
    );
}
