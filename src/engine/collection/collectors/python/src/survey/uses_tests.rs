// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: a route through a module is proven only for the namespace that the module builds
// (AD-504). Each use of a module binding that is not a direct attribute load escapes it; the
// survey then names the module and each module below it, and writes no route through them.

use crate::survey::targets::tests::surveyed;

/// The modules that the survey cannot prove a route through, for a writer module.
fn named(writer: &str) -> Vec<String> {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        ("src/app/lib.py", "def f(): pass\n__all__ = ['f']\n"),
        ("src/app/other.py", "VALUE = factory()\n"),
        ("src/app/const.py", "VALUE = 1\n"),
        ("src/app/dyn.py", "DYN = build()\ndef build(): pass\n"),
        (
            "src/app/kinds.py",
            "import json\nfrom os import path as P\nfrom app.const import VALUE as V\n\
             NUMBER = 1\nTEXT = 'a'\nPAIR = (1, 2)\nTUPLE = tuple(PAIR)\nCOPY = NUMBER\n\
             CHAIN = V\nEXT = json.dumps\nMOD = P\nTWICE = 1\nTWICE = build()\n\
             LISTED = [build()]\nTYPES = {int: str, list: tuple}\nKEYS = tuple(TYPES.keys())\n\
             def build(): pass\n",
        ),
        ("src/app/writer.py", writer),
    ]);
    let mut names: Vec<String> = found.opaque_surface.into_iter().collect();
    names.sort();
    names
}

const LIB: [&str; 1] = ["app.lib"];

#[test]
fn each_write_to_the_same_module_has_its_own_site() {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        ("src/app/lib.py", "f = 0\ng = 0\n"),
        (
            "src/app/writer.py",
            "from app import lib\nlib.f = 1; lib.g = 2\n",
        ),
    ]);
    let sites: Vec<_> = found
        .unknowns
        .iter()
        .filter(|gap| gap.title.contains("module namespace can change"))
        .collect();
    assert_eq!(sites.len(), 2);
    assert_ne!(sites[0].fact_id(), sites[1].fact_id());
    assert_ne!(sites[0].evidence_ids, sites[1].evidence_ids);
    for gap in sites {
        assert!(matches!(
            gap.payload(),
            archkeel_facts::GapFact::SourceResolutionGap(_)
        ));
        let data = gap.payload().data();
        assert_eq!(
            data.effect,
            Some(archkeel_facts::data::GapEffect::Symbols {
                modules: vec![archkeel_facts::ids::ModuleName::new("app.lib")],
            })
        );
        assert!(data.runtime_hazard);
    }
}

#[test]
fn a_shadowed_receiver_keeps_the_write_without_a_named_module() {
    use archkeel_facts::data::{GapEffect, RuntimeSiteKind, RuntimeWitness};

    for (signature, expected) in [
        ("patch()", &["app.lib"][..]),
        ("patch(lib)", &[][..]),
        ("patch[lib]()", &[][..]),
    ] {
        let writer = format!("import app.lib as lib\ndef {signature}:\n    lib.f = 1\n");
        let found = surveyed(&[("src/app/lib.py", ""), ("src/app/writer.py", &writer)]);
        let gap = found
            .unknowns
            .iter()
            .find(|gap| {
                gap.payload().data().runtime_site_kind == Some(RuntimeSiteKind::PythonWriter)
            })
            .expect("the write remains visible");
        let data = gap.payload().data();
        let witness = &data.runtime_site.as_ref().expect("writer evidence").witness;
        assert!(
            matches!(witness, RuntimeWitness::PythonWriter { modules, .. } if modules == expected)
        );
        assert_eq!(data.file.as_deref(), Some("src/app/writer.py"));
        assert_eq!(data.line, Some(3));
        assert!(!gap.evidence_ids.is_empty());
        if expected.is_empty() {
            assert_eq!(data.effect, Some(GapEffect::EveryModule));
        }
    }
}

#[test]
fn generic_bounds_and_defaults_keep_namespace_evidence() {
    for header in [
        "def f[T: lib.__dict__](): pass",
        "class C[T = lib.__dict__]: pass",
    ] {
        let writer = format!("import app.lib as lib\n{header}\n");
        let found = surveyed(&[("src/app/lib.py", ""), ("src/app/writer.py", &writer)]);
        assert!(found.opaque_surface.contains("app.lib"), "{header}");
        let column = i64::try_from(header.find("lib.__dict__").unwrap()).unwrap();
        assert!(
            found.evidence.iter().any(|evidence| {
                evidence.file == "src/app/writer.py"
                    && evidence.line == 2
                    && evidence.column == column
                    && found.unknowns.iter().any(|gap| {
                        gap.evidence_ids.contains(&evidence.id)
                            && gap.payload().data().runtime_site.is_some()
                    })
            }),
            "{header}: no window cites the namespace use"
        );
    }
}

#[test]
fn a_covered_write_does_not_hide_another_write_to_the_same_module() {
    use std::collections::HashMap;

    use super::{Escapes, RouteWithheld, Site};
    let mut found = Escapes::default();
    for (id, span) in [("first", 1..3), ("second", 5..7)] {
        found.record(
            "app.writer",
            Site {
                id: id.to_owned(),
                span: Some(span),
                operation: None,
                own_state_reason: None,
            },
            RouteWithheld::EscapedWrite,
            vec!["app.lib".to_owned()],
        );
    }
    let mut evidence = Default::default();
    let covered = std::iter::once(0..4).collect();
    let gaps = found.gaps(
        &HashMap::from([("app.writer", covered)]),
        &mut evidence,
        None,
    );
    assert_eq!(gaps.len(), 1);
    assert_eq!(gaps[0].evidence_ids[0].as_str(), "second");
}

#[test]
fn one_site_aggregates_each_affected_module_without_duplicate_windows() {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        ("src/app/lib/__init__.py", ""),
        ("src/app/lib/child.py", "value = 1\n"),
        ("src/app/writer.py", "from app import lib\nlib.value = 1\n"),
    ]);
    let sites: Vec<_> = found
        .unknowns
        .iter()
        .filter(|gap| gap.title.contains("module namespace can change"))
        .collect();
    assert_eq!(sites.len(), 1);
    assert!(matches!(
        sites[0].payload(),
        archkeel_facts::GapFact::SourceResolutionGap(_)
    ));
    let data = sites[0].payload().data();
    assert_eq!(
        data.effect,
        Some(archkeel_facts::data::GapEffect::Symbols {
            modules: ["app.lib", "app.lib.child"]
                .into_iter()
                .map(archkeel_facts::ids::ModuleName::new)
                .collect(),
        })
    );
}

#[test]
fn each_write_to_a_module_of_the_scan_escapes_it() {
    let prefix = "from app import lib\n";
    for write in [
        "lib.f = 1\n",
        "lib.run = 1\n",
        "lib.f += 1\n",
        "del lib.f\n",
        "setattr(lib, 'f', 1)\n",
        "delattr(lib, 'f')\n",
        "lib.__all__ = []\n",
        "lib.__all__.remove('f')\n",
        "lib.__all__[0] = 'g'\n",
        "lib.__dict__['f'] = 1\n",
        "lib.__setattr__('f', 1)\n",
        "vars(lib)['f'] = 1\n",
        "(lib.f, other) = (1, 2)\n",
        "_l = [0 for lib.f in [1]]\n",
    ] {
        assert_eq!(named(&format!("{prefix}{write}")), LIB, "{write}");
    }
}

#[test]
fn a_binding_that_escapes_withholds_the_module() {
    let prefix = "from app import lib\n";
    for use_ in [
        "m = lib\nm.f = 1\n",
        "def patch(m):\n    m.f = 1\npatch(lib)\n",
        "class H:\n    m = lib\nH.m.f = 1\n",
        "[lib][0].f = 1\n",
        "(lib if True else lib).f = 1\n",
        "(m := lib).f = 1\n",
        "d = lib.__dict__\nd['f'] = 1\n",
        "names = lib.__all__\nnames.remove('f')\n",
        "getattr(lib, '__all__').remove('f')\n",
        "put = setattr\nput(lib, 'f', 1)\n",
        "import functools\nfunctools.partial(setattr, lib)('f', 1)\n",
        "def pick():\n    return lib\n",
    ] {
        assert_eq!(named(&format!("{prefix}{use_}")), LIB, "{use_}");
    }
}

#[test]
fn each_simple_alias_write_is_a_writer_site() {
    for (writer, line) in [
        ("from app import lib\np = lib\np.f = 1\n", 3),
        ("from app.facade import pub\np = pub\np.f = 1\n", 3),
        (
            "def patch():\n    from app import lib\n    p = lib\n    p.f = 1\n",
            4,
        ),
    ] {
        let found = surveyed(&[
            ("src/app/lib.py", ""),
            ("src/app/facade.py", "import app.lib as pub\n"),
            ("src/app/writer.py", writer),
        ]);
        assert!(
            found.unknowns.iter().any(|gap| {
                let data = gap.payload().data();
                data.runtime_site_kind == Some(archkeel_facts::data::RuntimeSiteKind::PythonWriter)
                    && data.line == Some(line)
                    && data.effect == Some(archkeel_facts::data::GapEffect::EveryModule)
                    && matches!(
                        data.runtime_site.as_ref().map(|site| &site.witness),
                        Some(archkeel_facts::data::RuntimeWitness::PythonWriter { modules, .. })
                            if modules.is_empty()
                    )
            }),
            "{writer}"
        );
    }
}

#[test]
fn an_assignment_bound_write_keeps_the_escape_and_writer() {
    // AD-2260: the assignment does not show the receiver at the write.
    for (writer, expected) in [
        ("from app import lib\np = lib\np = other\np.f = 1\n", true),
        ("from app import lib\np = lib\nq = p\nq.f = 1\n", true),
        ("from app import lib\nif flag:\n    p = lib\np.f = 1\n", true),
        ("from app import lib\nclass Scope:\n    p = lib\n    def patch(self):\n        p.f = 1\n", true),
        ("from app import lib\np = lib\nclass Scope:\n    p: Thing\n    def patch(self):\n        p.f = 1\n", true),
    ] {
        let found = surveyed(&[("src/app/lib.py", ""), ("src/app/writer.py", writer)]);
        assert!(found.unknowns.iter().any(|gap| gap.title.contains("without locating a write")), "{writer}");
        assert_eq!(
            found.unknowns.iter().any(|gap| {
                gap.payload().data().runtime_site_kind
                    == Some(archkeel_facts::data::RuntimeSiteKind::PythonWriter)
            }),
            expected,
            "{writer}"
        );
    }
}

#[test]
fn an_alias_of_a_submodule_with_an_open_parent_keeps_the_writer_and_escape() {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        ("src/app/lib.py", ""),
        (
            "src/app/writer.py",
            "from app import lib\np = lib\np.f = 1\n",
        ),
        ("src/app/patch.py", "import app\napp.lib = other\n"),
    ]);
    assert!(found
        .unknowns
        .iter()
        .any(|gap| gap.title.contains("without locating a write")));
    assert!(found.unknowns.iter().any(|gap| {
        gap.payload().data().file.as_deref() == Some("src/app/writer.py")
            && gap.payload().data().runtime_site_kind
                == Some(archkeel_facts::data::RuntimeSiteKind::PythonWriter)
    }));
}

#[test]
fn an_alias_of_a_replaced_import_keeps_the_writer_and_escape() {
    let found = surveyed(&[
        ("src/app/lib.py", ""),
        (
            "src/app/writer.py",
            "from app import lib\ndef patch():\n    p = lib\n    p.f = 1\n",
        ),
        (
            "src/app/rebind.py",
            "import app.writer as writer\nwriter.lib = other\nwriter.patch()\n",
        ),
    ]);
    assert!(found
        .unknowns
        .iter()
        .any(|gap| gap.title.contains("without locating a write")));
    assert!(found.unknowns.iter().any(|gap| {
        gap.payload().data().file.as_deref() == Some("src/app/writer.py")
            && gap.payload().data().runtime_site_kind
                == Some(archkeel_facts::data::RuntimeSiteKind::PythonWriter)
    }));
}

#[test]
fn a_write_through_each_import_form_escapes_the_module() {
    for source in [
        "import app.lib\napp.lib.f = 1\n",
        "import app.lib as lib\nlib.f = 1\n",
        "from app import lib as moved\nmoved.f = 1\n",
        "def go():\n    from app import lib\n    lib.f = 1\n",
        "import importlib\nimportlib.import_module('app.lib').f = 1\n",
        "__import__('app.lib').lib.f = 1\n",
        "from app.lib import __dict__ as d\nd['f'] = 1\n",
    ] {
        assert_eq!(named(source), LIB, "{source}");
    }
    // The importing module names `__all__` too, so its own `__all__` is unread (`binders.rs`).
    let found = named("from app.lib import __all__ as names\nnames.remove('f')\n");
    assert_eq!(found, ["app.lib", "app.writer"]);
}

#[test]
fn a_package_that_escapes_withholds_each_module_below_it() {
    let all = [
        "app",
        "app.const",
        "app.dyn",
        "app.kinds",
        "app.lib",
        "app.other",
        "app.writer",
    ];
    assert_eq!(named("import app\ngetattr(app, 'lib').f = 1\n"), all);
    // Without a fromlist, __import__ returns app, not app.lib.
    assert_eq!(named("__import__('app.lib').f = 1\n"), all);
}

#[test]
fn an_imported_name_that_is_no_written_module_escapes_nothing() {
    // The scan does not guess what an imported name may denote (AD-2260 rule 6).
    assert!(named("from app.dyn import DYN\nDYN.run = 1\nuse(DYN)\n").is_empty());
    assert!(named("from app.lib import f\nf()\nf.run = 1\nuse(f)\n").is_empty());
}

#[test]
fn writes_to_imported_values_keep_a_window_at_the_writer() {
    for write in [
        "Store.page = replacement",
        "Store.page += replacement",
        "del Store.page",
        "service.Store.page = replacement",
        "instance.__class__.page = replacement",
        "Store.__init__ = replacement",
        "Store.__call__ = replacement",
        "Store.__getattr__ = replacement",
        "Base.page = replacement",
        "setattr(Store, 'page', replacement)",
        "type.__setattr__(Store, 'page', replacement)",
        "Store.__dict__['page'] = replacement",
        "vars(Store)['page'] = replacement",
    ] {
        let writer =
            format!("from app.lib import Store, Base\nfrom app import lib as service\n{write}\n");
        let line = i64::try_from(writer.lines().count()).unwrap();
        let found = surveyed(&[
            (
                "src/app/lib.py",
                "class Base: pass\nclass Store(Base): pass\n",
            ),
            ("src/app/writer.py", &writer),
        ]);
        assert!(
            found.unknowns.iter().any(|gap| {
                let data = gap.payload().data();
                data.runtime_hazard
                    && data.file.as_deref() == Some("src/app/writer.py")
                    && data.line == Some(line)
            }),
            "{write}: {:?}",
            found.unknowns
        );
    }
}

#[test]
fn an_in_module_plain_class_write_is_not_a_window() {
    let found = surveyed(&[(
        "src/app/lib.py",
        "class Store: pass\nStore.page = lambda self: 1\n",
    )]);
    assert!(!found
        .unknowns
        .iter()
        .any(|gap| gap.payload().data().runtime_hazard));
}

#[test]
fn a_direct_attribute_load_and_a_call_of_it_are_harmless() {
    for source in [
        "from app import lib\nvalue = lib.f\nlib.f()\nprint(lib.f.__name__)\n",
        "import app.lib\napp.lib.f()\nx = app.lib.f\n",
        "class C:\n    def go(self):\n        self.x = 1\n",
        "def go(item):\n    item.x = 1\n",
        "import os\nos.environ['A'] = '1'\n",
    ] {
        assert!(named(source).is_empty(), "{source}");
    }
}

#[test]
fn literal_bindings_do_not_escape_their_module() {
    for value in [
        "1", "'text'", "b'bytes'", "None", "True", "(1, 2)", "[1]", "{1: 2}", "{1}", "f'text'",
    ] {
        let source = format!("VALUE = {value}\n");
        let found = surveyed(&[
            ("src/app/__init__.py", ""),
            ("src/app/lib.py", &source),
            (
                "src/app/writer.py",
                "from app.lib import VALUE\nuse(VALUE)\n",
            ),
        ]);
        assert!(!found.opaque_surface.contains("app.lib"), "{value}");
    }
}

#[test]
fn a_package_name_that_is_also_a_submodule_stays_escaped() {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        ("src/app/lib/__init__.py", "VALUE = 1\n"),
        ("src/app/lib/VALUE.py", ""),
        (
            "src/app/writer.py",
            "import app.lib.VALUE\nfrom app.lib import VALUE\nuse(VALUE)\n",
        ),
    ]);
    // The import writes a module of the scan, so that module escapes; its package does not.
    assert!(found.opaque_surface.contains("app.lib.VALUE"));
}

#[test]
fn a_type_statement_makes_a_type_alias_not_a_module() {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        ("src/app/lib.py", "type VALUE = int\n"),
        (
            "src/app/writer.py",
            "from app.lib import VALUE\nuse(VALUE)\n",
        ),
    ]);
    assert!(!found.opaque_surface.contains("app.lib"));
}

#[test]
fn an_unrelated_named_hazard_does_not_change_a_literal_binding() {
    let found = surveyed(&[
        ("src/app/__init__.py", ""),
        (
            "src/app/lib.py",
            "VALUE = 1\nimport pickle\npickle.loads(payload)\n",
        ),
        (
            "src/app/writer.py",
            "from app.lib import VALUE\nuse(VALUE)\n",
        ),
    ]);
    assert!(!found.opaque_surface.contains("app.lib"));
    assert!(!found.unknowns.is_empty());
}
